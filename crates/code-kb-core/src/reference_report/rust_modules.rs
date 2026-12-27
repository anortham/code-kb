//! The file that a Rust module path names (`relationships::extract()`), read the way Rust reads
//! it: from the module of the site, through `crate`, `self`, `super`, the `use` rows of the file,
//! its child modules, its glob imports, and the crates of the project.
//!
//! Many folders of one crate can hold a module of the same name, so the name alone never tells
//! which one a path means. When the path leads to a module file, the definition is the one that
//! this file holds or re-exports, and a top-level definition in any other file is ruled out. When
//! the index does not show the name there (a macro can hold the `pub use`), the path reaches the
//! one definition below that module and rules out no other; with none or several it decides
//! nothing.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, params};

use super::sections::{cargo_package_name, is_glob};
use super::{Accounting, Claim, Definition, NameRow, QueryError, SiteLabel, Spec, Verdict};

const MAX_HOPS: usize = 8;

/// The time the module checks of one blast-radius walk may take; past it every step stays.
const WALK_TIME_LIMIT: Duration = Duration::from_secs(3);

const FILE_EXISTS_SQL: &str = "SELECT 1 FROM files WHERE path = ?1";

const DEFINED_SQL: &str = "SELECT 1 FROM symbols
     WHERE name = ?1 AND path = ?2 AND parent_symbol_id IS NULL
       AND kind NOT IN ('import', 'export', 'namespace', 'module', 'method')";

const DEFINING_FILES_SQL: &str = "SELECT DISTINCT path FROM symbols
     WHERE name = ?1 AND language = 'rust' AND parent_symbol_id IS NULL
       AND kind NOT IN ('import', 'export', 'namespace', 'module', 'method')";

const INLINE_MODULES_SQL: &str = "SELECT name FROM symbols
     WHERE path = ?1 AND kind = 'namespace' AND start_line <= ?2 AND end_line > ?2
     ORDER BY start_line";

const FUNCTION_SPAN_SQL: &str = "SELECT start_line, end_line FROM symbols
     WHERE path = ?1 AND kind IN ('function', 'method', 'constructor')
       AND start_line <= ?2 AND end_line >= ?2
     ORDER BY start_line DESC LIMIT 1";

const USE_ROWS_SQL: &str = "SELECT s.name, COALESCE(s.signature, ''), s.start_line,
            p.target_terminal_name, COALESCE(p.target_namespace_json, '[]')
     FROM symbols s
     JOIN pending_relationships p ON p.from_symbol_id = s.symbol_id AND p.kind = 'imports'
     WHERE s.path = ?1 AND s.kind = 'import' AND s.language = 'rust'
     ORDER BY s.start_line, s.symbol_id";

const LIBRARY_ROOTS_SQL: &str = "SELECT path FROM files
     WHERE path = 'src/lib.rs' OR path LIKE '%/src/lib.rs' ORDER BY path";

const MOUNTS_SQL: &str = "SELECT s.path, s.name, a.raw_text, s.parent_symbol_id IS NULL
     FROM symbol_annotations a JOIN symbols s ON s.symbol_id = a.symbol_id
     WHERE a.annotation_key = 'path' AND s.language = 'rust' AND s.kind = 'namespace'
     ORDER BY s.path, s.start_line";

const DECLARES_MODULE_SQL: &str = "SELECT 1 FROM symbols
     WHERE name = ?1 AND path = ?2 AND language = 'rust' AND kind = 'namespace'";

const HOLDS_INLINE_MODULE_SQL: &str = "SELECT 1 FROM symbols
     WHERE name = ?1 AND path = ?2 AND language = 'rust' AND kind = 'namespace'
       AND parent_symbol_id IS NULL AND end_line > start_line";

const STEP_TARGET_SQL: &str = "SELECT path, name, kind FROM symbols
     WHERE symbol_id = ?1 AND language = 'rust' AND parent_symbol_id IS NULL
       AND kind != 'method'";

const STEP_CALLS_SQL: &str = "SELECT path, start_line, target_namespace_json
     FROM pending_relationships
     WHERE from_symbol_id = ?1 AND target_terminal_name = ?2 AND kind != 'imports'";

/// A module file, or the roots of a package that has both `lib.rs` and `main.rs`, and the folder
/// that holds the files of its child modules. An inline module (`mod support { mod mpsc; }`) has
/// that folder and no file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Module {
    files: Vec<String>,
    children: String,
}

/// Where a path is written: the line, and the inline modules around it.
#[derive(Debug, Clone)]
struct Place {
    line: usize,
    inline: Vec<String>,
}

/// A `use` row: the name it binds, the path it imports, its place, and the lines of the function
/// that holds it. Only code of that function sees a `use` inside it.
#[derive(Debug, Clone)]
struct UseRow {
    binds: String,
    source: Vec<String>,
    item: String,
    glob: bool,
    place: Place,
    function: Option<(usize, usize)>,
}

/// The modules that a `#[path = "…"]` attribute mounts on a file of another name or folder.
#[derive(Debug, Default)]
struct Mounts {
    /// The file of each module, by the file that declares it and its name. `None` when two
    /// attributes (`#[cfg(unix)]` and `#[cfg(windows)]`) give one module different files.
    files: HashMap<(String, String), Option<String>>,
    /// The files that mount each file. `None` for a mount inside an inline module.
    parents: HashMap<String, Vec<Option<String>>>,
}

/// What a module path followed by a name means.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Meaning {
    /// The name is in one of these files.
    In(Vec<String>),
    /// The index does not show the name, and this file has the only definition below the module.
    /// It supports a claim on that file and rules out no other.
    OnlyBelow(String),
    /// The module that the path names does not show the name.
    Hidden,
    /// The index does not show where the path leads, or it leads out of the project.
    Unknown,
}

/// How far a module path leads.
enum Walk {
    To(Module),
    /// The last module that the index shows, and the segments after it.
    Stuck(Module, Vec<String>),
    Nowhere,
}

/// What the module path of a site says about one definition.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PathCheck {
    NotAPath,
    /// The path ends in a type, and the definition is a free function.
    NamesMember,
    Reaches,
    /// The definition is the only one below a module that does not show the name.
    ReachesOnlyBelow,
    Misses(Vec<String>),
    Unknown,
}

#[derive(Default)]
pub(super) struct ModuleCaches {
    files: HashMap<String, bool>,
    uses: HashMap<String, Rc<Vec<UseRow>>>,
    meanings: HashMap<(String, usize, Vec<String>, String), Meaning>,
    libraries: Option<Rc<Vec<(String, Module)>>>,
    mounts: Option<Rc<Mounts>>,
}

fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// Whether Cargo builds the file as a crate of its own: `build.rs`, and a file directly in
/// `tests`, `benches`, `examples`, or `src/bin`.
fn is_own_crate(path: &str) -> bool {
    let dir = parent_dir(path);
    file_name(path) == "build.rs"
        || matches!(file_name(dir), "tests" | "benches" | "examples") && !in_source_folder(dir)
        || dir == "src/bin"
        || dir.ends_with("/src/bin")
}

/// The path in `#[path = "…"]`, read from the folder `dir` and without `.` and `..` parts.
fn mounted_file(dir: &str, attribute: &str) -> Option<String> {
    let (_, value) = attribute.split_once('"')?;
    let (written, _) = value.rsplit_once('"')?;
    let mut parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    for part in written.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

fn in_source_folder(dir: &str) -> bool {
    dir.split('/').any(|part| part == "src")
}

fn is_module_segment(segment: &str) -> bool {
    segment
        .strip_prefix("r#")
        .unwrap_or(segment)
        .chars()
        .next()
        .is_some_and(|first| first.is_lowercase() || first == '_')
}

/// The names before a used name when they can be modules: `None` for a bare name, and for a path
/// through a type (`Parser::new`), which names a member.
fn module_path(namespace: &[String]) -> Option<&[String]> {
    (!namespace.is_empty() && namespace.iter().all(|segment| is_module_segment(segment)))
        .then_some(namespace)
}

/// Whether the path ends in a type (`types::HtmlTypes::infer()`), so it names a member of that type
/// and never a free function.
fn ends_in_type(namespace: &[String]) -> bool {
    namespace
        .last()
        .is_some_and(|segment| !is_module_segment(segment))
}

impl Module {
    fn of_file(path: &str) -> Self {
        let dir = parent_dir(path);
        let stem = file_name(path).strip_suffix(".rs").unwrap_or(path);
        let children = if matches!(stem, "mod" | "lib" | "main") || is_own_crate(path) {
            dir.to_string()
        } else {
            join(dir, stem)
        };
        Module {
            files: vec![path.to_string()],
            children,
        }
    }
}

impl Accounting<'_> {
    /// The verdict on a Rust site whose module path tells which file it reaches.
    pub(super) fn rust_module_verdict(
        &mut self,
        row: &NameRow,
        spec: &Spec,
    ) -> Result<Option<Verdict>, QueryError> {
        let mut missed = None;
        for member in &spec.group {
            let path = member.path.replace('\\', "/");
            let top_level = member.parent_symbol_id.is_none();
            let (language, kind) = (&member.language, &member.kind);
            match self.check_module_path(row, language, kind, top_level, &path, &spec.name)? {
                PathCheck::Reaches | PathCheck::ReachesOnlyBelow => {
                    return Ok(Some(Verdict::new(
                        SiteLabel::Proven,
                        "qualified path",
                        false,
                    )));
                }
                PathCheck::Misses(files) => missed = files.into_iter().next(),
                PathCheck::NamesMember => {
                    let path = row.namespace.join("::");
                    let basis = format!("`{path}::{}` is a member of a type", spec.name);
                    return Ok(Some(Verdict::new(SiteLabel::Excluded, basis, false)));
                }
                PathCheck::NotAPath | PathCheck::Unknown => return Ok(None),
            }
        }
        Ok(missed.map(|file| {
            let path = row.namespace.join("::");
            let basis = format!("`{path}::{}` is in `{file}`", spec.name);
            Verdict::new(SiteLabel::Excluded, basis, false)
        }))
    }

    /// Takes back the claim on a site whose module path the index cannot follow, because the
    /// claim then rests on a file or folder that only shares the name of a module.
    pub(super) fn drop_unfounded_module_claims(
        &mut self,
        rows: &[NameRow],
        spec: &Spec,
        claims: &mut HashMap<String, Claim>,
    ) -> Result<(), QueryError> {
        for row in rows {
            if !claims.contains_key(&row.key) {
                continue;
            }
            for member in &spec.group {
                let path = member.path.replace('\\', "/");
                let top_level = member.parent_symbol_id.is_none();
                let (language, kind) = (&member.language, &member.kind);
                if self.check_module_path(row, language, kind, top_level, &path, &spec.name)?
                    == PathCheck::Unknown
                {
                    claims.remove(&row.key);
                    break;
                }
            }
        }
        Ok(())
    }

    /// Whether the module path of `row` leads elsewhere than to `other`.
    pub(super) fn module_path_excludes(
        &mut self,
        row: &NameRow,
        other: &Definition,
    ) -> Result<bool, QueryError> {
        let check = self.check_other(row, other)?;
        Ok(matches!(
            check,
            PathCheck::Misses(_) | PathCheck::NamesMember
        ))
    }

    /// Whether the module path of `row` proves nothing about `other`.
    pub(super) fn module_path_undecided(
        &mut self,
        row: &NameRow,
        other: &Definition,
    ) -> Result<bool, QueryError> {
        let check = self.check_other(row, other)?;
        Ok(matches!(
            check,
            PathCheck::Misses(_)
                | PathCheck::NamesMember
                | PathCheck::ReachesOnlyBelow
                | PathCheck::Unknown
        ))
    }

    fn check_other(&mut self, row: &NameRow, other: &Definition) -> Result<PathCheck, QueryError> {
        let path = other.path.replace('\\', "/");
        let (language, kind) = (&other.language, &other.kind);
        self.check_module_path(row, language, kind, other.top_level, &path, &other.name)
    }

    fn check_module_path(
        &mut self,
        row: &NameRow,
        language: &str,
        kind: &str,
        top_level: bool,
        path: &str,
        name: &str,
    ) -> Result<PathCheck, QueryError> {
        if row.language != "rust" || language != "rust" {
            return Ok(PathCheck::NotAPath);
        }
        if kind == "function" && ends_in_type(&row.namespace) {
            return Ok(PathCheck::NamesMember);
        }
        match module_path(&row.namespace) {
            Some(modules) if top_level && kind != "method" => {
                self.check_path(&row.path, row.site_line, modules, path, name)
            }
            _ => Ok(PathCheck::NotAPath),
        }
    }

    fn check_path(
        &mut self,
        site: &str,
        line: usize,
        modules: &[String],
        target_path: &str,
        name: &str,
    ) -> Result<PathCheck, QueryError> {
        Ok(match self.module_meaning(site, line, modules, name)? {
            Meaning::In(files) if files.iter().any(|file| file == target_path) => {
                PathCheck::Reaches
            }
            Meaning::In(files) => PathCheck::Misses(files),
            Meaning::OnlyBelow(file) if file == target_path => PathCheck::ReachesOnlyBelow,
            Meaning::OnlyBelow(_) | Meaning::Hidden | Meaning::Unknown => PathCheck::Unknown,
        })
    }

    fn module_meaning(
        &mut self,
        site: &str,
        line: usize,
        modules: &[String],
        name: &str,
    ) -> Result<Meaning, QueryError> {
        let key = (site.to_string(), line, modules.to_vec(), name.to_string());
        if let Some(known) = self.modules.meanings.get(&key) {
            return Ok(known.clone());
        }
        let place = Place {
            line,
            inline: self.inline_modules_at(site, line)?,
        };
        let meaning = match self.walk(site, &place, modules, MAX_HOPS)? {
            Walk::To(module) => self.item_of(&module, name, MAX_HOPS)?,
            Walk::Stuck(module, rest) => self.only_item_below(&module, &rest, name)?,
            Walk::Nowhere => Meaning::Unknown,
        };
        self.modules.meanings.insert(key, meaning.clone());
        Ok(meaning)
    }

    /// The one definition of `name` in the files below `module` whose path holds each segment of
    /// `rest`. A re-export or a `mod` inside a macro (`cfg_rt! { pub use pause::pause; }`) is not
    /// in the index, and a single definition is then the likely one.
    fn only_item_below(
        &self,
        module: &Module,
        rest: &[String],
        name: &str,
    ) -> Result<Meaning, QueryError> {
        if module.files.is_empty() || module.files.iter().any(|file| is_own_crate(file)) {
            return Ok(Meaning::Unknown);
        }
        let mut files = self.with_statement(DEFINING_FILES_SQL, |stmt| {
            stmt.query_map(params![name], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })?;
        if let Some(absent) = &self.absent
            && self.absent_is_in(&absent.path.replace('\\', "/"), name)
        {
            files.push(absent.path.replace('\\', "/"));
        }
        let below = join(&module.children, "");
        files.retain(|file| {
            file.strip_prefix(&below).is_some_and(|inner| {
                rest.iter().all(|segment| {
                    inner
                        .split('/')
                        .any(|part| part.strip_suffix(".rs").unwrap_or(part) == segment)
                })
            })
        });
        files.sort();
        files.dedup();
        Ok(match files.pop() {
            Some(only) if files.is_empty() => Meaning::OnlyBelow(only),
            _ => Meaning::Unknown,
        })
    }

    fn follow(
        &mut self,
        site: &str,
        place: &Place,
        path: &[String],
        hops: usize,
    ) -> Result<Option<Module>, QueryError> {
        Ok(match self.walk(site, place, path, hops)? {
            Walk::To(module) => Some(module),
            Walk::Stuck(..) | Walk::Nowhere => None,
        })
    }

    /// Follows `path`, written at `place` in the file `site`.
    fn walk(
        &mut self,
        site: &str,
        place: &Place,
        path: &[String],
        hops: usize,
    ) -> Result<Walk, QueryError> {
        let Some((head, mut rest)) = path.split_first() else {
            if !place.inline.is_empty() {
                return Ok(Walk::Nowhere);
            }
            return Ok(Walk::To(self.module_of(site)?));
        };
        let mut module = match head.as_str() {
            "std" | "core" | "alloc" => return Ok(Walk::Nowhere),
            "crate" => match self.crate_root(site, hops)? {
                Some(root) => root,
                None => return Ok(Walk::Nowhere),
            },
            "self" | "super" => {
                let mut depth = place.inline.len();
                let mut module = self.module_of(site)?;
                rest = if head == "self" { rest } else { path };
                while rest.first().is_some_and(|segment| segment == "super") {
                    rest = &rest[1..];
                    if depth > 0 {
                        depth -= 1;
                        continue;
                    }
                    match self.parent_module(&module)? {
                        Some(parent) => module = parent,
                        None => return Ok(Walk::Nowhere),
                    }
                }
                if depth > 0 {
                    return Ok(Walk::Nowhere);
                }
                module
            }
            name => match self.module_in_scope(site, place, name, hops)? {
                Some(module) => module,
                None => return Ok(Walk::Nowhere),
            },
        };
        for (index, segment) in rest.iter().enumerate() {
            module = match self.member_module(&module, segment, hops)? {
                Some(next) => next,
                None if self.imports_name(&module, segment)? => return Ok(Walk::Nowhere),
                None => return Ok(Walk::Stuck(module, rest[index..].to_vec())),
            };
        }
        Ok(Walk::To(module))
    }

    /// The module that a relative path starts at: a module that the file imports by that name,
    /// a child of the file, a module that a glob import of the file brings in, or a crate.
    fn module_in_scope(
        &mut self,
        site: &str,
        place: &Place,
        name: &str,
        hops: usize,
    ) -> Result<Option<Module>, QueryError> {
        if hops == 0 {
            return Ok(None);
        }
        let uses: Vec<UseRow> = self
            .use_rows(site)?
            .iter()
            .filter(|row| row.is_seen_from(place.line))
            .cloned()
            .collect();
        let binding: Vec<&UseRow> = uses
            .iter()
            .filter(|row| row.imports(name) && !row.starts_at(name))
            .collect();
        let innermost = binding
            .iter()
            .filter_map(|row| row.function)
            .max_by_key(|(start, _)| *start);
        if innermost.is_some() {
            let local: Vec<&UseRow> = binding
                .iter()
                .copied()
                .filter(|row| row.function == innermost)
                .collect();
            return self.agreed_module(site, &local, hops);
        }
        let here: Vec<&UseRow> = binding
            .iter()
            .copied()
            .filter(|row| row.place.inline == place.inline)
            .collect();
        let own = self.module_of(site)?;
        let mut child = self.child_module(&own, name)?;
        if !here.is_empty() {
            if !self.declares_module(site, name)? {
                child = None;
            }
            return Ok(match (self.agreed_module(site, &here, hops)?, child) {
                (Some(imported), Some(own)) => (imported == own).then_some(own),
                (imported, own) => imported.or(own),
            });
        }
        if child.is_some() {
            return Ok(child);
        }
        if !binding.is_empty() {
            return self.agreed_module(site, &binding, hops);
        }
        if let Some(module) = self.starred_module(site, &uses, name, hops)? {
            return Ok(Some(module));
        }
        self.library_named(name)
    }

    /// The module that every row of `rows` names; `None` when they differ or one leads nowhere.
    fn agreed_module(
        &mut self,
        site: &str,
        rows: &[&UseRow],
        hops: usize,
    ) -> Result<Option<Module>, QueryError> {
        let mut agreed: Option<Module> = None;
        for row in rows {
            let Some(module) = self.follow(site, &row.place, &row.full_path(), hops - 1)? else {
                return Ok(None);
            };
            if agreed.as_ref().is_some_and(|known| *known != module) {
                return Ok(None);
            }
            agreed = Some(module);
        }
        Ok(agreed)
    }

    fn starred_module(
        &mut self,
        site: &str,
        uses: &[UseRow],
        name: &str,
        hops: usize,
    ) -> Result<Option<Module>, QueryError> {
        let mut found: Option<Module> = None;
        for row in uses.iter().filter(|row| row.glob) {
            let Some(source) = self.follow(site, &row.place, &row.full_path(), hops - 1)? else {
                continue;
            };
            if source.files.iter().any(|file| file == site) {
                continue;
            }
            let Some(module) = self.member_module(&source, name, hops - 1)? else {
                continue;
            };
            if found.as_ref().is_some_and(|known| *known != module) {
                return Ok(None);
            }
            found = Some(module);
        }
        Ok(found)
    }

    /// The module called `name` in `module`: a child file, or a module it imports.
    fn member_module(
        &mut self,
        module: &Module,
        name: &str,
        hops: usize,
    ) -> Result<Option<Module>, QueryError> {
        if let Some(child) = self.child_module(module, name)? {
            return Ok(Some(child));
        }
        if hops == 0 {
            return Ok(None);
        }
        for file in &module.files {
            let uses = self.use_rows(file)?;
            let binding: Vec<&UseRow> = uses
                .iter()
                .filter(|row| row.is_module_item() && row.imports(name) && !row.starts_at(name))
                .collect();
            if !binding.is_empty() {
                return self.agreed_module(file, &binding, hops);
            }
            let outer: Vec<UseRow> = uses
                .iter()
                .filter(|row| row.is_module_item())
                .cloned()
                .collect();
            if let Some(found) = self.starred_module(file, &outer, name, hops)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    fn imports_name(&mut self, module: &Module, name: &str) -> Result<bool, QueryError> {
        for file in &module.files {
            if self
                .use_rows(file)?
                .iter()
                .any(|row| row.is_module_item() && row.imports(name))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `item_in`, or the only definition below the module when the module does not show the name.
    fn item_of(&mut self, module: &Module, name: &str, hops: usize) -> Result<Meaning, QueryError> {
        match self.item_in(module, name, hops)? {
            Meaning::Hidden => self.only_item_below(module, &[], name),
            known => Ok(known),
        }
    }

    /// Where `name` is when code names it in `module`: the files of the module that define it, or
    /// the files that their `use` rows and glob imports lead to.
    fn item_in(&mut self, module: &Module, name: &str, hops: usize) -> Result<Meaning, QueryError> {
        let mut found: Vec<String> = Vec::new();
        let mut only_below = None;
        for file in &module.files {
            if self.defines(file, name)? {
                found.push(file.clone());
            }
            let uses = self.use_rows(file)?;
            for row in uses
                .iter()
                .filter(|row| row.is_module_item() && row.imports(name))
            {
                if hops == 0 {
                    return Ok(Meaning::Unknown);
                }
                let Some(source) = self.follow(file, &row.place, &row.source, hops - 1)? else {
                    return Ok(Meaning::Unknown);
                };
                match self.item_of(&source, &row.item, hops - 1)? {
                    Meaning::In(files) => found.extend(files),
                    Meaning::OnlyBelow(file) => only_below = Some(file),
                    Meaning::Hidden | Meaning::Unknown => return Ok(Meaning::Unknown),
                }
            }
        }
        if let Some(file) = only_below {
            return Ok(if found.iter().all(|known| *known == file) {
                Meaning::OnlyBelow(file)
            } else {
                Meaning::Unknown
            });
        }
        if !found.is_empty() {
            return Ok(Meaning::In(found));
        }
        if hops == 0 {
            return Ok(Meaning::Hidden);
        }
        for file in &module.files {
            if self.absent_is_in(file, name) {
                found.push(file.clone());
            }
            let uses = self.use_rows(file)?;
            for row in uses.iter().filter(|row| row.is_module_item() && row.glob) {
                let Some(source) = self.follow(file, &row.place, &row.full_path(), hops - 1)?
                else {
                    continue;
                };
                if source != *module
                    && let Meaning::In(files) = self.item_in(&source, name, hops - 1)?
                {
                    found.extend(files);
                }
            }
        }
        Ok(if found.is_empty() {
            Meaning::Hidden
        } else {
            Meaning::In(found)
        })
    }

    /// The module that the file holds. Rust reads the children of a mounted file beside it.
    fn module_of(&mut self, path: &str) -> Result<Module, QueryError> {
        let mut module = Module::of_file(path);
        if self.mounts()?.parents.contains_key(path) {
            module.children = parent_dir(path).to_string();
        }
        Ok(module)
    }

    fn mounts(&mut self) -> Result<Rc<Mounts>, QueryError> {
        if let Some(known) = &self.modules.mounts {
            return Ok(Rc::clone(known));
        }
        let mut mounts = Mounts::default();
        if crate::queries::has_table(self.conn, "symbol_annotations") {
            let rows = self.with_statement(MOUNTS_SQL, |stmt| {
                stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        row.get::<_, bool>(3)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
            })?;
            for (declaring, name, attribute, top_level) in rows {
                let file = mounted_file(parent_dir(&declaring), &attribute);
                if let Some(file) = &file {
                    mounts
                        .parents
                        .entry(file.clone())
                        .or_default()
                        .push(top_level.then(|| declaring.clone()));
                }
                if top_level {
                    mounts
                        .files
                        .entry((declaring, name))
                        .and_modify(|known| {
                            if *known != file {
                                *known = None;
                            }
                        })
                        .or_insert(file);
                }
            }
        }
        let mounts = Rc::new(mounts);
        self.modules.mounts = Some(Rc::clone(&mounts));
        Ok(mounts)
    }

    /// The files that mount `file` with a `#[path]` attribute, with the file that declares it the
    /// usual way when there is one. `None` when nothing mounts it, or when a mount is inside an
    /// inline module.
    fn mounting_files(&mut self, file: &str) -> Result<Option<Vec<String>>, QueryError> {
        let mounts = self.mounts()?;
        let Some(mounted_by) = mounts.parents.get(file) else {
            return Ok(None);
        };
        let Some(mut parents) = mounted_by.iter().cloned().collect::<Option<Vec<_>>>() else {
            return Ok(Some(Vec::new()));
        };
        let usual = Module::of_file(file);
        if let Some(parent) = self.usual_parent(&usual)? {
            let name = file_name(&usual.children).to_string();
            for declaring in parent.files {
                if !mounts
                    .files
                    .contains_key(&(declaring.clone(), name.clone()))
                    && self.declares_module(&declaring, &name)?
                {
                    parents.push(declaring);
                }
            }
        }
        parents.sort();
        parents.dedup();
        Ok(Some(parents))
    }

    fn child_module(&mut self, module: &Module, name: &str) -> Result<Option<Module>, QueryError> {
        let mounts = self.mounts()?;
        for file in &module.files {
            if let Some(mounted) = mounts.files.get(&(file.clone(), name.to_string())) {
                return match mounted {
                    Some(file) if self.has_file(file)? => Ok(Some(self.module_of(file)?)),
                    _ => Ok(None),
                };
            }
        }
        let children = join(&module.children, name.strip_prefix("r#").unwrap_or(name));
        for file in [format!("{children}.rs"), format!("{children}/mod.rs")] {
            if self.has_file(&file)?
                && (!is_own_crate(&file) || self.any_declares_module(&module.files, name)?)
            {
                return Ok(Some(Module {
                    files: vec![file],
                    children,
                }));
            }
        }
        for file in &module.files {
            if self.with_statement(HOLDS_INLINE_MODULE_SQL, |stmt| {
                stmt.exists(params![name, file])
            })? {
                return Ok(Some(Module {
                    files: Vec::new(),
                    children,
                }));
            }
        }
        Ok(None)
    }

    fn declares_module(&self, file: &str, name: &str) -> Result<bool, QueryError> {
        self.with_statement(DECLARES_MODULE_SQL, |stmt| stmt.exists(params![name, file]))
    }

    fn any_declares_module(&self, files: &[String], name: &str) -> Result<bool, QueryError> {
        for file in files {
            if self.declares_module(file, name)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn parent_module(&mut self, module: &Module) -> Result<Option<Module>, QueryError> {
        let mounted_by = match module.files.first() {
            Some(file) => self.mounting_files(file)?,
            None => None,
        };
        match mounted_by.as_deref() {
            None => self.usual_parent(module),
            Some([parent]) => Ok(Some(self.module_of(parent)?)),
            Some(_) => Ok(None),
        }
    }

    fn usual_parent(&mut self, module: &Module) -> Result<Option<Module>, QueryError> {
        let Some(file) = module.files.first() else {
            return Ok(None);
        };
        if matches!(file_name(file), "lib.rs" | "main.rs") || is_own_crate(file) {
            return Ok(None);
        }
        let dir = parent_dir(&module.children).to_string();
        let roots = self.root_files(&dir)?;
        if !roots.is_empty() {
            return Ok(Some(Module {
                files: roots,
                children: dir,
            }));
        }
        for file in [format!("{dir}.rs"), join(&dir, "mod.rs")] {
            if self.has_file(&file)? {
                return Ok(Some(Module {
                    files: vec![file],
                    children: dir,
                }));
            }
        }
        Ok(None)
    }

    fn crate_root(&mut self, site: &str, hops: usize) -> Result<Option<Module>, QueryError> {
        let Some(parents) = self.mounting_files(site)? else {
            return self.usual_crate_root(site);
        };
        if hops == 0 {
            return Ok(None);
        }
        let mut agreed: Option<Module> = None;
        for parent in &parents {
            let Some(root) = self.crate_root(parent, hops - 1)? else {
                return Ok(None);
            };
            if agreed.as_ref().is_some_and(|known| *known != root) {
                return Ok(None);
            }
            agreed = Some(root);
        }
        Ok(agreed)
    }

    fn usual_crate_root(&mut self, site: &str) -> Result<Option<Module>, QueryError> {
        if is_own_crate(site) {
            return Ok(Some(self.module_of(site)?));
        }
        let mut dir = parent_dir(site);
        loop {
            let files = self.root_files(dir)?;
            if !files.is_empty() {
                return Ok(Some(Module {
                    files,
                    children: dir.to_string(),
                }));
            }
            let outside_any_library = dir == "src/bin"
                || dir.ends_with("/src/bin")
                || matches!(file_name(dir), "src" | "tests" | "benches" | "examples")
                    && !in_source_folder(parent_dir(dir));
            if dir.is_empty() || outside_any_library {
                return Ok(None);
            }
            dir = parent_dir(dir);
        }
    }

    fn root_files(&mut self, dir: &str) -> Result<Vec<String>, QueryError> {
        let mut files = Vec::new();
        for root in ["lib.rs", "main.rs"] {
            let file = join(dir, root);
            if self.has_file(&file)? {
                files.push(file);
            }
        }
        Ok(files)
    }

    /// The library crate of the project that code calls `name`; `None` when two have the name.
    fn library_named(&mut self, name: &str) -> Result<Option<Module>, QueryError> {
        let libraries = match &self.modules.libraries {
            Some(libraries) => Rc::clone(libraries),
            None => {
                let loaded = Rc::new(self.load_libraries()?);
                self.modules.libraries = Some(Rc::clone(&loaded));
                loaded
            }
        };
        let mut named = libraries.iter().filter(|(library, _)| library == name);
        let first = named.next();
        Ok(first
            .filter(|_| named.next().is_none())
            .map(|(_, module)| module.clone()))
    }

    fn load_libraries(&self) -> Result<Vec<(String, Module)>, QueryError> {
        let roots = self.with_statement(LIBRARY_ROOTS_SQL, |stmt| {
            stmt.query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })?;
        Ok(roots
            .into_iter()
            .map(|root| {
                let package = parent_dir(parent_dir(&root));
                let name = cargo_package_name(self.root, package)
                    .unwrap_or_else(|| file_name(package).to_string());
                (name.replace('-', "_"), Module::of_file(&root))
            })
            .collect())
    }

    fn has_file(&mut self, path: &str) -> Result<bool, QueryError> {
        if let Some(known) = self.modules.files.get(path) {
            return Ok(*known);
        }
        let indexed = self.with_statement(FILE_EXISTS_SQL, |stmt| stmt.exists(params![path]))?;
        let has = indexed
            || self
                .absent
                .as_ref()
                .is_some_and(|absent| absent.path.replace('\\', "/") == path);
        self.modules.files.insert(path.to_string(), has);
        Ok(has)
    }

    fn defines(&self, file: &str, name: &str) -> Result<bool, QueryError> {
        self.with_statement(DEFINED_SQL, |stmt| stmt.exists(params![name, file]))
    }

    /// Whether the removed target of an edit check was called `name` in `file`.
    fn absent_is_in(&self, file: &str, name: &str) -> bool {
        self.absent.as_ref().is_some_and(|absent| {
            absent.name == name
                && absent.parent_symbol_id.is_none()
                && absent.path.replace('\\', "/") == file
        })
    }

    fn inline_modules_at(&self, path: &str, line: usize) -> Result<Vec<String>, QueryError> {
        self.with_statement(INLINE_MODULES_SQL, |stmt| {
            stmt.query_map(params![path, line as i64], |row| row.get(0))?
                .collect()
        })
    }

    fn function_span(&self, path: &str, line: usize) -> Result<Option<(usize, usize)>, QueryError> {
        self.with_statement(FUNCTION_SPAN_SQL, |stmt| {
            stmt.query_row(params![path, line as i64], |row| {
                Ok((
                    row.get::<_, i64>(0)? as usize,
                    row.get::<_, i64>(1)? as usize,
                ))
            })
            .optional()
        })
    }

    fn use_rows(&mut self, path: &str) -> Result<Rc<Vec<UseRow>>, QueryError> {
        if let Some(known) = self.modules.uses.get(path) {
            return Ok(Rc::clone(known));
        }
        let loaded = self.with_statement(USE_ROWS_SQL, |stmt| {
            stmt.query_map(params![path], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)? as usize,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
        })?;
        let mut rows = Vec::with_capacity(loaded.len());
        for (binds, signature, line, item, namespace) in loaded {
            let source: Vec<String> = serde_json::from_str(&namespace).unwrap_or_default();
            rows.push(UseRow {
                glob: is_glob(&binds, &item, &source, &signature),
                place: Place {
                    line,
                    inline: self.inline_modules_at(path, line)?,
                },
                function: self.function_span(path, line)?,
                binds,
                source,
                item,
            });
        }
        let rows = Rc::new(rows);
        self.modules.uses.insert(path.to_string(), Rc::clone(&rows));
        Ok(rows)
    }
}

impl UseRow {
    fn imports(&self, name: &str) -> bool {
        !self.glob && self.binds == name
    }

    fn is_module_item(&self) -> bool {
        self.function.is_none() && self.place.inline.is_empty()
    }

    fn is_seen_from(&self, line: usize) -> bool {
        self.function
            .is_none_or(|(start, end)| (start..=end).contains(&line))
    }

    /// Whether the path starts at a module of that name (`use sleep::sleep;`), so the row itself
    /// never binds that module.
    fn starts_at(&self, name: &str) -> bool {
        self.source.first().is_some_and(|head| head == name)
    }

    fn full_path(&self) -> Vec<String> {
        let mut path = self.source.clone();
        path.push(self.item.clone());
        path
    }
}

#[derive(Debug, Clone)]
struct StepTarget {
    path: String,
    name: String,
    is_function: bool,
}

/// The Rust steps of a blast-radius walk: a step from a caller to a top-level definition stays
/// out when every call of the name that the caller makes has a module path to another file or a
/// path that ends in a type.
pub(crate) struct ModuleSteps<'a> {
    accounting: Accounting<'a>,
    targets: HashMap<String, Option<StepTarget>>,
    started: Instant,
}

impl<'a> ModuleSteps<'a> {
    pub(crate) fn new(conn: &'a Connection, root: &'a Path) -> Self {
        Self {
            accounting: Accounting::new(conn, root, WALK_TIME_LIMIT),
            targets: HashMap::new(),
            started: Instant::now(),
        }
    }

    pub(crate) fn keeps(&mut self, caller: &str, origin: &str) -> bool {
        caller == origin
            || self.started.elapsed() > WALK_TIME_LIMIT
            || !self.calls_only_elsewhere(caller, origin).unwrap_or(false)
    }

    fn calls_only_elsewhere(&mut self, caller: &str, origin: &str) -> Result<bool, QueryError> {
        let Some(target) = self.target(origin)? else {
            return Ok(false);
        };
        let calls = self.accounting.with_statement(STEP_CALLS_SQL, |stmt| {
            stmt.query_map(params![caller, target.name], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)? as usize,
                    row.get::<_, Option<String>>(2)?,
                ))
            })?
            .collect::<Result<HashSet<_>, _>>()
        })?;
        for (path, line, namespace) in &calls {
            let namespace: Vec<String> = namespace
                .as_deref()
                .and_then(|json| serde_json::from_str(json).ok())
                .unwrap_or_default();
            if target.is_function && ends_in_type(&namespace) {
                continue;
            }
            let Some(modules) = module_path(&namespace) else {
                return Ok(false);
            };
            let check = self.accounting.check_path(
                &path.replace('\\', "/"),
                *line,
                modules,
                &target.path,
                &target.name,
            )?;
            if !matches!(check, PathCheck::Misses(_)) {
                return Ok(false);
            }
        }
        Ok(!calls.is_empty())
    }

    fn target(&mut self, id: &str) -> Result<Option<StepTarget>, QueryError> {
        if let Some(known) = self.targets.get(id) {
            return Ok(known.clone());
        }
        let target = self.accounting.with_statement(STEP_TARGET_SQL, |stmt| {
            stmt.query_row(params![id], |row| {
                Ok(StepTarget {
                    path: row.get::<_, String>(0)?.replace('\\', "/"),
                    name: row.get(1)?,
                    is_function: row.get::<_, String>(2)? == "function",
                })
            })
            .optional()
        })?;
        self.targets.insert(id.to_string(), target.clone());
        Ok(target)
    }
}
