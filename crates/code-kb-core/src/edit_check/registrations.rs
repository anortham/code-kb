//! Compare scoped server registrations using the changed files on both sides.
use super::findings::{Finding, FindingDisposition, FindingEvidence, FindingKind, RevisionSide};
use super::git::ChangedFile;
use super::{Budget, Detector};
use crate::queries::{QueryError, ROUTE_FAMILIES, family_clause, has_table};
use rusqlite::{Connection, params};
use serde_json::Value;
use std::collections::{BTreeSet, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const EXTRA_ROUTE_FAMILIES: [&str; 5] = [
    ".functional_route.",
    ".request_mapping.",
    ".url_pattern.",
    ".conventional_route.",
    ".servlet_route.",
];
const MAX_REGISTRATIONS: usize = 4096;
const MAX_SOURCE_SPAN_BYTES: usize = 4096;
const MAX_METADATA_BYTES: usize = 16 * 1024;
const TYPE_KINDS: [&str; 8] = [
    "class",
    "struct",
    "record",
    "interface",
    "trait",
    "protocol",
    "enum",
    "union",
];
const CALLABLE_KINDS: [&str; 3] = ["function", "method", "constructor"];
const HANDLER_KEYS: [&str; 8] = [
    "handler",
    "handler_name",
    "handler_names",
    "view_target",
    "view_name",
    "function_name",
    "controller_action",
    "route_function",
];
const PREFIX_KEYS: [&str; 8] = [
    "controller_route_template",
    "route_group_prefix",
    "router_prefix",
    "url_prefix",
    "class_route_template",
    "scope_path",
    "nest_route_template",
    "mount_path",
];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RegistrationKey {
    scope: String,
    verb: Option<String>,
    route: String,
}

#[derive(Clone)]
struct Registration {
    key: RegistrationKey,
    source_path: String,
    line: usize,
    subject: String,
    target_key: Option<String>,
    target_name: Option<String>,
    target_kind: Option<String>,
    containing_symbol_id: Option<String>,
    route_marker: Option<String>,
    scope_display: String,
}

struct UncertainRegistration {
    source_path: String,
    line: usize,
    scope: String,
    target_key: Option<String>,
}

struct RegistrationSide {
    entries: Vec<Registration>,
    uncertain: Vec<UncertainRegistration>,
    complete: bool,
}

struct RawRegistration {
    index_path: String,
    source_path: String,
    language: String,
    pattern_id: String,
    line: usize,
    start_byte: usize,
    end_byte: usize,
    target_name: Option<String>,
    target_kind: Option<String>,
    target_parent: Option<String>,
    target_parent_kind: Option<String>,
    target_grandparent: Option<String>,
    containing_symbol_id: Option<String>,
    metadata: Option<String>,
}

pub(super) struct RemovedRegistration {
    pub(super) finding: Finding,
    pub(super) base_symbol_id: Option<String>,
}

struct Scope {
    key: String,
    display: String,
    proven: bool,
}

pub(super) fn removed(
    detector: &Detector<'_>,
    files: &[&ChangedFile],
    budget: &Budget,
    cuts: &mut Vec<String>,
    slots: usize,
) -> Result<Vec<RemovedRegistration>, QueryError> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    if !has_table(&detector.base.conn, "structural_facts")
        || !has_table(detector.conn, "structural_facts")
    {
        push_cut(
            cuts,
            "Structural facts are unavailable on one revision; HTTP registrations could not be compared.".into(),
        );
        return Ok(Vec::new());
    }
    let mut before = RegistrationSide {
        entries: Vec::new(),
        uncertain: Vec::new(),
        complete: true,
    };
    let mut after = RegistrationSide {
        entries: Vec::new(),
        uncertain: Vec::new(),
        complete: true,
    };
    let mut before_total = 0;
    let mut after_total = 0;
    for file in files {
        if budget.spent() {
            push_cut(cuts, budget.cut("registrations were read"));
            return Ok(Vec::new());
        }
        if let Some(base_path) = file.base_path.as_deref() {
            let loaded = load_side(
                &detector.base.conn,
                &detector.base.tree,
                &file.path,
                base_path,
                &mut before_total,
                budget,
                cuts,
            )?;
            append_side(&mut before, loaded);
        }
        let loaded = load_side(
            detector.conn,
            detector.root,
            &file.path,
            &file.path,
            &mut after_total,
            budget,
            cuts,
        )?;
        append_side(&mut after, loaded);
    }
    if budget.spent() {
        push_cut(cuts, budget.cut("registrations were compared"));
        return Ok(Vec::new());
    }
    if !before.complete || !after.complete {
        return Ok(Vec::new());
    }

    let base_keys: HashSet<_> = before.entries.iter().map(|row| &row.key).collect();
    let current_keys: HashSet<&RegistrationKey> =
        after.entries.iter().map(|row| &row.key).collect();
    let mut findings = Vec::new();
    let mut checked_keys = HashSet::new();
    for old in &before.entries {
        if !checked_keys.insert(&old.key) || current_keys.contains(&old.key) {
            continue;
        }
        if budget.spent() {
            push_cut(cuts, budget.cut("all removed registrations were compared"));
            return Ok(Vec::new());
        }
        if let Some(current) = after.uncertain.iter().find(|current| {
            current.scope == old.key.scope
                && (current.target_key.is_none() || current.target_key == old.target_key)
        }) {
            push_cut(
                cuts,
                format!(
                    "The route path for {} in {} is computed or otherwise not statically indexed; registration removal is unknown (current declaration at {}:{}).",
                    old.subject, old.source_path, current.source_path, current.line
                ),
            );
            continue;
        }
        let known_static = after.entries.iter().any(|current| {
            current.key.scope == old.key.scope
                && (current.key.route == old.key.route
                    || (current.target_key.is_some()
                        && current.target_key == old.target_key
                        && current.route_marker == old.route_marker))
        });
        if !known_static && dynamic_registration_remains(detector, old, files)? {
            push_cut(
                cuts,
                format!(
                    "A computed path or missing static route fact for {} in {} prevents checking registration removal.",
                    old.subject, old.source_path
                ),
            );
            continue;
        }
        let mut replacements = after.entries.iter().filter(|current| {
            current.key.scope == old.key.scope
                && current.key.verb == old.key.verb
                && current.target_key.is_some()
                && current.target_key == old.target_key
                && current.key.route != old.key.route
                && !base_keys.contains(&current.key)
        });
        let replacement = replacements
            .next()
            .filter(|_| replacements.next().is_none());
        let mut evidence = vec![FindingEvidence {
            path: old.source_path.clone(),
            line: old.line,
            side: RevisionSide::Base,
            reason: format!(
                "{} registered {} in scope {}.",
                old.subject,
                registration_text(&old.key),
                old.scope_display
            ),
        }];
        let after_text = replacement.map(|replacement| {
            evidence.push(FindingEvidence {
                path: replacement.source_path.clone(),
                line: replacement.line,
                side: RevisionSide::Current,
                reason: format!(
                    "The same handler now registers {} in scope {}.",
                    registration_text(&replacement.key),
                    replacement.scope_display
                ),
            });
            registration_text(&replacement.key)
        });
        let mut coverage = vec![
            "Only changed-file registration facts are compared. Unchanged files may register the same endpoint, and HTTP client/test reachability is not established.".into(),
        ];
        if let Some(other) = after.entries.iter().find(|current| {
            current.key.verb == old.key.verb
                && current.key.route == old.key.route
                && current.key.scope != old.key.scope
        }) {
            coverage.push(format!(
                "A matching {} registration remains in another scope at {}:{}.",
                registration_text(&other.key),
                other.source_path,
                other.line
            ));
        }
        findings.push(RemovedRegistration {
            finding: Finding {
                kind: FindingKind::RegistrationRemoved,
                disposition: FindingDisposition::Observed,
                subject: old.subject.clone(),
                before: Some(registration_text(&old.key)),
                after: after_text,
                path: old.source_path.clone(),
                line: old.line,
                side: RevisionSide::Base,
                evidence,
                tests: Vec::new(),
                coverage,
            },
            base_symbol_id: old.containing_symbol_id.clone(),
        });
        if findings.len() > slots {
            break;
        }
    }
    findings.sort_by(|a, b| {
        a.finding
            .path
            .cmp(&b.finding.path)
            .then_with(|| a.finding.line.cmp(&b.finding.line))
            .then_with(|| a.finding.subject.cmp(&b.finding.subject))
            .then_with(|| a.finding.before.cmp(&b.finding.before))
    });
    Ok(findings)
}

fn append_side(target: &mut RegistrationSide, source: RegistrationSide) {
    target.entries.extend(source.entries);
    target.uncertain.extend(source.uncertain);
    target.complete &= source.complete;
}

fn load_side(
    conn: &Connection,
    source_root: &Path,
    index_path: &str,
    reported_path: &str,
    total: &mut usize,
    budget: &Budget,
    cuts: &mut Vec<String>,
) -> Result<RegistrationSide, QueryError> {
    let mut side = RegistrationSide {
        entries: Vec::new(),
        uncertain: Vec::new(),
        complete: true,
    };
    if budget.spent() {
        side.complete = false;
        return Ok(side);
    }
    let remaining = MAX_REGISTRATIONS.saturating_sub(*total);
    let rows = raw_registrations(conn, index_path, reported_path, remaining + 1)?;
    *total += rows.len().min(remaining);
    if rows.len() > remaining {
        side.complete = false;
        push_cut(
            cuts,
            format!(
                "Registration facts in {reported_path} exceed the {MAX_REGISTRATIONS} fact limit; HTTP registrations were not compared."
            ),
        );
        return Ok(side);
    }
    let mut path_cuts = HashSet::new();
    for row in rows {
        if budget.spent() {
            side.complete = false;
            push_cut(cuts, budget.cut("registration facts were read"));
            break;
        }
        let Some(metadata) = row.metadata.as_deref().and_then(parse_value) else {
            side.complete = false;
            if path_cuts.insert(row.source_path.clone()) {
                push_cut(
                    cuts,
                    format!(
                        "Route metadata in {} could not be read; HTTP registrations were not compared.",
                        row.source_path
                    ),
                );
            }
            continue;
        };
        if !is_runtime_pattern(&row.pattern_id, &metadata) {
            continue;
        }
        let verb = metadata_string(&metadata, "verb").map(|value| value.to_ascii_uppercase());
        let (handlers, subject, target_key) = registration_target(&row, &metadata);
        let route_callable = row
            .target_kind
            .as_deref()
            .is_some_and(|kind| CALLABLE_KINDS.contains(&kind));
        if verb.is_none() && !route_callable && handlers.is_empty() {
            continue;
        }
        let snippet = source_snippet(source_root, &row.index_path, row.start_byte, row.end_byte);
        let (receiver, marker) = route_source_parts(snippet.as_deref());
        let framework = metadata_string(&metadata, "framework").unwrap_or_else(|| {
            row.pattern_id
                .split('.')
                .next()
                .unwrap_or("unknown")
                .to_string()
        });
        let owner = owner_name(&row);
        let scope = registration_scope(
            conn,
            &row.index_path,
            &row.language,
            &framework,
            receiver.as_deref(),
            owner.as_deref(),
            &metadata,
        )?;
        if !scope.proven {
            side.complete = false;
            if path_cuts.insert(row.source_path.clone()) {
                push_cut(
                    cuts,
                    format!(
                        "The application scope for route registrations in {} is unresolved; HTTP registrations were not compared.",
                        row.source_path
                    ),
                );
            }
            continue;
        }
        let route = route_path(&row.pattern_id, &metadata);
        let unknown_prefix = metadata_has_unknown_prefix(&metadata);
        if route.is_none() || unknown_prefix {
            if path_cuts.insert(row.source_path.clone()) {
                push_cut(
                    cuts,
                    format!(
                        "A route in {} has a computed path or unresolved prefix; affected HTTP registrations remain unknown.",
                        row.source_path
                    ),
                );
            }
            side.uncertain.push(UncertainRegistration {
                source_path: row.source_path,
                line: row.line,
                scope: scope.key,
                target_key,
            });
            continue;
        }
        let route = route.unwrap_or_default();
        let display_subject = subject.unwrap_or_else(|| {
            verb.as_deref()
                .map(|verb| format!("{verb} {route}"))
                .unwrap_or_else(|| route.clone())
        });
        let containing_symbol_id = route_callable.then_some(row.containing_symbol_id).flatten();
        side.entries.push(Registration {
            key: RegistrationKey {
                scope: scope.key,
                verb,
                route,
            },
            source_path: row.source_path,
            line: row.line,
            subject: display_subject,
            target_key,
            target_name: row.target_name,
            target_kind: row.target_kind,
            containing_symbol_id,
            route_marker: marker,
            scope_display: scope.display,
        });
    }
    Ok(side)
}

fn raw_registrations(
    conn: &Connection,
    index_path: &str,
    reported_path: &str,
    limit: usize,
) -> Result<Vec<RawRegistration>, QueryError> {
    let fragments = family_clause(
        "sf.pattern_id",
        &[ROUTE_FAMILIES, &EXTRA_ROUTE_FAMILIES].concat(),
    );
    let sql = format!(
        "SELECT sf.path, sf.language, sf.pattern_id, sf.start_line,
                sf.start_byte, sf.end_byte, sf.metadata_json,
                target.name, target.kind, parent.name, parent.kind, grandparent.name,
                sf.containing_symbol_id
         FROM structural_facts sf
         LEFT JOIN symbols target ON target.symbol_id = sf.containing_symbol_id
         LEFT JOIN symbols parent ON parent.symbol_id = target.parent_symbol_id
         LEFT JOIN symbols grandparent ON grandparent.symbol_id = parent.parent_symbol_id
         WHERE sf.file_id = (
             SELECT f.file_id FROM files f
             WHERE f.path IN (?1, ?2)
             ORDER BY (f.path = ?1) DESC
             LIMIT 1
         )
           AND ({fragments})
         ORDER BY sf.start_line, sf.pattern_id
         LIMIT ?3"
    );
    let rows = conn
        .prepare(&sql)?
        .query_map(
            params![index_path, index_path.replace('/', "\\"), limit as i64],
            |row| {
                Ok(RawRegistration {
                    index_path: row.get::<_, String>(0)?.replace('\\', "/"),
                    source_path: reported_path.to_string(),
                    language: row.get(1)?,
                    pattern_id: row.get(2)?,
                    line: row.get::<_, i64>(3)?.max(0) as usize,
                    start_byte: row.get::<_, i64>(4)?.max(0) as usize,
                    end_byte: row.get::<_, i64>(5)?.max(0) as usize,
                    metadata: row.get(6)?,
                    target_name: row.get(7)?,
                    target_kind: row.get(8)?,
                    target_parent: row.get(9)?,
                    target_parent_kind: row.get(10)?,
                    target_grandparent: row.get(11)?,
                    containing_symbol_id: row.get(12)?,
                })
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn registration_scope(
    conn: &Connection,
    path: &str,
    language: &str,
    framework: &str,
    receiver: Option<&str>,
    owner: Option<&str>,
    metadata: &Value,
) -> Result<Scope, QueryError> {
    let mut scope = if let Some(receiver) = receiver {
        binding_scope(conn, path, receiver, owner)?
    } else if let Some(owner) = owner {
        Scope {
            key: format!("owner:{language}:{owner}"),
            display: format!("{language}:{owner}"),
            proven: true,
        }
    } else if let Some(router) = metadata_string(metadata, "router") {
        Scope {
            key: format!("router:{framework}:{router}"),
            display: format!("router:{router}"),
            proven: true,
        }
    } else if let Some(blueprint) = metadata_string(metadata, "blueprint") {
        Scope {
            key: format!("blueprint:{framework}:{blueprint}"),
            display: format!("blueprint:{blueprint}"),
            proven: true,
        }
    } else {
        Scope {
            key: format!("file:{path}"),
            display: format!("file:{path}"),
            proven: false,
        }
    };
    for key in ["host", "blueprint"] {
        if let Some(value) = metadata_string(metadata, key) {
            scope.key.push_str(&format!("|{key}:{value}"));
            scope.display.push_str(&format!("|{key}:{value}"));
        }
    }
    Ok(scope)
}

fn binding_scope(
    conn: &Connection,
    path: &str,
    receiver: &str,
    owner: Option<&str>,
) -> Result<Scope, QueryError> {
    let receiver = receiver.trim();
    if receiver.is_empty()
        || receiver.len() > 256
        || !receiver
            .chars()
            .all(|ch| ch.is_alphanumeric() || "_.$:".contains(ch))
    {
        return Ok(Scope {
            key: format!("file:{path}"),
            display: format!("file:{path}"),
            proven: false,
        });
    }
    if let Some(rest) = receiver
        .strip_prefix("self.")
        .or_else(|| receiver.strip_prefix("this."))
    {
        let owner = owner.map_or_else(|| format!("file:{path}"), |owner| format!("owner:{owner}"));
        return Ok(Scope {
            key: format!("{owner}:{rest}"),
            display: format!("{owner}:{rest}"),
            proven: owner.starts_with("owner:"),
        });
    }
    let (base, suffix) = receiver
        .split_once('.')
        .map_or((receiver, ""), |(base, suffix)| (base, suffix));
    let mut stmt = conn.prepare(
        "SELECT metadata_json FROM symbols
         WHERE path IN (?1, ?2) AND name = ?3 AND kind = 'import'
         LIMIT 3",
    )?;
    let imported = stmt
        .query_map(params![path, path.replace('/', "\\"), base], |row| {
            row.get::<_, Option<String>>(0)
        })?
        .collect::<Result<Vec<_>, _>>()?;
    if imported.len() == 1
        && let Some(metadata) = imported[0].as_deref().and_then(parse_value)
        && let Some(source) = metadata_string(&metadata, "source")
    {
        let specifier = metadata_string(&metadata, "specifier").unwrap_or_else(|| base.into());
        let suffix = if suffix.is_empty() {
            String::new()
        } else {
            format!(".{suffix}")
        };
        let source = if source.starts_with('.') {
            let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
            format!("{parent}/{source}")
        } else {
            source
        };
        let display = format!("{source}:{specifier}{suffix}");
        return Ok(Scope {
            key: format!("import:{display}"),
            display,
            proven: true,
        });
    }
    Ok(Scope {
        key: format!("local:{path}:{receiver}"),
        display: format!("local:{path}:{receiver}"),
        proven: imported.is_empty(),
    })
}

fn registration_target(
    row: &RawRegistration,
    metadata: &Value,
) -> (Vec<String>, Option<String>, Option<String>) {
    let api_style = metadata_string(metadata, "api_style");
    if api_style
        .as_deref()
        .is_some_and(|style| style != "call_routing")
        && let Some(name) = row.target_name.as_deref()
        && row
            .target_kind
            .as_deref()
            .is_some_and(|kind| CALLABLE_KINDS.contains(&kind))
    {
        let owner = owner_name(row);
        let display = owner.map_or_else(|| name.to_string(), |owner| format!("{owner}.{name}"));
        let key = format!(
            "{}:{display}",
            row.target_kind.as_deref().unwrap_or("function")
        );
        return (vec![name.to_string()], Some(display), Some(key));
    }
    let mut handlers = BTreeSet::new();
    for key in HANDLER_KEYS {
        match metadata.get(key) {
            Some(Value::String(value)) if !value.trim().is_empty() => {
                handlers.insert(value.trim().to_string());
            }
            Some(Value::Array(values)) if key == "handler_names" => {
                for value in values.iter().filter_map(Value::as_str) {
                    if !value.trim().is_empty() {
                        handlers.insert(value.trim().to_string());
                    }
                }
            }
            _ => {}
        }
    }
    let handlers = handlers.into_iter().collect::<Vec<_>>();
    let subject = (handlers.len() == 1).then(|| handlers[0].clone());
    let target_key = (!handlers.is_empty()).then(|| format!("handlers:{}", handlers.join(",")));
    (handlers, subject, target_key)
}

fn owner_name(row: &RawRegistration) -> Option<String> {
    let name = row.target_name.as_deref()?;
    if let (Some(parent), Some(kind)) = (
        row.target_parent.as_deref(),
        row.target_parent_kind.as_deref(),
    ) && TYPE_KINDS.contains(&kind)
    {
        return Some(match row.target_grandparent.as_deref() {
            Some(grandparent) => format!("{grandparent}.{parent}"),
            None => parent.to_string(),
        });
    }
    row.target_kind
        .as_deref()
        .is_some_and(|kind| TYPE_KINDS.contains(&kind))
        .then(|| name.to_string())
}

fn source_snippet(root: &Path, path: &str, start: usize, end: usize) -> Option<String> {
    if end <= start || !super::is_plain_relative(path) {
        return None;
    }
    let source = dunce::canonicalize(root.join(path)).ok()?;
    crate::workspace::strip_prefix_lossy(&source, &dunce::canonicalize(root).ok()?)?;
    let mut file = File::open(source).ok()?;
    file.seek(SeekFrom::Start(start as u64)).ok()?;
    let mut bytes = vec![0; end.saturating_sub(start).min(MAX_SOURCE_SPAN_BYTES)];
    let read = file.read(&mut bytes).ok()?;
    bytes.truncate(read);
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn route_source_parts(snippet: Option<&str>) -> (Option<String>, Option<String>) {
    let Some(snippet) = snippet else {
        return (None, None);
    };
    let trimmed = snippet.trim_start();
    let head = if let Some(rest) = trimmed.strip_prefix('@') {
        rest.split(['(', '\n', ' ', '\t'])
            .next()
            .unwrap_or_default()
    } else if let Some(rest) = trimmed.strip_prefix("#[") {
        rest.split(['(', ']', '\n', ' ', '\t'])
            .next()
            .unwrap_or_default()
    } else if let Some(rest) = trimmed.strip_prefix('[') {
        rest.split(['(', ']', '\n', ' ', '\t'])
            .next()
            .unwrap_or_default()
    } else {
        trimmed
            .split(['(', '\n', ' ', '\t'])
            .next()
            .unwrap_or_default()
    };
    if head.is_empty() {
        return (None, None);
    }
    let marker = head
        .trim_matches(|ch: char| ch == ']' || ch == '#')
        .to_string();
    let receiver = marker
        .rsplit_once('.')
        .map(|(receiver, _)| receiver.to_string());
    (receiver, Some(marker))
}

fn parse_value(raw: &str) -> Option<Value> {
    (raw.len() <= MAX_METADATA_BYTES)
        .then(|| serde_json::from_str(raw).ok())
        .flatten()
}

fn metadata_string(metadata: &Value, key: &str) -> Option<String> {
    metadata
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
}

fn route_path(pattern_id: &str, metadata: &Value) -> Option<String> {
    let route = metadata_string(metadata, "effective_route_template")
        .or_else(|| metadata_string(metadata, "route_template"))
        .or_else(|| {
            (pattern_id == "nextjs.route_handler.v1" || pattern_id == "nuxt.server_route.v1")
                .then(|| metadata_string(metadata, "normalized_route_template"))
                .flatten()
        })?;
    (!route.trim().is_empty()).then_some(route)
}

fn metadata_has_unknown_prefix(metadata: &Value) -> bool {
    metadata
        .get("effective_route_template")
        .and_then(Value::as_str)
        .is_none()
        && PREFIX_KEYS
            .iter()
            .any(|key| metadata_string(metadata, key).is_some())
}

fn is_runtime_pattern(pattern_id: &str, metadata: &Value) -> bool {
    if pattern_id.starts_with("openapi.")
        || pattern_id.contains("route_reference")
        || pattern_id.contains("route_group")
        || pattern_id.contains("router_mount")
        || pattern_id.contains("include_router")
        || pattern_id.contains("blueprint_registration")
        || pattern_id.contains("route_prefix")
        || pattern_id.contains("route_definition")
    {
        return false;
    }
    let framework = metadata_string(metadata, "framework")
        .unwrap_or_default()
        .to_ascii_lowercase();
    !["react", "vue", "angular", "react-router", "vue-router"]
        .iter()
        .any(|frontend| framework.contains(frontend))
}

fn registration_text(key: &RegistrationKey) -> String {
    match key.verb.as_deref() {
        Some(verb) => format!("{verb} {}", key.route),
        None => key.route.clone(),
    }
}

fn dynamic_registration_remains(
    detector: &Detector<'_>,
    old: &Registration,
    files: &[&ChangedFile],
) -> Result<bool, QueryError> {
    let (Some(name), Some(kind), Some(marker)) = (
        old.target_name.as_deref(),
        old.target_kind.as_deref(),
        old.route_marker.as_deref(),
    ) else {
        return Ok(false);
    };
    let paths = files
        .iter()
        .flat_map(|file| [file.path.clone(), file.path.replace('/', "\\")])
        .collect::<Vec<_>>();
    let paths_json = serde_json::to_string(&paths).unwrap_or_else(|_| "[]".into());
    let mut stmt = detector.conn.prepare(
        "SELECT s.path, s.metadata_json, parent.name, parent.kind, grandparent.name
         FROM symbols s
         LEFT JOIN symbols parent ON parent.symbol_id = s.parent_symbol_id
         LEFT JOIN symbols grandparent ON grandparent.symbol_id = parent.parent_symbol_id
         WHERE s.path IN (SELECT value FROM json_each(?1))
           AND s.name = ?2 AND s.kind = ?3
         LIMIT 17",
    )?;
    let rows = stmt
        .query_map(params![paths_json, name, kind], |row| {
            Ok((
                row.get::<_, String>(0)?.replace('\\', "/"),
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    if rows.len() > 16 {
        return Ok(true);
    }
    for (path, raw_metadata, parent_name, parent_kind, grandparent_name) in rows {
        let owner = parent_kind
            .as_deref()
            .filter(|parent_kind| TYPE_KINDS.contains(parent_kind))
            .and_then(|_| {
                parent_name
                    .as_deref()
                    .map(|parent| match grandparent_name.as_deref() {
                        Some(grandparent) => format!("{grandparent}.{parent}"),
                        None => parent.to_string(),
                    })
            });
        let receiver = marker.rsplit_once('.').map(|(receiver, _)| receiver);
        let scope = if let Some(receiver) = receiver {
            binding_scope(detector.conn, &path, receiver, owner.as_deref())?.key
        } else if owner
            .as_ref()
            .is_some_and(|owner| old.key.scope.ends_with(&format!(":{owner}")))
        {
            old.key.scope.clone()
        } else {
            format!("file:{path}")
        };
        if scope != old.key.scope {
            continue;
        }
        let decorated = raw_metadata
            .as_deref()
            .and_then(parse_value)
            .is_some_and(|metadata| {
                metadata
                    .get("decorators")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .any(|decorator| normalize_marker(decorator).as_deref() == Some(marker))
            });
        if decorated {
            return Ok(true);
        }
    }
    Ok(false)
}

fn normalize_marker(value: &str) -> Option<String> {
    let value = value
        .trim()
        .trim_start_matches('@')
        .trim_start_matches("#[");
    let value = value
        .split(['(', ']', '\n', ' ', '\t'])
        .next()
        .unwrap_or_default();
    (!value.is_empty()).then(|| value.to_string())
}

fn push_cut(cuts: &mut Vec<String>, cut: String) {
    if !cuts.contains(&cut) {
        cuts.push(cut);
    }
}
