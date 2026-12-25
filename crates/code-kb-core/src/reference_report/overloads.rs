//! Overload binding: which overloads of one name and owner a call can bind, from the argument
//! facts that julie writes on its call identifier: the count, a spread, the type each argument
//! states, Kotlin and Scala argument names, and Swift argument labels.
//!
//! The rules stay on the safe side. A count, a name, or a label that an overload cannot take
//! rules it out. A type rules it out only where the language rule is certain (Java and Kotlin
//! types that no conversion joins). An overload whose parameter types equal the argument types
//! binds the call alone where the language always picks the exact match, unless the call binds
//! at run time. When the argument can be a nullable value that julie writes without its marker,
//! the call binds the exact overload or one that takes that nullable value.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rusqlite::{Connection, OptionalExtension, params};

use super::arity::{self, Arity, Formal, after_attribute_group, default_start};
use super::plain_values::{Dialect, argument_texts, plain_value};
use super::type_names::{Place, Same, TypeNames};
use super::{ACCOUNTING_TIME_LIMIT, Accounting, overload_group, sections};
use crate::models::Symbol;
use crate::queries::QueryError;

const PARAMETER_TYPES_SQL: &str = "SELECT s.name, tf.resolved_type FROM symbols s
     JOIN type_facts tf ON tf.symbol_id = s.symbol_id
     WHERE s.parent_symbol_id = ?1";

/// The C# modifiers that change which parameter an argument fills, or how.
const CSHARP_UNMATCHED_MODIFIERS: [&str; 5] = ["params", "ref", "out", "in", "this"];
const CSHARP_ALIASES: [(&str, &str); 13] = [
    ("String", "string"),
    ("Object", "object"),
    ("Boolean", "bool"),
    ("Char", "char"),
    ("Byte", "byte"),
    ("Int16", "short"),
    ("Int32", "int"),
    ("Int64", "long"),
    ("UInt32", "uint"),
    ("UInt64", "ulong"),
    ("Single", "float"),
    ("Double", "double"),
    ("Decimal", "decimal"),
];
const VBNET_ALIASES: [(&str, &str); 10] = [
    ("int16", "short"),
    ("int32", "integer"),
    ("int64", "long"),
    ("uint16", "ushort"),
    ("uint32", "uinteger"),
    ("uint64", "ulong"),
    ("datetime", "date"),
    ("single", "single"),
    ("boolean", "boolean"),
    ("object", "object"),
];
const JAVA_PRIMITIVES: [(&str, &str); 8] = [
    ("byte", "Byte"),
    ("short", "Short"),
    ("char", "Character"),
    ("int", "Integer"),
    ("long", "Long"),
    ("float", "Float"),
    ("double", "Double"),
    ("boolean", "Boolean"),
];
/// The C# value types that a nullable value never converts to implicitly.
const CSHARP_VALUE_KEYWORDS: [&str; 15] = [
    "bool", "byte", "sbyte", "char", "short", "ushort", "int", "uint", "long", "ulong", "float",
    "double", "decimal", "nint", "nuint",
];
/// The C# keyword types that are reference types.
const CSHARP_REFERENCE_KEYWORDS: [&str; 3] = ["string", "object", "dynamic"];
/// .NET framework classes and interfaces that a project rarely defines again: a name of these
/// that the index does not define is a reference type, where `?` only annotates it.
const CSHARP_FRAMEWORK_REFERENCES: [&str; 40] = [
    "Uri",
    "Type",
    "Exception",
    "Delegate",
    "Array",
    "Attribute",
    "Stream",
    "TextReader",
    "TextWriter",
    "StringBuilder",
    "Encoding",
    "CultureInfo",
    "Regex",
    "Task",
    "Thread",
    "CancellationTokenSource",
    "Action",
    "Func",
    "EventHandler",
    "Predicate",
    "Assembly",
    "MemberInfo",
    "MethodInfo",
    "PropertyInfo",
    "FieldInfo",
    "ConstructorInfo",
    "ParameterInfo",
    "Version",
    "List",
    "Dictionary",
    "HashSet",
    "Queue",
    "Stack",
    "IEnumerable",
    "IList",
    "ICollection",
    "IDictionary",
    "IComparer",
    "IEqualityComparer",
    "IFormatProvider",
];
const CSHARP_TYPE_KINDS_SQL: &str = "SELECT DISTINCT kind FROM symbols
     WHERE name = ?1 AND language = 'csharp'
       AND kind IN ('class', 'interface', 'delegate', 'struct', 'enum')";
/// The Scala types that are final and that only numeric widening joins ([`scala_converts`]).
const SCALA_CLOSED: [&str; 10] = [
    "Byte", "Short", "Char", "Int", "Long", "Float", "Double", "Boolean", "String", "Unit",
];
/// The Kotlin types that are final and that no implicit conversion reaches, except the integer
/// literal widening in [`kotlin_converts`].
const KOTLIN_CLOSED: [&str; 13] = [
    "Int", "Long", "Short", "Byte", "Float", "Double", "Char", "Boolean", "String", "UInt",
    "ULong", "UShort", "UByte",
];

/// The argument facts of one call identifier.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ArgumentFacts {
    pub count: Option<u32>,
    pub spread: bool,
    pub types: Option<Vec<Option<String>>>,
    pub names: Option<Vec<Option<String>>>,
    pub labels: Option<Vec<Option<String>>>,
}

impl ArgumentFacts {
    /// The facts of the JSON columns of one call identifier, `None` when it records none.
    pub(crate) fn from_columns(
        count: Option<u32>,
        spread: bool,
        types: Option<&str>,
        names: Option<&str>,
        labels: Option<&str>,
    ) -> Option<Self> {
        let list = |json: Option<&str>| {
            json.and_then(|json| serde_json::from_str::<Vec<Option<String>>>(json).ok())
        };
        let facts = Self {
            count: count.filter(|_| !spread),
            spread,
            types: list(types).filter(|_| !spread),
            names: list(names).filter(|_| !spread),
            labels: list(labels).filter(|_| !spread),
        };
        (facts.count.is_some() || facts.types.is_some()).then_some(facts)
    }

    /// The facts of the `metadata_json` of one call identifier.
    pub(crate) fn from_metadata(json: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(json).ok()?;
        let text = |key: &str| value.get(key).map(serde_json::Value::to_string);
        Self::from_columns(
            value
                .get("arg_count")
                .and_then(serde_json::Value::as_u64)
                .map(|count| count as u32),
            value
                .get("arg_spread")
                .is_some_and(|spread| !spread.is_null()),
            text("arg_types").as_deref(),
            text("arg_names").as_deref(),
            text("arg_labels").as_deref(),
        )
    }

    fn argument_count(&self) -> Option<usize> {
        self.count
            .map(|count| count as usize)
            .or_else(|| self.types.as_ref().map(Vec::len).filter(|_| !self.spread))
    }

    /// `(String, b = Int)`, with `?` for a type julie could not tell.
    fn describe(&self) -> Option<String> {
        let types = self.types.as_ref()?;
        let parts: Vec<String> = types
            .iter()
            .enumerate()
            .map(|(index, written)| {
                let written = written.as_deref().unwrap_or("?");
                let name = self
                    .names
                    .as_ref()
                    .and_then(|names| names.get(index).cloned().flatten());
                let label = self
                    .labels
                    .as_ref()
                    .and_then(|labels| labels.get(index).cloned().flatten());
                match (name, label) {
                    (Some(name), _) => format!("{name} = {written}"),
                    (None, Some(label)) => format!("{label}: {written}"),
                    (None, None) => written.to_string(),
                }
            })
            .collect();
        Some(format!("({})", parts.join(", ")))
    }
}

/// The overload rules of a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rules {
    Java,
    Kotlin,
    Scala,
    CSharp,
    Cpp,
    Swift,
    VbNet,
}

impl Rules {
    fn of(language: &str) -> Option<Self> {
        Some(match language {
            "java" => Self::Java,
            "kotlin" => Self::Kotlin,
            "scala" => Self::Scala,
            "csharp" => Self::CSharp,
            "cpp" => Self::Cpp,
            "swift" => Self::Swift,
            "vbnet" => Self::VbNet,
            _ => return None,
        })
    }

    fn normalized(self, written: &str) -> String {
        match self {
            Self::CSharp => return csharp_normalized(written),
            Self::VbNet => return vbnet_normalized(written),
            _ => {}
        }
        let compact: String = if self == Self::Cpp {
            cpp_canonical(written)
        } else {
            written.split_whitespace().collect()
        };
        let mut plain = String::with_capacity(compact.len());
        let mut depth = 0;
        for character in compact.chars() {
            match character {
                '<' => depth += 1,
                '>' if depth > 0 => depth -= 1,
                '[' if self == Self::Scala => depth += 1,
                ']' if self == Self::Scala && depth > 0 => depth -= 1,
                _ if depth == 0 => plain.push(character),
                _ => {}
            }
        }
        let plain = match self {
            Self::Kotlin => plain.trim_end_matches('?'),
            _ => plain.as_str(),
        };
        let prefixes: &[&str] = match self {
            Self::Java => &["java.lang."],
            Self::Kotlin => &["kotlin.reflect.", "kotlin."],
            Self::Scala => &["java.lang.", "scala."],
            Self::Swift => &["Swift."],
            _ => &[],
        };
        prefixes
            .iter()
            .find_map(|prefix| plain.strip_prefix(prefix))
            .unwrap_or(plain)
            .to_string()
    }

    /// Whether no conversion of the language passes a value of type `argument` to a parameter of
    /// type `parameter`. Only Java, Kotlin, and Scala types that the language closes judge it.
    fn incompatible(self, argument: &str, parameter: &str) -> bool {
        match self {
            Self::Java => java_converts(argument, parameter) == Some(false),
            Self::Kotlin => kotlin_converts(argument, parameter) == Some(false),
            Self::Scala => scala_converts(argument, parameter) == Some(false),
            _ => false,
        }
    }

    /// Whether julie writes a nullable argument without its marker: `Int` for a Kotlin `Int?`
    /// value, `int` for a C# `int?` value, and `Int` for a Swift `Int!` value.
    fn drops_null_marker(self) -> bool {
        matches!(self, Self::Kotlin | Self::CSharp | Self::Swift)
    }

    /// Whether an argument of this normalized type makes the call bind at run time, so no
    /// overload is exact: a C# `dynamic` value. A VB.NET `Object` value binds late only when
    /// every overload needs a narrowing conversion from `Object`, so an overload that takes
    /// `Object` there is exact and binds it.
    fn binds_late(self, argument: &str) -> bool {
        self == Self::CSharp && argument == "dynamic"
    }

    fn language(self) -> &'static str {
        match self {
            Self::Java => "java",
            Self::Kotlin => "kotlin",
            Self::Scala => "scala",
            Self::CSharp => "csharp",
            Self::Cpp => "cpp",
            Self::Swift => "swift",
            Self::VbNet => "vbnet",
        }
    }
}

fn java_box(primitive: &str) -> Option<&'static str> {
    JAVA_PRIMITIVES
        .iter()
        .find(|(name, _)| *name == primitive)
        .map(|(_, boxed)| *boxed)
}

fn java_unbox(boxed: &str) -> Option<&'static str> {
    JAVA_PRIMITIVES
        .iter()
        .find(|(_, name)| *name == boxed)
        .map(|(primitive, _)| *primitive)
}

/// JLS 5.1.2: the widening primitive conversions.
fn java_widens(from: &str, to: &str) -> bool {
    let targets: &[&str] = match from {
        "byte" => &["short", "int", "long", "float", "double"],
        "short" | "char" => &["int", "long", "float", "double"],
        "int" => &["long", "float", "double"],
        "long" => &["float", "double"],
        "float" => &["double"],
        _ => &[],
    };
    from == to || targets.contains(&to)
}

/// Whether a method invocation converts `argument` to `parameter` (JLS 5.3: identity, widening
/// primitive, boxing, and unboxing then widening), `None` when either type is not a primitive, a
/// boxed primitive, or `String`, whose subtypes the index cannot list.
fn java_converts(argument: &str, parameter: &str) -> Option<bool> {
    let closed =
        |name: &str| name == "String" || java_box(name).is_some() || java_unbox(name).is_some();
    if !closed(argument) || !closed(parameter) {
        return None;
    }
    Some(if argument == parameter {
        true
    } else if java_box(argument).is_some() {
        java_widens(argument, parameter) || java_box(argument) == Some(parameter)
    } else if let Some(primitive) = java_unbox(argument) {
        java_box(parameter).is_some() && java_widens(primitive, parameter)
    } else {
        false
    })
}

/// Whether Kotlin passes `argument` to `parameter`, `None` when either type is not a final
/// built-in type. julie writes `Int` for an integer literal, which also fills a `Long`, `Short`,
/// or `Byte`, and `UInt` for an unsigned literal, which also fills the other unsigned types.
fn kotlin_converts(argument: &str, parameter: &str) -> Option<bool> {
    if !KOTLIN_CLOSED.contains(&argument) || !KOTLIN_CLOSED.contains(&parameter) {
        return None;
    }
    Some(
        argument == parameter
            || (argument == "Int" && matches!(parameter, "Long" | "Short" | "Byte"))
            || (argument == "UInt" && matches!(parameter, "ULong" | "UShort" | "UByte")),
    )
}

/// Whether Scala passes `argument` to `parameter`, `None` when either type is not a built-in
/// value type or `String`. Numeric widening joins the value types, and julie writes `Int` for an
/// integer literal, which also fills a `Byte`, `Short`, or `Char`. A conversion that the code
/// defines (an `implicit def` or a `given Conversion`) between these types is not seen.
fn scala_converts(argument: &str, parameter: &str) -> Option<bool> {
    if !SCALA_CLOSED.contains(&argument) || !SCALA_CLOSED.contains(&parameter) {
        return None;
    }
    let widens: &[&str] = match argument {
        "Byte" => &["Short", "Int", "Long", "Float", "Double"],
        "Short" | "Char" => &["Int", "Long", "Float", "Double"],
        "Int" => &["Long", "Float", "Double", "Byte", "Short", "Char"],
        "Long" => &["Float", "Double"],
        "Float" => &["Double"],
        _ => &[],
    };
    Some(argument == parameter || widens.contains(&parameter))
}

/// A type name without whitespace or `global::`, with an explicit framework name read as its
/// C# keyword (`System.String` is `string`). Other namespaces retain their identity.
fn csharp_normalized(written: &str) -> String {
    let compact: String = written.split_whitespace().collect();
    let unqualified = compact.strip_prefix("global::").unwrap_or(&compact);
    unqualified
        .strip_prefix("System.")
        .and_then(|framework| {
            CSHARP_ALIASES
                .iter()
                .find(|(name, _)| *name == framework)
                .map(|(_, keyword)| *keyword)
        })
        .unwrap_or(unqualified)
        .to_string()
}

/// The name a C# type has in the index (`Linq.JValue` and `JValue<T>` are `JValue`), `None` for
/// a keyword, an array, or a pointer.
fn csharp_type_name(written: &str) -> Option<&str> {
    let base = written.trim_end_matches('?');
    if CSHARP_VALUE_KEYWORDS.contains(&base)
        || CSHARP_REFERENCE_KEYWORDS.contains(&base)
        || base.ends_with(']')
        || base.ends_with('*')
    {
        return None;
    }
    let plain = base.split('<').next().unwrap_or(base);
    let name = plain.rsplit(['.', ':']).next().unwrap_or(plain);
    (!name.is_empty()).then_some(name)
}

/// Whether a C# type is a reference type, where `?` only annotates and does not change the
/// type: `string`, `object`, `dynamic`, an array, or a name that the index defines only as a
/// class, an interface, or a delegate.
fn csharp_is_reference(written: &str, references: &HashSet<String>) -> bool {
    let base = written.trim_end_matches('?');
    CSHARP_REFERENCE_KEYWORDS.contains(&base)
        || base.ends_with(']')
        || csharp_type_name(base).is_some_and(|name| references.contains(name))
}

/// Whether a C# parameter can take a nullable value: every type except a non-nullable value
/// keyword, `string`, and an array. A nullable value boxes to `object` and to an interface, a
/// generic type parameter takes it, and a user-defined conversion can take it to another type.
fn csharp_takes_null(written: Option<&str>) -> bool {
    written.is_none_or(|written| {
        written.ends_with('?')
            || !(CSHARP_VALUE_KEYWORDS.contains(&written)
                || written == "string"
                || written.ends_with(']'))
    })
}

/// The names of the C# reference types among the parameter types of `members`: a name that the
/// index defines only as a class, an interface, or a delegate, and a name that the index does not
/// define and that names a framework class or interface ([`csharp_framework_reference`]). The
/// second set holds those framework names that are classes, which no nullable value converts to:
/// a value type cannot derive from a class, and a user-defined conversion from a value type does
/// not apply to its nullable form.
fn csharp_reference_types(
    conn: &Connection,
    members: &[Member],
) -> Result<(HashSet<String>, HashSet<String>), QueryError> {
    let names: HashSet<&str> = members
        .iter()
        .flat_map(|member| member.parameters.iter().flatten())
        .filter_map(|parameter| parameter.written.as_deref().and_then(csharp_type_name))
        .collect();
    let mut stmt = conn.prepare(CSHARP_TYPE_KINDS_SQL)?;
    let mut references = HashSet::new();
    let mut framework_classes = HashSet::new();
    for name in names {
        let kinds: Vec<String> = stmt
            .query_map(params![name], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let reference = if kinds.is_empty() {
            let framework = csharp_framework_reference(name);
            if framework && !names_an_interface(name) {
                framework_classes.insert(name.to_string());
            }
            framework
        } else {
            kinds
                .iter()
                .all(|kind| matches!(kind.as_str(), "class" | "interface" | "delegate"))
        };
        if reference {
            references.insert(name.to_string());
        }
    }
    Ok((references, framework_classes))
}

/// The .NET naming rule for an interface: `I` and then a capital letter (`IEnumerable`).
fn names_an_interface(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next() == Some('I') && chars.next().is_some_and(char::is_uppercase)
}

/// Whether a C# type name that the index does not define names a framework class or interface:
/// a name of [`CSHARP_FRAMEWORK_REFERENCES`], or a name that ends in `Exception` or `Attribute`,
/// which .NET requires of a class that derives from those.
fn csharp_framework_reference(name: &str) -> bool {
    CSHARP_FRAMEWORK_REFERENCES.contains(&name)
        || ["Exception", "Attribute"]
            .iter()
            .any(|suffix| name.len() > suffix.len() && name.ends_with(suffix))
}

/// A VB.NET type name in lower case (VB.NET ignores case), with a framework name read as its
/// keyword (`System.Int32` is `integer`).
fn vbnet_normalized(written: &str) -> String {
    let compact: String = written
        .split_whitespace()
        .collect::<String>()
        .to_ascii_lowercase();
    let unqualified = compact.strip_prefix("system.").unwrap_or(&compact);
    VBNET_ALIASES
        .iter()
        .find(|(name, _)| *name == unqualified)
        .map_or(unqualified, |(_, keyword)| *keyword)
        .to_string()
}

/// A C++ type the way julie spells an argument type: no reference, `const` and `volatile` of the
/// pointee first, and no top-level qualifier, which a call never sees (`const Point&` and
/// `Point const` are `Point`, `char const* const` is `const char*`).
fn cpp_canonical(written: &str) -> String {
    let spaced = written
        .replace('&', " ")
        .replace('*', " * ")
        .replace("constexpr", "const");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    let qualifier = |token: &&str| matches!(*token, "const" | "volatile");
    let Some(last_star) = tokens.iter().rposition(|token| *token == "*") else {
        return tokens
            .iter()
            .filter(|token| !qualifier(token))
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
    };
    let first_star = tokens
        .iter()
        .position(|token| *token == "*")
        .unwrap_or(last_star);
    let pointee = &tokens[..first_star];
    let mut words: Vec<&str> = ["const", "volatile"]
        .into_iter()
        .filter(|word| pointee.contains(word))
        .collect();
    words.extend(pointee.iter().filter(|token| !qualifier(token)));
    let mut text = words.join(" ");
    for token in &tokens[first_star..=last_star] {
        if *token == "*" {
            text.push('*');
        } else {
            text.push(' ');
            text.push_str(token);
        }
    }
    text
}

/// The written type of a C++ parameter without its name and default value, `None` for an array,
/// a function pointer, or a parameter whose name the text does not end with.
fn cpp_parameter_type(segment: &str, name: &str) -> Option<String> {
    let declaration = default_start(segment)
        .map_or(segment, |at| &segment[..at])
        .trim();
    if declaration.contains(['(', '[']) || name.is_empty() {
        return None;
    }
    let written = declaration.strip_suffix(name)?;
    if written.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let written = written.trim();
    (!written.is_empty()).then(|| written.to_string())
}

/// The written type of a Swift parameter after its colon, without a default value, attributes,
/// or an ownership modifier (`inout`, `borrowing`, `consuming`, `__owned`).
fn swift_parameter_type(segment: &str) -> Option<String> {
    let declaration = default_start(segment).map_or(segment, |at| &segment[..at]);
    let (_, written) = declaration.split_once(':')?;
    let words: Vec<&str> = written
        .split_whitespace()
        .skip_while(|word| {
            word.starts_with('@')
                || matches!(
                    *word,
                    "inout" | "borrowing" | "consuming" | "__owned" | "__shared"
                )
        })
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// The written type of a C# parameter, `None` when a modifier changes how an argument fills it.
fn csharp_parameter_type(segment: &str) -> Option<String> {
    let mut text = segment.trim();
    while text.starts_with('[') {
        text = after_attribute_group(text)?.trim_start();
    }
    let text = default_start(text).map_or(text, |at| &text[..at]).trim();
    let first = text.split_whitespace().next()?;
    if CSHARP_UNMATCHED_MODIFIERS.contains(&first) {
        return None;
    }
    let (written, _name) = text.rsplit_once(char::is_whitespace)?;
    Some(csharp_normalized(written))
}

/// The external label of a Swift parameter: `None` for `_`, the first word of `with a: Int`, and
/// the name of `a: Int`.
fn swift_label(segment: &str, name: &str) -> Option<String> {
    let head = segment.split(':').next().unwrap_or_default();
    let words: Vec<&str> = head
        .split_whitespace()
        .filter(|word| !word.starts_with('@'))
        .collect();
    match words.as_slice() {
        [label, _, ..] if *label == "_" => None,
        [label, _, ..] => Some((*label).to_string()),
        _ => Some(name.to_string()),
    }
}

/// The written type of a Kotlin parameter (`x: Box?` gives `Box?`).
fn kotlin_written_type(segment: &str) -> Option<&str> {
    let declaration = default_start(segment).map_or(segment, |at| &segment[..at]);
    let (_, written) = declaration.split_once(':')?;
    Some(written.trim())
}

/// The type of a Kotlin or Scala parameter: julie's type fact, which drops a qualifier
/// (`b.Node` is `Node`) and the `?` of a Kotlin nullable type. A qualified declared type keeps its
/// qualifier, and a Kotlin nullable type keeps its `?` for the text that names the overload.
fn declared_parameter_type(rules: Rules, segment: &str, fact: Option<&String>) -> Option<String> {
    let declared = kotlin_written_type(segment).filter(|declared| !declared.is_empty());
    let fact = fact?;
    match declared {
        Some(declared) if qualified_at_top(declared) => Some(declared.to_string()),
        Some(declared)
            if rules == Rules::Kotlin && declared.ends_with('?') && !fact.ends_with('?') =>
        {
            Some(format!("{fact}?"))
        }
        _ => Some(fact.clone()),
    }
}

/// Whether a written type has a `.` outside its type arguments (`b.Node`, not `List<b.Node>`).
fn qualified_at_top(written: &str) -> bool {
    let mut depth = 0usize;
    for character in written.chars() {
        match character {
            '<' | '[' | '(' => depth += 1,
            '>' | ']' | ')' => depth = depth.saturating_sub(1),
            '.' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

/// The names in the first `<…>` of a declaration head, before its parameter list (`fun <T> f`,
/// `class Box<T : Any>`, `func f<T: P>`): Kotlin and Swift type parameters.
pub(super) fn type_parameters(signature: &str) -> Vec<String> {
    let head = signature.split('(').next().unwrap_or_default();
    let Some(open) = head.find('<') else {
        return Vec::new();
    };
    let Some(close) = head[open..].find('>') else {
        return Vec::new();
    };
    head[open + 1..open + close]
        .split(',')
        .filter_map(|parameter| {
            parameter
                .split(':')
                .next()?
                .split_whitespace()
                .last()
                .map(str::to_string)
        })
        .collect()
}

#[derive(Clone, Debug)]
struct Parameter {
    name: String,
    label: Option<String>,
    /// The type a call's argument type is compared with.
    written: Option<String>,
    /// The type as the declaration writes it, for the basis of an exclusion.
    shown: Option<String>,
    optional: bool,
    variadic: bool,
    /// A parameter that can take a nullable value of a language where julie drops the marker
    /// ([`Rules::drops_null_marker`]): a Kotlin `Box?`, a type parameter, or a type the index
    /// does not know; any C# type but a value keyword, `string`, or an array; a Swift optional,
    /// a type parameter, or a type that is not a built-in value type.
    takes_null: bool,
    /// A parameter whose type an argument can have when it is a nullable value that julie wrote
    /// without its marker, and that does not take that value: a Kotlin parameter that takes no
    /// null, a C# type that can be a value type, a Swift type that is not optional.
    hides_null: bool,
}

#[derive(Clone, Debug)]
struct Member {
    display: String,
    /// The arguments a call may pass, widened by the methods of the name in the base types: a
    /// call through a base reaches the override with the base's defaults.
    arity: Option<Arity>,
    parameters: Option<Vec<Parameter>>,
    /// A base type has a method of the name, whose parameter names and labels a call through the
    /// base uses.
    inherits: bool,
    /// The file of the overload and its symbol, where its parameter types are named.
    path: String,
    symbol_id: Option<String>,
}

impl Member {
    fn place(&self) -> Place<'_> {
        Place {
            path: &self.path,
            scope: self.symbol_id.as_deref(),
        }
    }
}

/// A call that the overload rules judge: its argument facts and where it is written.
pub(crate) struct Call<'a> {
    pub conn: &'a Connection,
    pub args: &'a ArgumentFacts,
    pub path: &'a str,
    /// The symbol that holds the call, whose namespaces and imports name its argument types.
    pub caller: Option<&'a str>,
    /// Where the called name is written, so its argument list can be read.
    pub site: Option<Site>,
}

/// The line (from 1) and the column (from 0) of a called name.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Site {
    pub line: usize,
    pub column: Option<usize>,
}

impl Call<'_> {
    fn place(&self) -> Place<'_> {
        Place {
            path: self.path,
            scope: self.caller,
        }
    }
}

/// What the argument facts tell about the overloads a call binds.
enum Decision {
    /// The one overload whose parameter types equal the argument types.
    Exact(usize),
    /// Some of the overloads the call fits: the exact overload, or, when an argument is a
    /// nullable value that julie wrote without its marker, one of the others, which take that
    /// value; or the Scala overloads other than an exact one that needs a default.
    Among(Vec<usize>),
    /// Every overload the call fits.
    Open,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fit {
    No,
    /// `mismatch` when an argument's known type differs from the known type of its parameter, so
    /// an exact overload ranks above this one.
    Possible {
        mismatch: bool,
    },
    /// Every argument has the type of the parameter it fills; `defaults` when the call leaves a
    /// parameter with a default value out.
    Exact {
        defaults: bool,
    },
}

/// The overloads of one target: the target first, then the other overloads of its name, owner,
/// kind, and file. A constructor adds the primary constructor of its class, or an overload of
/// unknown parameters for a constructor the index lists no symbol for.
pub(crate) struct OverloadSet {
    rules: Rules,
    members: Vec<Member>,
    /// The C# reference types among the parameter types ([`csharp_reference_types`]).
    references: HashSet<String>,
    names: Rc<TypeNames>,
    /// The name a call of the overloads writes: the method, or the class of a constructor.
    called: String,
    root: PathBuf,
    sources: RefCell<HashMap<String, Option<Rc<String>>>>,
}

/// What the overload sets of one project share, so that many sets read the namespaces and imports
/// of the project once and prepare the large judge query once.
struct ProjectReads<'c> {
    conn: &'c Connection,
    root: &'c Path,
    names: HashMap<&'static str, Rc<TypeNames>>,
    accounting: Option<Accounting<'c>>,
    /// The answers of [`sections::inherited_methods`], which the overloads of a type share.
    inherited: HashMap<InheritedKey, Option<Rc<Vec<Symbol>>>>,
}

/// The type that holds a method, the name of the method, and its visibility.
type InheritedKey = (Option<String>, String, Option<String>);

impl<'c> ProjectReads<'c> {
    fn new(conn: &'c Connection, root: &'c Path) -> Self {
        Self {
            conn,
            root,
            names: HashMap::new(),
            accounting: None,
            inherited: HashMap::new(),
        }
    }

    fn type_names(&mut self, language: &'static str) -> Rc<TypeNames> {
        Rc::clone(
            self.names
                .entry(language)
                .or_insert_with(|| Rc::new(TypeNames::new(language, self.root))),
        )
    }

    fn inherited_methods(
        &mut self,
        method: &Symbol,
    ) -> Result<Option<Rc<Vec<Symbol>>>, QueryError> {
        let key = (
            method.parent_symbol_id.clone(),
            method.name.clone(),
            method.visibility.clone(),
        );
        if let Some(known) = self.inherited.get(&key) {
            return Ok(known.clone());
        }
        let accounting = self
            .accounting
            .get_or_insert_with(|| Accounting::new(self.conn, self.root, ACCOUNTING_TIME_LIMIT));
        accounting.restart_clock(ACCOUNTING_TIME_LIMIT);
        let inherited = sections::inherited_methods(accounting, method)?.map(Rc::new);
        self.inherited.insert(key, inherited.clone());
        Ok(inherited)
    }
}

impl OverloadSet {
    /// `None` unless `target` is a function, method, or constructor of a language with overloads
    /// and has another overload.
    pub(crate) fn of(
        conn: &Connection,
        root: &Path,
        target: &Symbol,
    ) -> Result<Option<Self>, QueryError> {
        Self::read(&mut ProjectReads::new(conn, root), target)
    }

    fn read(reads: &mut ProjectReads<'_>, target: &Symbol) -> Result<Option<Self>, QueryError> {
        let (conn, root) = (reads.conn, reads.root);
        let Some(rules) = Rules::of(&target.language) else {
            return Ok(None);
        };
        if !matches!(target.kind.as_str(), "function" | "method" | "constructor") {
            return Ok(None);
        }
        let constructing = target.kind == "constructor";
        let group = overload_group(conn, target)?;
        let mut primary = None;
        let mut unlisted = false;
        if constructing {
            let class = match &target.parent_symbol_id {
                Some(parent) => crate::queries::get_symbol_by_id(conn, parent)?,
                None => None,
            };
            match class {
                Some(class)
                    if class.kind == "class"
                        && matches!(rules, Rules::Kotlin | Rules::Scala | Rules::CSharp)
                        && has_primary_constructor(&class) =>
                {
                    primary = Some(class);
                }
                _ => unlisted = !arity::constructors_listed(conn, target)?,
            }
        }
        if group.len() + usize::from(primary.is_some() || unlisted) < 2 {
            return Ok(None);
        }
        let mut members = Vec::new();
        for symbol in group.iter().chain(primary.iter()) {
            members.push(member(reads, rules, symbol, constructing)?);
        }
        if unlisted {
            members.push(Member {
                display: format!("{}(…)", target.name),
                arity: None,
                parameters: None,
                inherits: false,
                path: target.path.clone(),
                symbol_id: None,
            });
        }
        let references = if rules == Rules::CSharp {
            let (references, framework_classes) = csharp_reference_types(conn, &members)?;
            for parameter in members
                .iter_mut()
                .flat_map(|member| member.parameters.iter_mut().flatten())
            {
                if let Some(written) = parameter.written.take() {
                    let reference = csharp_is_reference(&written, &references);
                    parameter.hides_null = !written.ends_with('?') && !reference;
                    if csharp_type_name(&written)
                        .is_some_and(|name| framework_classes.contains(name))
                    {
                        parameter.takes_null = false;
                    }
                    parameter.written = Some(if reference {
                        written.trim_end_matches('?').to_string()
                    } else {
                        written
                    });
                }
            }
            references
        } else {
            HashSet::new()
        };
        let called = if constructing {
            constructed_name(conn, target)?
        } else {
            target.name.clone()
        };
        Ok((members.len() > 1).then_some(Self {
            rules,
            members,
            references,
            names: reads.type_names(rules.language()),
            called,
            root: root.to_path_buf(),
            sources: RefCell::new(HashMap::new()),
        }))
    }

    /// The normalized type of an argument, without the `?` of a C# reference type, which only
    /// annotates it.
    fn argument_type(&self, written: &str) -> String {
        let normalized = self.rules.normalized(written);
        if self.rules == Rules::CSharp
            && normalized.ends_with('?')
            && csharp_is_reference(&normalized, &self.references)
        {
            return normalized.trim_end_matches('?').to_string();
        }
        normalized
    }

    /// For each argument of the call, whether its source shows a value that cannot be null
    /// ([`plain_values`]); empty when the argument list cannot be read.
    fn plain_values(&self, call: &Call) -> Vec<bool> {
        let dialect = match self.rules {
            Rules::CSharp => Dialect::CSharp,
            Rules::Kotlin => Dialect::Kotlin,
            Rules::Swift => Dialect::Swift,
            _ => return Vec::new(),
        };
        let Some(site) = call.site else {
            return Vec::new();
        };
        let Some(source) = self.source(call.path) else {
            return Vec::new();
        };
        let Some(texts) = argument_texts(&source, site.line, site.column, &self.called) else {
            return Vec::new();
        };
        if Some(texts.len()) != call.args.argument_count() {
            return Vec::new();
        }
        texts
            .iter()
            .map(|text| {
                plain_value(call.conn, dialect, text, call.caller, &|path| {
                    self.source(path)
                })
                .unwrap_or(false)
            })
            .collect()
    }

    fn source(&self, path: &str) -> Option<Rc<String>> {
        if let Some(source) = self.sources.borrow().get(path) {
            return source.clone();
        }
        let source = std::fs::read_to_string(self.root.join(path))
            .ok()
            .map(Rc::new);
        self.sources
            .borrow_mut()
            .insert(path.to_string(), source.clone());
        source
    }

    fn fit(&self, member: &Member, call: &Call) -> Fit {
        let args = call.args;
        if let (Some(arity), Some(count)) = (&member.arity, args.count)
            && !arity.fits(count)
        {
            return Fit::No;
        }
        let unknown = Fit::Possible { mismatch: false };
        let Some(parameters) = &member.parameters else {
            return unknown;
        };
        let Some(slots) = self.slots(parameters, args) else {
            return if member.inherits { unknown } else { Fit::No };
        };
        let Some(types) = &args.types else {
            return unknown;
        };
        if args.argument_count() != Some(types.len()) {
            return unknown;
        }
        let mut exact = true;
        let mut mismatch = false;
        for (written, slot) in types.iter().zip(&slots) {
            let Some(parameter) = slot.map(|slot| &parameters[slot]) else {
                exact = false;
                continue;
            };
            match (written, &parameter.written) {
                (_, _) if parameter.variadic => exact = false,
                (Some(argument), Some(declared)) => {
                    let argument = self.argument_type(argument);
                    let same = self.names.same(
                        call.conn,
                        &argument,
                        call.place(),
                        declared,
                        member.place(),
                    );
                    match same {
                        Same::Yes => {}
                        Same::No => {
                            exact = false;
                            mismatch = true;
                            if self.rules.incompatible(&argument, declared) {
                                return Fit::No;
                            }
                        }
                        Same::Unknown => exact = false,
                    }
                }
                _ => exact = false,
            }
        }
        if !exact {
            return Fit::Possible { mismatch };
        }
        let filled: Vec<usize> = slots.iter().flatten().copied().collect();
        let left_out = (0..parameters.len()).filter(|index| !filled.contains(index));
        let mut defaults = false;
        for index in left_out {
            if !parameters[index].optional {
                return unknown;
            }
            defaults = true;
        }
        Fit::Exact { defaults }
    }

    /// The parameter each argument fills, `None` for an argument whose parameter the facts do not
    /// tell; the outer `None` when a name or a label fits no parameter.
    fn slots(&self, parameters: &[Parameter], args: &ArgumentFacts) -> Option<Vec<Option<usize>>> {
        let count = args.argument_count()?;
        if let Some(labels) = args.labels.as_ref().filter(|_| self.rules == Rules::Swift) {
            return swift_slots(parameters, labels, args.types.as_deref());
        }
        let names = args.names.as_ref();
        let mut slots = Vec::with_capacity(count);
        for index in 0..count {
            match names.and_then(|names| names.get(index)).cloned().flatten() {
                Some(name) => {
                    let slot = parameters.iter().position(|p| p.name == name)?;
                    slots.push(Some(slot));
                }
                None => {
                    let slot = index.min(parameters.len().saturating_sub(1));
                    let fills = index < parameters.len()
                        || parameters.last().is_some_and(|last| last.variadic);
                    slots.push(fills.then_some(slot));
                }
            }
        }
        Some(slots)
    }

    fn fits(&self, call: &Call) -> Vec<Fit> {
        self.members
            .iter()
            .map(|member| self.fit(member, call))
            .collect()
    }

    /// The overloads the call can bind, by index (the target is 0), `None` when the call records
    /// no argument facts.
    pub(crate) fn bound(&self, call: &Call) -> Option<Vec<usize>> {
        call.args.argument_count()?;
        let fits = self.fits(call);
        Some(match self.decide(&fits, call) {
            Decision::Exact(index) => vec![index],
            Decision::Among(indexes) => indexes,
            Decision::Open => fits
                .iter()
                .enumerate()
                .filter(|(_, fit)| **fit != Fit::No)
                .map(|(index, _)| index)
                .collect(),
        })
    }

    /// The one overload whose parameter types equal the argument types and that the language
    /// picks over every other overload the call fits ([`Self::decide`]), `None` when the facts
    /// leave more than one.
    pub(crate) fn exact_binding(&self, call: &Call) -> Option<usize> {
        match self.decide(&self.fits(call), call) {
            Decision::Exact(index) => Some(index),
            Decision::Among(_) | Decision::Open => None,
        }
    }

    /// The exact overload decides: an identity conversion ranks above every other, and one that
    /// leaves no default out wins over those that do. One that leaves a default out decides only
    /// when every other overload the call fits has an argument of another known type, since an
    /// overload of unknown types can take the call without a default. In Scala it decides only
    /// when the call fits no other overload, since Scala picks among the overloads that apply
    /// without a default first ([`Self::scala_without_defaults`]). julie writes `Int` for a
    /// Kotlin `Int?` value, `int` for a C# `int?` value, and `Int` for a Swift `Int!` value, so
    /// such a call binds the exact overload or one that takes the nullable value where the exact
    /// one does not. A C# `dynamic` argument binds at run time, so no overload is exact.
    fn decide(&self, fits: &[Fit], call: &Call) -> Decision {
        let args = call.args;
        let exact = |defaults: bool| -> Vec<usize> {
            fits.iter()
                .enumerate()
                .filter(|(_, fit)| **fit == Fit::Exact { defaults })
                .map(|(index, _)| index)
                .collect()
        };
        let late = args
            .types
            .iter()
            .flatten()
            .flatten()
            .any(|written| self.rules.binds_late(&self.rules.normalized(written)));
        if late {
            return Decision::Open;
        }
        let chosen = match (exact(false).as_slice(), exact(true).as_slice()) {
            ([only], _) => *only,
            ([], [only]) => {
                let outranked = fits.iter().enumerate().all(|(index, fit)| {
                    index == *only
                        || *fit == Fit::No
                        || (self.rules != Rules::Scala && *fit == Fit::Possible { mismatch: true })
                });
                if !outranked {
                    return self.scala_without_defaults(*only, fits, call);
                }
                *only
            }
            _ => return Decision::Open,
        };
        if !self.rules.drops_null_marker() {
            return Decision::Exact(chosen);
        }
        let takers = self.null_takers(chosen, fits, call);
        if takers.is_empty() {
            return Decision::Exact(chosen);
        }
        let mut among = vec![chosen];
        among.extend(takers);
        among.sort_unstable();
        Decision::Among(among)
    }

    /// Scala picks among the overloads that apply without a default when there is one, so an
    /// exact overload that leaves a default out loses to an overload that certainly applies
    /// without one (`r(x: Any)` wins over `r(x: Int, extra: Int = 0)` for an `Int`): the call
    /// binds one of the other overloads it fits. Elsewhere, and when no other overload certainly
    /// applies, the call stays open.
    fn scala_without_defaults(&self, defaulted: usize, fits: &[Fit], call: &Call) -> Decision {
        if self.rules != Rules::Scala {
            return Decision::Open;
        }
        let others: Vec<usize> = fits
            .iter()
            .enumerate()
            .filter(|(index, fit)| *index != defaulted && **fit != Fit::No)
            .map(|(index, _)| index)
            .collect();
        if others
            .iter()
            .any(|&index| self.applies_without_defaults(&self.members[index], call))
        {
            Decision::Among(others)
        } else {
            Decision::Open
        }
    }

    /// Whether every parameter of a Scala overload takes an argument of the call, and each
    /// argument has the parameter's type or fills an `Any` parameter.
    fn applies_without_defaults(&self, member: &Member, call: &Call) -> bool {
        let args = call.args;
        let Some(parameters) = &member.parameters else {
            return false;
        };
        let (Some(slots), Some(types)) = (self.slots(parameters, args), &args.types) else {
            return false;
        };
        let filled: Vec<usize> = slots.iter().flatten().copied().collect();
        if filled.len() != slots.len()
            || slots.len() != types.len()
            || (0..parameters.len()).any(|index| !filled.contains(&index))
        {
            return false;
        }
        types.iter().zip(&slots).all(|(written, slot)| {
            let Some(parameter) = slot.map(|slot| &parameters[slot]) else {
                return false;
            };
            if parameter.variadic {
                return false;
            }
            match (written, parameter.written.as_deref()) {
                (_, Some("Any")) => true,
                (Some(argument), Some(declared)) => {
                    self.names.same(
                        call.conn,
                        &self.argument_type(argument),
                        call.place(),
                        declared,
                        member.place(),
                    ) == Same::Yes
                }
                _ => false,
            }
        })
    }

    /// The other overloads the call fits that take an argument as a nullable value that julie
    /// wrote without its marker, where the chosen overload does not take it. An overload of
    /// unknown parameters may take it; a parameter of the chosen one's value type does not.
    fn null_takers(&self, chosen: usize, fits: &[Fit], call: &Call) -> Vec<usize> {
        let args = call.args;
        let chosen_member = &self.members[chosen];
        let others = fits
            .iter()
            .enumerate()
            .filter(|(index, fit)| *index != chosen && **fit != Fit::No)
            .map(|(index, _)| index);
        let chosen_slots = self.members[chosen]
            .parameters
            .as_ref()
            .and_then(|parameters| Some((parameters, self.slots(parameters, args)?)));
        let Some((chosen_parameters, chosen_slots)) = chosen_slots else {
            return others.collect();
        };
        let hiding: Vec<bool> = chosen_slots
            .iter()
            .map(|own| own.is_some_and(|slot| chosen_parameters[slot].hides_null))
            .collect();
        if !hiding.contains(&true) {
            return Vec::new();
        }
        let plain = self.plain_values(call);
        let hidden = hiding
            .iter()
            .enumerate()
            .any(|(at, hides)| *hides && !plain.get(at).copied().unwrap_or(false));
        if !hidden {
            return Vec::new();
        }
        others
            .filter(|&index| {
                let member = &self.members[index];
                let Some(parameters) = &member.parameters else {
                    return true;
                };
                let Some(slots) = self.slots(parameters, args) else {
                    return false;
                };
                chosen_slots
                    .iter()
                    .zip(&slots)
                    .enumerate()
                    .any(|(at, (own, other))| {
                        if plain.get(at).copied().unwrap_or(false) {
                            return false;
                        }
                        let Some(own) = own.map(|slot| &chosen_parameters[slot]) else {
                            return false;
                        };
                        let Some(other) = other.map(|slot| &parameters[slot]) else {
                            return own.hides_null;
                        };
                        let value_type = match (&own.written, &other.written) {
                            (Some(own_type), Some(other_type)) => {
                                self.names.same(
                                    call.conn,
                                    other_type,
                                    member.place(),
                                    own_type,
                                    chosen_member.place(),
                                ) == Same::Yes
                            }
                            _ => false,
                        };
                        own.hides_null && other.takes_null && !value_type
                    })
            })
            .collect()
    }

    /// The basis of an exclusion when the call binds only other overloads than the target.
    pub(crate) fn exclusion_basis(&self, call: &Call) -> Option<String> {
        let args = call.args;
        let bound = self.bound(call)?;
        if bound.is_empty() || bound.contains(&0) {
            return None;
        }
        let names: Vec<String> = bound
            .iter()
            .take(2)
            .map(|&index| format!("`{}`", self.members[index].display))
            .collect();
        let more = bound.len().saturating_sub(2);
        let overloads = match (names.as_slice(), more) {
            ([one], _) => one.clone(),
            ([first, second], 0) => format!("{first} or {second}"),
            ([first, second], more) => format!("{first}, {second}, or {more} more"),
            _ => return None,
        };
        let what = match args.describe() {
            Some(types) => format!("arguments `{types}` bind"),
            None if args.count == Some(1) => "1 arg fits".to_string(),
            None => format!("{} args fit", args.count?),
        };
        Some(format!("{what} only {overloads}"))
    }
}

/// The parameter each Swift argument fills by its label. An argument with no label and no known
/// type may be a trailing closure, which leaves out its label, so it can also fill a labeled
/// parameter that can take a closure.
fn swift_slots(
    parameters: &[Parameter],
    labels: &[Option<String>],
    types: Option<&[Option<String>]>,
) -> Option<Vec<Option<usize>>> {
    let mut slots = Vec::with_capacity(labels.len());
    let mut next = 0;
    let mut in_variadic: Option<usize> = None;
    for (index, label) in labels.iter().enumerate() {
        let may_trail = label.is_none()
            && types.is_none_or(|types| types.get(index).is_none_or(Option::is_none));
        if let Some(variadic) = in_variadic
            && label.is_none()
        {
            slots.push(Some(variadic));
            continue;
        }
        in_variadic = None;
        loop {
            let parameter = parameters.get(next)?;
            if parameter.label == *label
                || (may_trail && swift_takes_closure(parameter.written.as_deref()))
            {
                slots.push(Some(next));
                if parameter.variadic {
                    in_variadic = Some(next);
                }
                next += 1;
                break;
            }
            if !(parameter.optional || parameter.variadic) {
                return None;
            }
            next += 1;
        }
    }
    parameters[next.min(parameters.len())..]
        .iter()
        .all(|parameter| parameter.optional || parameter.variadic)
        .then_some(slots)
}

/// Whether a Swift parameter of this type can take a closure: a function type, or a name that
/// is not a built-in value type, since a type alias can name a function type.
fn swift_takes_closure(written: Option<&str>) -> bool {
    let Some(written) = written else {
        return true;
    };
    if written.contains("->") {
        return true;
    }
    let plain = written.trim_end_matches(['?', '!']);
    !(plain.starts_with(['[', '(']) || SWIFT_VALUE_TYPES.contains(&plain))
}

const SWIFT_VALUE_TYPES: [&str; 18] = [
    "Int",
    "Int8",
    "Int16",
    "Int32",
    "Int64",
    "UInt",
    "UInt8",
    "UInt16",
    "UInt32",
    "UInt64",
    "Double",
    "Float",
    "Bool",
    "String",
    "Character",
    "Substring",
    "Float16",
    "Float80",
];

fn has_primary_constructor(class: &Symbol) -> bool {
    class.signature.as_deref().is_some_and(|signature| {
        signature
            .find(class.name.as_str())
            .is_some_and(|at| signature[at + class.name.len()..].contains('('))
    })
}

fn member(
    reads: &mut ProjectReads<'_>,
    rules: Rules,
    symbol: &Symbol,
    constructing: bool,
) -> Result<Member, QueryError> {
    let (conn, root) = (reads.conn, reads.root);
    let shape = arity::definition_shape(conn, root, symbol, constructing, None)?;
    let Some(shape) = shape else {
        return Ok(Member {
            display: format!("{}(…)", symbol.name),
            arity: None,
            parameters: None,
            inherits: false,
            path: symbol.path.clone(),
            symbol_id: Some(symbol.symbol_id.clone()),
        });
    };
    let facts: HashMap<String, String> = if rules == Rules::CSharp {
        HashMap::new()
    } else {
        let mut stmt = conn.prepare(PARAMETER_TYPES_SQL)?;
        stmt.query_map(params![symbol.symbol_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<_, _>>()?
    };
    let generics: Vec<String> = if matches!(rules, Rules::Kotlin | Rules::Swift) {
        let owner = match &symbol.parent_symbol_id {
            Some(parent) => conn
                .query_row(
                    "SELECT signature FROM symbols WHERE symbol_id = ?1",
                    params![parent],
                    |row| row.get::<_, Option<String>>(0),
                )
                .optional()?
                .flatten(),
            None => None,
        };
        symbol
            .signature
            .iter()
            .chain(owner.iter())
            .flat_map(|signature| type_parameters(signature))
            .collect()
    } else {
        Vec::new()
    };
    let parameters: Vec<Parameter> = shape
        .formals
        .iter()
        .map(|formal| parameter(rules, formal, &facts, &generics))
        .collect();
    let types: Vec<String> = parameters
        .iter()
        .map(|parameter| {
            let shown = parameter.shown.as_deref().unwrap_or("?");
            if rules == Rules::Swift {
                format!("{}: {shown}", parameter.label.as_deref().unwrap_or("_"))
            } else {
                shown.to_string()
            }
        })
        .collect();
    let display_name = if symbol.kind == "class" || symbol.kind == "constructor" {
        constructed_name(conn, symbol)?
    } else {
        symbol.name.clone()
    };
    let (arity, inherits) = match symbol.kind.as_str() {
        "method" => match reads.inherited_methods(symbol)? {
            Some(inherited) if inherited.is_empty() => (Some(shape.arity), false),
            Some(inherited) => {
                let mut group = vec![symbol.clone()];
                group.extend(inherited.iter().cloned());
                (arity::group_arity(conn, root, &group, constructing)?, true)
            }
            None => (None, true),
        },
        _ => (Some(shape.arity), false),
    };
    Ok(Member {
        display: format!("{display_name}({})", types.join(", ")),
        arity,
        parameters: Some(parameters),
        inherits,
        path: symbol.path.clone(),
        symbol_id: Some(symbol.symbol_id.clone()),
    })
}

fn constructed_name(conn: &Connection, symbol: &Symbol) -> Result<String, QueryError> {
    if symbol.kind == "class" {
        return Ok(symbol.name.clone());
    }
    let parent = match &symbol.parent_symbol_id {
        Some(parent) => conn
            .query_row(
                "SELECT name FROM symbols WHERE symbol_id = ?1",
                params![parent],
                |row| row.get::<_, String>(0),
            )
            .optional()?,
        None => None,
    };
    Ok(parent.unwrap_or_else(|| symbol.name.clone()))
}

fn parameter(
    rules: Rules,
    formal: &Formal,
    facts: &HashMap<String, String>,
    generics: &[String],
) -> Parameter {
    let shown = match rules {
        Rules::CSharp => csharp_parameter_type(&formal.segment),
        Rules::Cpp => cpp_parameter_type(&formal.segment, &formal.name),
        Rules::Swift => swift_parameter_type(&formal.segment),
        Rules::Kotlin | Rules::Scala => {
            declared_parameter_type(rules, &formal.segment, facts.get(&formal.name))
        }
        _ => facts.get(&formal.name).cloned(),
    };
    let written = shown.as_deref().map(|shown| rules.normalized(shown));
    let generic = |name: &str| generics.iter().any(|generic| generic == name);
    let takes_null = match rules {
        Rules::Kotlin => match kotlin_written_type(&formal.segment) {
            Some(declared) => declared.ends_with('?') || written.is_none() || generic(declared),
            None => true,
        },
        Rules::CSharp => csharp_takes_null(written.as_deref()),
        Rules::Swift => written.as_deref().is_none_or(|written| {
            written.ends_with(['?', '!'])
                || generic(written)
                || !(SWIFT_VALUE_TYPES.contains(&written) || written.starts_with('['))
        }),
        _ => false,
    };
    let hides_null = match rules {
        Rules::Kotlin => !takes_null,
        Rules::Swift => written
            .as_deref()
            .is_some_and(|written| !written.ends_with(['?', '!'])),
        _ => false,
    };
    Parameter {
        name: formal.name.clone(),
        label: (rules == Rules::Swift)
            .then(|| swift_label(&formal.segment, &formal.name))
            .flatten(),
        written,
        shown,
        optional: formal.optional,
        variadic: formal.variadic,
        takes_null,
        hides_null,
    }
}

/// The overload sets the caller walk of `blast_radius` checks a step against: a step from a
/// caller to an overload stays unless every call of the name in the caller binds only other
/// overloads.
pub(crate) struct OverloadSteps<'c> {
    reads: ProjectReads<'c>,
    sets: HashMap<String, Option<Rc<(OverloadSet, String)>>>,
    enabled: bool,
}

const CALLER_ARGUMENTS_SQL: &str = "SELECT metadata_json, path, start_line, start_column
     FROM identifiers
     WHERE containing_symbol_id = ?1 AND +name = ?2 AND +kind = 'call'";
const CALLER_PENDING_CALLS_SQL: &str = "SELECT COUNT(*) FROM pending_relationships
     WHERE from_symbol_id = ?1 AND target_terminal_name = ?2 AND kind = 'calls'";
const CALLER_RELATIONSHIP_CALLS_SQL: &str = "SELECT COUNT(*) FROM relationships r
     JOIN symbols t ON t.symbol_id = r.to_symbol_id
     WHERE r.from_symbol_id = ?1 AND t.name = ?2 AND +r.kind = 'calls'";

impl<'c> OverloadSteps<'c> {
    pub(crate) fn new(conn: &'c Connection, root: &'c Path) -> Self {
        Self {
            reads: ProjectReads::new(conn, root),
            sets: HashMap::new(),
            enabled: crate::queries::has_column(conn, "identifiers", "metadata_json"),
        }
    }

    /// Whether the step from `caller` to `origin` stays in the walk.
    pub(crate) fn keeps(&mut self, caller: &str, origin: &str) -> bool {
        if !self.enabled || caller == origin {
            return true;
        }
        self.binds_origin(caller, origin).unwrap_or(true)
    }

    fn binds_origin(&mut self, caller: &str, origin: &str) -> Result<bool, QueryError> {
        let Some(entry) = self.set_of(origin)? else {
            return Ok(true);
        };
        let (set, name) = entry.as_ref();
        let conn = self.reads.conn;
        let mut stmt = conn.prepare_cached(CALLER_ARGUMENTS_SQL)?;
        let calls: Vec<(Option<String>, String, i64, i64)> = stmt
            .query_map(params![caller, name], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<Result<_, _>>()?;
        if calls.is_empty() {
            return Ok(true);
        }
        let rows: i64 = conn
            .prepare_cached(CALLER_PENDING_CALLS_SQL)?
            .query_row(params![caller, name], |row| row.get::<_, i64>(0))?
            + conn
                .prepare_cached(CALLER_RELATIONSHIP_CALLS_SQL)?
                .query_row(params![caller, name], |row| row.get::<_, i64>(0))?;
        if rows > calls.len() as i64 {
            return Ok(true);
        }
        Ok(calls.iter().any(|(metadata, path, line, column)| {
            metadata
                .as_deref()
                .and_then(ArgumentFacts::from_metadata)
                .is_none_or(|args| {
                    let call = Call {
                        conn,
                        args: &args,
                        path,
                        caller: Some(caller),
                        site: Some(Site {
                            line: *line as usize,
                            column: Some(*column as usize),
                        }),
                    };
                    set.exclusion_basis(&call).is_none()
                })
        }))
    }

    fn set_of(&mut self, origin: &str) -> Result<Option<Rc<(OverloadSet, String)>>, QueryError> {
        if let Some(entry) = self.sets.get(origin) {
            return Ok(entry.clone());
        }
        let entry = match crate::queries::get_symbol_by_id(self.reads.conn, origin)? {
            Some(symbol) => match OverloadSet::read(&mut self.reads, &symbol)? {
                Some(set) => {
                    let name = if symbol.kind == "constructor" {
                        constructed_name(self.reads.conn, &symbol)?
                    } else {
                        symbol.name.clone()
                    };
                    Some(Rc::new((set, name)))
                }
                None => None,
            },
            None => None,
        };
        self.sets.insert(origin.to_string(), entry.clone());
        Ok(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Rules, cpp_parameter_type, csharp_is_reference, csharp_normalized, csharp_parameter_type,
        csharp_takes_null, csharp_type_name, java_converts, kotlin_converts, swift_label,
        swift_parameter_type, swift_takes_closure, type_parameters,
    };
    use std::collections::HashSet;

    #[test]
    fn a_csharp_type_is_a_reference_type_only_for_a_reference_keyword_an_array_or_an_indexed_class()
    {
        let references: HashSet<String> = ["JValue".to_string()].into();
        for reference in [
            "string",
            "object?",
            "dynamic",
            "int[]",
            "JValue?",
            "Linq.JValue",
        ] {
            assert!(csharp_is_reference(reference, &references), "{reference}");
        }
        for value in ["int", "int?", "Pt", "DateTime", "T"] {
            assert!(!csharp_is_reference(value, &references), "{value}");
        }
        assert_eq!(csharp_type_name("Linq.JValue?"), Some("JValue"));
        assert_eq!(csharp_type_name("List<int>"), Some("List"));
        assert_eq!(csharp_type_name("int?"), None);
        assert_eq!(csharp_type_name("string"), None);
        assert_eq!(csharp_type_name("byte[]"), None);
    }

    #[test]
    fn a_csharp_parameter_takes_a_nullable_value_unless_it_is_a_value_keyword_a_string_or_an_array()
    {
        for takes in [
            None,
            Some("int?"),
            Some("object"),
            Some("T"),
            Some("JToken"),
        ] {
            assert!(csharp_takes_null(takes), "{takes:?}");
        }
        for refuses in ["int", "double", "string", "int[]"] {
            assert!(!csharp_takes_null(Some(refuses)), "{refuses}");
        }
    }

    #[test]
    fn a_csharp_type_name_keeps_its_namespace_and_reads_a_framework_name_as_its_keyword() {
        assert_eq!(csharp_normalized("System.String"), "string");
        assert_eq!(
            csharp_normalized("global::Newtonsoft.Json.Linq.JValue"),
            "Newtonsoft.Json.Linq.JValue"
        );
        assert_eq!(csharp_normalized("List< int >"), "List<int>");
        assert_eq!(csharp_normalized("Custom.String"), "Custom.String");
        assert_eq!(csharp_normalized("object?"), "object?");
    }

    #[test]
    fn a_csharp_parameter_with_a_modifier_has_no_exact_type_and_a_default_keeps_its_type() {
        assert_eq!(
            csharp_parameter_type("[NotNull] JValue other").as_deref(),
            Some("JValue")
        );
        assert_eq!(
            csharp_parameter_type("Dictionary<string, int> map").as_deref(),
            Some("Dictionary<string,int>")
        );
        assert_eq!(
            csharp_parameter_type("int count = 0").as_deref(),
            Some("int")
        );
        assert_eq!(csharp_parameter_type("params object[] args"), None);
        assert_eq!(csharp_parameter_type("ref int value"), None);
        assert_eq!(csharp_parameter_type("this JToken token"), None);
    }

    #[test]
    fn java_converts_by_widening_boxing_and_unboxing_and_leaves_open_types_undecided() {
        assert_eq!(java_converts("int", "long"), Some(true));
        assert_eq!(java_converts("int", "Integer"), Some(true));
        assert_eq!(java_converts("Integer", "long"), Some(true));
        assert_eq!(java_converts("char", "int"), Some(true));
        assert_eq!(java_converts("long", "int"), Some(false));
        assert_eq!(java_converts("int", "byte"), Some(false));
        assert_eq!(java_converts("int", "Long"), Some(false));
        assert_eq!(java_converts("Integer", "Long"), Some(false));
        assert_eq!(java_converts("String", "int"), Some(false));
        assert_eq!(java_converts("int", "String"), Some(false));
        assert_eq!(java_converts("int", "Object"), None);
        assert_eq!(java_converts("Box", "String"), None);
        assert_eq!(java_converts("String", "T"), None);
    }

    #[test]
    fn kotlin_converts_only_literals_between_built_in_types() {
        assert_eq!(kotlin_converts("Int", "Long"), Some(true));
        assert_eq!(kotlin_converts("UInt", "ULong"), Some(true));
        assert_eq!(kotlin_converts("Long", "Int"), Some(false));
        assert_eq!(kotlin_converts("Double", "Float"), Some(false));
        assert_eq!(kotlin_converts("Int", "String"), Some(false));
        assert_eq!(kotlin_converts("Int", "Any"), None);
        assert_eq!(kotlin_converts("Box", "String"), None);
    }

    #[test]
    fn a_type_name_drops_type_arguments_nullability_and_the_language_package() {
        assert_eq!(Rules::Java.normalized("java.lang.Class"), "Class");
        assert_eq!(Rules::Java.normalized("List<String>"), "List");
        assert_eq!(Rules::Java.normalized("Foo[]"), "Foo[]");
        assert_eq!(Rules::Kotlin.normalized("kotlin.reflect.KClass"), "KClass");
        assert_eq!(Rules::Kotlin.normalized("Box?"), "Box");
        assert_eq!(Rules::Scala.normalized("List[Int]"), "List");
        assert_eq!(Rules::Swift.normalized("Swift.Int"), "Int");
        assert_eq!(Rules::Swift.normalized("Int?"), "Int?");
    }

    #[test]
    fn a_vbnet_type_name_ignores_case_and_reads_a_framework_name_as_its_keyword() {
        assert_eq!(Rules::VbNet.normalized("Integer"), "integer");
        assert_eq!(Rules::VbNet.normalized("System.Int32"), "integer");
        assert_eq!(Rules::VbNet.normalized("Int64"), "long");
        assert_eq!(Rules::VbNet.normalized("DateTime"), "date");
        assert_eq!(
            Rules::VbNet.normalized("List(Of Integer)"),
            "list(ofinteger)"
        );
    }

    #[test]
    fn a_cpp_type_drops_references_and_top_level_qualifiers_and_puts_pointee_const_first() {
        assert_eq!(Rules::Cpp.normalized("const Point&"), "Point");
        assert_eq!(Rules::Cpp.normalized("Point const &"), "Point");
        assert_eq!(Rules::Cpp.normalized("Point&&"), "Point");
        assert_eq!(Rules::Cpp.normalized("const char*"), "const char*");
        assert_eq!(Rules::Cpp.normalized("char const* const"), "const char*");
        assert_eq!(Rules::Cpp.normalized("unsigned  int"), "unsigned int");
        assert_eq!(
            Rules::Cpp.normalized("const std::vector<int>&"),
            "std::vector"
        );
        assert_eq!(Rules::Cpp.normalized("int**"), "int**");
    }

    #[test]
    fn a_cpp_parameter_type_is_the_text_before_its_name_without_a_default() {
        assert_eq!(
            cpp_parameter_type("const Point& p", "p").as_deref(),
            Some("const Point&")
        );
        assert_eq!(cpp_parameter_type("int b = 0", "b").as_deref(), Some("int"));
        assert_eq!(cpp_parameter_type("char* s", "s").as_deref(), Some("char*"));
        assert_eq!(cpp_parameter_type("int values[]", "values"), None);
        assert_eq!(cpp_parameter_type("void (*f)(int)", "f"), None);
        assert_eq!(cpp_parameter_type("int", "a"), None);
    }

    #[test]
    fn a_swift_parameter_type_follows_the_colon_without_attributes_or_a_default() {
        assert_eq!(swift_parameter_type("_ a: Int").as_deref(), Some("Int"));
        assert_eq!(
            swift_parameter_type("with f: @escaping () -> Int").as_deref(),
            Some("() -> Int")
        );
        assert_eq!(swift_parameter_type("a: inout Int").as_deref(), Some("Int"));
        assert_eq!(
            swift_parameter_type("b: Int? = nil").as_deref(),
            Some("Int?")
        );
        assert_eq!(swift_parameter_type("a"), None);
    }

    #[test]
    fn a_swift_parameter_takes_a_trailing_closure_unless_its_type_is_a_built_in_value() {
        assert!(swift_takes_closure(Some("() -> Int")));
        assert!(swift_takes_closure(Some("((Int) -> Void)?")));
        assert!(swift_takes_closure(Some("Handler")));
        assert!(swift_takes_closure(None));
        assert!(!swift_takes_closure(Some("Int")));
        assert!(!swift_takes_closure(Some("String?")));
        assert!(!swift_takes_closure(Some("[Int]")));
    }

    #[test]
    fn a_swift_label_is_the_first_word_the_name_or_none_for_an_underscore() {
        assert_eq!(swift_label("_ a: Int", "a"), None);
        assert_eq!(swift_label("with a: Int", "a").as_deref(), Some("with"));
        assert_eq!(swift_label("a: Int = 1", "a").as_deref(), Some("a"));
        assert_eq!(
            swift_label("for key: @escaping () -> Void", "key").as_deref(),
            Some("for")
        );
    }

    #[test]
    fn kotlin_type_parameters_come_from_the_head_before_the_parameter_list() {
        assert_eq!(type_parameters("fun <T> run(x: T)"), ["T"]);
        assert_eq!(
            type_parameters("class Box<out T : Any, R>(v: T)"),
            ["T", "R"]
        );
        assert!(type_parameters("fun run(x: List<Int>)").is_empty());
    }
}
