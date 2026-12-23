//! Test commands for a working-tree diff, selected from one impact snapshot.

mod subjects;

use crate::{
    Workspace, db, edit_check,
    models::{BlastRadiusResult, CallingTest, ReferenceReport, SiteLabel, Symbol},
    ops::{self, OpError},
    queries::{self, MAX_RESULT_LIMIT, QueryError},
    reference_report::{ImpactReporter, selection_tests_at, unchecked_site_count},
    sync,
    test_commands::CommandFinder,
};
use rusqlite::Connection;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    path::Path,
    time::{Duration, Instant},
};

type Diff = BTreeMap<String, Vec<(usize, usize)>>;
const MAX_EXTRA: usize = 5;
const EXTRA_TIME: Duration = Duration::from_secs(3);

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct SelectionReport {
    pub clean: bool,
    pub tests: Vec<SelectedTest>,
    pub without_command: Vec<SelectedTest>,
    pub tests_found: usize,
    pub without_command_found: usize,
    pub offset: usize,
    pub limit: usize,
    pub limits: Vec<String>,
    pub broader_commands: Vec<BroaderCommand>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct BroaderCommand {
    pub command: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct SelectedTest {
    pub name: String,
    pub path: String,
    pub line: usize,
    pub command: Option<String>,
    pub reason: String,
    pub evidence: Vec<Evidence>,
    pub changes: Vec<Change>,
    pub changes_omitted: usize,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Change {
    pub path: String,
    pub line: usize,
    pub side: &'static str,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Evidence {
    pub change_index: usize,
    pub relation: &'static str,
    pub binding: &'static str,
    pub hops: Option<usize>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Binding {
    Proven,
    Likely,
    NameOnly,
    Unknown,
}

impl Binding {
    fn label(self) -> &'static str {
        match self {
            Self::Proven => "proven",
            Self::Likely => "likely",
            Self::NameOnly => "name_only",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone)]
struct Link {
    change: Change,
    subject: String,
    relation: &'static str,
    binding: Binding,
    hops: usize,
}

impl Link {
    fn through(&self, binding: Binding) -> Self {
        Self {
            relation: if self.hops > 0 && self.relation == "direct" {
                "caller"
            } else {
                self.relation
            },
            binding: self.binding.max(binding),
            hops: self.hops + 1,
            ..self.clone()
        }
    }

    fn reason(&self) -> String {
        let subject = clean_text(&self.subject);
        match (self.binding, self.relation) {
            (Binding::Unknown, _) => format!("The link to `{subject}` is unconfirmed"),
            (Binding::NameOnly, _) => format!("Only a name matches `{subject}`"),
            (_, "edited_test") => "The test itself changed".to_string(),
            (_, "fixture") => format!("Uses the edited fixture `{subject}`"),
            (_, "owner") => {
                format!("Uses the declaring type `{subject}`. Member behavior is unverified")
            }
            (_, "factory") => {
                format!("Reaches `{subject}` through setup. Request coverage is unverified")
            }
            (_, "caller") => format!("Reaches `{subject}` through a caller ({} steps)", self.hops),
            (Binding::Likely, _) => format!("Likely uses `{subject}` directly"),
            _ => format!("Uses `{subject}` directly"),
        }
    }
}

fn clean_text(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_control() || c == '`' { '�' } else { c })
        .take(180)
        .collect()
}

fn first_line(changes: &Diff, subject: &Symbol) -> Option<Change> {
    let path = subject.path.replace('\\', "/");
    let line = changes.get(&path)?.iter().find_map(|&(a, b)| {
        let start = a.max(subject.start_line);
        (start <= b.min(subject.end_line)).then_some(start)
    })?;
    Some(Change {
        path,
        line,
        side: "worktree",
    })
}

#[derive(Default)]
pub(crate) struct EvidenceMap {
    links: HashMap<String, Vec<Link>>,
    pending: VecDeque<(String, Vec<Link>)>,
    checked: HashSet<String>,
    limits: BTreeSet<String>,
    additional: BTreeSet<(String, usize)>,
    actual: Diff,
    removed: Vec<edit_check::Removal>,
}

impl EvidenceMap {
    pub(crate) fn record_target(
        &mut self,
        conn: &Connection,
        subject: &Symbol,
        report: &ReferenceReport,
    ) {
        let Some(change) = self.subject_change(subject) else {
            return;
        };
        self.checked.insert(subject.symbol_id.clone());
        let relation = self.setup_relation(conn, subject);
        let root = Link {
            change,
            subject: subject.name.clone(),
            relation,
            binding: Binding::Proven,
            hops: 0,
        };
        self.record_report(report, &[root]);
    }

    fn record_report(&mut self, report: &ReferenceReport, origins: &[Link]) {
        let mut sites = BTreeMap::new();
        for site in &report.sites {
            let binding = match site.label {
                SiteLabel::Proven => Binding::Proven,
                SiteLabel::Likely if site.basis.starts_with("name only") => Binding::NameOnly,
                SiteLabel::Likely if site.basis.starts_with("receiver not typed") => {
                    Binding::Unknown
                }
                SiteLabel::Likely => Binding::Likely,
                _ => continue,
            };
            let id = site.site.from_symbol_id.as_str();
            if id.is_empty() {
                continue;
            }
            if sites.len() >= MAX_RESULT_LIMIT && !sites.contains_key(id) {
                self.limits
                    .insert("Caller evidence reached 200 locations.".into());
                continue;
            }
            sites
                .entry(id)
                .and_modify(|b: &mut Binding| *b = (*b).min(binding))
                .or_insert(binding);
        }
        for test in &report.tests {
            self.remember(&test.path, test.line);
            if self.links.len() >= MAX_RESULT_LIMIT && !self.links.contains_key(&test.symbol_id) {
                self.limits
                    .insert("Test evidence reached 200 identities.".into());
                break;
            }
            let binding = sites
                .remove(test.symbol_id.as_str())
                .unwrap_or(if test.name_only {
                    Binding::NameOnly
                } else {
                    Binding::Unknown
                });
            let links = self.links.entry(test.symbol_id.clone()).or_default();
            links.extend(origins.iter().map(|o| o.through(binding)));
        }
        for (id, binding) in sites {
            if binding >= Binding::NameOnly || self.checked.contains(id) {
                continue;
            }
            let paths = origins.iter().map(|o| o.through(binding));
            if let Some((_, existing)) = self.pending.iter_mut().find(|(k, _)| k == id) {
                existing.extend(paths);
            } else if self.pending.len() < MAX_RESULT_LIMIT {
                self.pending.push_back((id.to_owned(), paths.collect()));
            } else {
                self.limits
                    .insert("Caller evidence reached 200 locations.".into());
                break;
            }
        }
    }

    fn callers(
        &mut self,
        ws: &Workspace,
        conn: &Connection,
        depth: usize,
        budget: &mut Budget,
    ) -> Result<(), QueryError> {
        let mut reporter = ImpactReporter::new(conn, &ws.root);
        while let Some((id, mut paths)) = self.pending.pop_front() {
            paths.retain(|o| o.hops < depth);
            if paths.is_empty() || !self.checked.insert(id.clone()) {
                continue;
            }
            let Some(remaining) = budget.take() else {
                self.limits
                    .insert("Additional evidence stopped at five targets or three seconds.".into());
                break;
            };
            let Some(symbol) = queries::get_symbol_by_id(conn, &id)? else {
                self.limits
                    .insert("A caller is missing from the index.".into());
                continue;
            };
            if !current(ws, conn, &symbol.path.replace('\\', "/"))? {
                self.limits
                    .insert("A caller is stale or outside the project.".into());
                continue;
            }
            match reporter.report_within(&symbol, remaining) {
                Ok(report) => {
                    if unchecked_site_count(&report) > 0 {
                        self.limits
                            .insert("Some caller sites were not checked.".into());
                    }
                    self.record_report(&report, &paths);
                }
                Err(_) => {
                    self.limits.insert("A caller lookup failed.".into());
                }
            }
        }
        Ok(())
    }
}

struct Budget {
    start: Instant,
    count: usize,
}

impl Budget {
    fn expired(&self) -> bool {
        self.start.elapsed() >= EXTRA_TIME
    }
    fn new() -> Self {
        Self {
            start: Instant::now(),
            count: 0,
        }
    }
    fn take(&mut self) -> Option<Duration> {
        if self.count >= MAX_EXTRA {
            return None;
        }
        self.count += 1;
        EXTRA_TIME
            .checked_sub(self.start.elapsed())
            .filter(|d| !d.is_zero())
    }
}

fn current(ws: &Workspace, conn: &Connection, path: &str) -> Result<bool, QueryError> {
    if Path::new(path).is_absolute() || path.chars().any(char::is_control) {
        return Ok(false);
    }
    let Ok((abs, rel)) = ws.resolve_path(Path::new(path)) else {
        return Ok(false);
    };
    if rel != path || ws.nested_project_root(&abs).is_some() {
        return Ok(false);
    }
    let Some(file) = queries::get_file(conn, path)? else {
        return Ok(false);
    };
    Ok(abs
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() == file.content_bytes as u64)
        && std::fs::read(abs)
            .is_ok_and(|b| sync::compute_content_hash_matches(&b, &file.content_hash)))
}

fn impact_limits(res: &BlastRadiusResult, limits: &mut BTreeSet<String>) {
    if res.traversal_ceiling_reached
        || res.impacted_symbols_truncated
        || res.likely_tests_truncated
        || res.tests_past_depth_cut
    {
        limits.insert("Impact reached its 200-row discovery limit. More tests may exist.".into());
    }
    if let Some(d) = res.stopped_at_depth {
        let extra = res
            .tests_past_depth
            .map(|n| format!(" {n} more test locations are known."))
            .unwrap_or_default();
        limits.insert(format!("Callers continue beyond depth {d}.{extra}"));
    }
    if !res.open_ends.is_empty() {
        let end = &res.open_ends[0];
        limits.insert(format!(
            "{} open ends, including {}:{}. Runtime callers may be missing.",
            res.open_ends.len(),
            clean_text(&end.path),
            end.line
        ));
    }
    if let Some(gap) = &res.coverage_gap {
        limits.insert(format!(
            "Incomplete reference data for {}.",
            gap.languages.join(", ")
        ));
    }
    if res.module_tests_incomplete {
        limits.insert("Module initialization coverage is incomplete.".into());
    }
    for (n, kind) in [
        (res.report_symbols_unchecked, "symbols not checked"),
        (res.report_symbols_failed, "failed lookups"),
        (res.report_sites_unchecked, "sites not checked"),
    ] {
        if let Some(n) = n.filter(|n| *n > 0) {
            limits.insert(format!("{n} {kind}."));
        }
    }
}

fn selected(mut test: CallingTest, mut links: Vec<Link>) -> SelectedTest {
    if test.path.split('/').any(|p| p.starts_with('-'))
        || test.name.chars().any(char::is_control)
        || test
            .command
            .as_deref()
            .is_some_and(|cmd| cmd.chars().any(char::is_control))
    {
        test.command = None;
        test.reason = Some("Unsafe runner argument.".into());
    }
    links.sort_by_key(|o| (o.binding, o.hops));
    let mut seen = BTreeSet::new();
    links.retain(|o| seen.insert(o.change.clone()));
    let omitted = links.len().saturating_sub(3);
    links.truncate(3);
    let first = links.first();
    let mut reason = first.map(Link::reason).unwrap_or_else(|| {
        "Impact location only. The link to a specific edit is unconfirmed".into()
    });
    if first.is_none_or(|o| o.binding >= Binding::NameOnly) {
        test.command = None;
    } else if test.command.is_none() {
        reason.push_str(". ");
        reason.push_str(
            test.reason
                .as_deref()
                .unwrap_or("No specific command for this runner"),
        );
    }
    SelectedTest {
        name: test.name,
        path: test.path,
        line: test.line,
        command: test.command,
        reason,
        evidence: links
            .iter()
            .enumerate()
            .map(|(change_index, o)| Evidence {
                change_index,
                relation: o.relation,
                binding: o.binding.label(),
                hops: Some(o.hops),
            })
            .collect(),
        changes: links.into_iter().map(|o| o.change).collect(),
        changes_omitted: omitted,
    }
}

fn scoped_suites(
    ws: &Workspace,
    paths: &BTreeSet<String>,
    limits: &mut BTreeSet<String>,
) -> Vec<BroaderCommand> {
    let mut finder = CommandFinder::new(&ws.root);
    let mut suites = BTreeMap::<String, Vec<String>>::new();
    let mut uncovered = Vec::new();
    for path in paths {
        let safe = path
            .chars()
            .all(|c| c.is_alphanumeric() || "/._- ".contains(c))
            && !path.split('/').any(|p| p.starts_with('-'));
        if safe && let Some(command) = finder.broader_test_command(Some(path)) {
            suites.entry(command).or_default().push(path.clone());
        } else {
            uncovered.push(path);
        }
    }
    if let Some(first) = uncovered.first() {
        limits.insert(format!(
            "No compatible broader command for {} path(s), including {}.",
            uncovered.len(),
            clean_text(first)
        ));
    }
    suites
        .into_iter()
        .map(|(command, paths)| BroaderCommand { command, paths })
        .collect()
}

fn verified_edits(
    workspace: &Workspace,
    conn: &Connection,
    changes: &Diff,
    limits: &mut BTreeSet<String>,
) -> Result<BTreeSet<String>, QueryError> {
    let mut valid = BTreeSet::new();
    let mut skipped = 0;
    let mut examples = Vec::new();
    for path in changes.keys().take(MAX_RESULT_LIMIT) {
        if current(workspace, conn, path)? {
            valid.insert(path.clone());
        } else {
            skipped += 1;
            if examples.len() < 3 {
                examples.push(clean_text(path));
            }
        }
    }
    if skipped > 0 {
        limits.insert(format!(
            "{skipped} edited paths missing, unsupported or stale, including {}.",
            examples.join(", ")
        ));
    }
    if changes.len() > MAX_RESULT_LIMIT {
        limits.insert("Only the first 200 edited files were verified.".into());
    }
    Ok(valid)
}

fn resolve_locations(
    workspace: &Workspace,
    conn: &Connection,
    locations: impl Iterator<Item = (String, usize)>,
    limits: &mut BTreeSet<String>,
) -> Result<Vec<CallingTest>, QueryError> {
    let mut places = Vec::new();
    let mut checked = HashMap::new();
    for (path, line) in locations {
        if places.len() == MAX_RESULT_LIMIT {
            limits.insert("Only 200 test locations were checked.".into());
            break;
        }
        let fresh = match checked.entry(path.clone()) {
            std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                *entry.insert(current(workspace, conn, &path)?)
            }
        };
        if fresh {
            places.push((path, line));
        } else {
            limits.insert("Stale or out-of-project test locations were skipped.".into());
        }
    }
    let mut tests = selection_tests_at(conn, &workspace.root, &places)?;
    if tests.len() > MAX_RESULT_LIMIT {
        tests.truncate(MAX_RESULT_LIMIT);
        limits.insert("Only 200 test identities were retained.".into());
    }
    Ok(tests)
}

fn strength(e: &Evidence) -> (u8, usize, u8) {
    let binding = match e.binding {
        "proven" => 0,
        "likely" => 1,
        _ => 2,
    };
    let tier = match (binding, e.relation) {
        (2, _) => 5,
        (_, "direct") => 0,
        (_, "caller" | "fixture") => 1,
        (_, "factory" | "owner") => 2,
        (_, "edited_test") => 3,
        _ => 4,
    };
    (tier, e.hops.unwrap_or(usize::MAX), binding)
}

fn rank(tests: &mut [SelectedTest]) {
    let mut counts = BTreeMap::<Change, usize>::new();
    for at in 0..tests.len() {
        let key = |i: &usize| {
            let row = &tests[*i];
            let priority = row.evidence.iter().map(strength).min();
            let uses = row
                .evidence
                .iter()
                .filter(|e| Some(strength(e)) == priority)
                .map(|e| {
                    counts
                        .get(&row.changes[e.change_index])
                        .copied()
                        .unwrap_or(0)
                })
                .min()
                .unwrap_or(usize::MAX);
            (
                priority.unwrap_or((6, usize::MAX, 2)),
                uses,
                &row.path,
                row.line,
                &row.name,
            )
        };
        let Some(index) = (at..tests.len()).min_by_key(key) else {
            break;
        };
        tests.swap(at, index);
        for e in &tests[at].evidence {
            if matches!(e.binding, "likely" | "proven") {
                *counts
                    .entry(tests[at].changes[e.change_index].clone())
                    .or_default() += 1;
            }
        }
    }
}

/// Select specific tests for the current diff without running them.
pub fn select_diff_tests(
    workspace: &Workspace,
    conn: &Connection,
    depth: usize,
    offset: usize,
    limit: usize,
) -> Result<SelectionReport, OpError> {
    select_with_previous(
        workspace,
        conn,
        depth,
        offset,
        limit,
        &mut Default::default(),
    )
}

/// Reuse the old side of the diff across requests in one server.
pub fn select_with_previous(
    workspace: &Workspace,
    conn: &Connection,
    depth: usize,
    offset: usize,
    limit: usize,
    previous: &mut edit_check::PreviousFiles,
) -> Result<SelectionReport, OpError> {
    queries::validate_result_page(offset, limit)?;
    let depth = if depth == 0 { 2 } else { depth.min(5) };
    let _snapshot = db::read_snapshot(conn).map_err(QueryError::from)?;
    let diff = edit_check::selection_diff(&workspace.root)?;
    previous.prepare(workspace, diff.revision);
    let changes = diff.touched;
    let mut page = SelectionReport {
        clean: changes.is_empty() && !diff.incomplete,
        offset,
        limit,
        ..Default::default()
    };
    if page.clean {
        return Ok(page);
    }
    let mut map = EvidenceMap {
        actual: diff.added,
        removed: diff.removals,
        ..Default::default()
    };
    if diff.incomplete {
        map.limits
            .insert("Some earlier declarations or deleted lines could not be verified.".into());
    }
    let res = ops::diff_impact(
        workspace,
        conn,
        &changes,
        depth,
        MAX_RESULT_LIMIT,
        false,
        Some(&mut map),
    )?;
    impact_limits(&res, &mut map.limits);
    let valid = verified_edits(workspace, conn, &changes, &mut map.limits)?;
    let places = res.likely_tests.iter().map(|t| (t.path.clone(), t.line));
    let mut tests = resolve_locations(workspace, conn, places, &mut map.limits)?;
    let mut budget = Budget::new();
    for (path, ranges) in diff.old.iter().filter(|(p, _)| valid.contains(*p)) {
        if budget.expired() {
            map.limits
                .insert("Earlier values could not all be checked.".into());
            break;
        }
        if path.ends_with(".py") {
            map.previous_values(workspace, conn, previous, path, ranges, &mut budget)?;
        } else if matches!(
            path.rsplit_once('.').map(|(_, ext)| ext),
            Some("js" | "jsx" | "ts" | "tsx" | "cjs" | "mjs")
        ) {
            map.dispatch_values(workspace, conn, previous, path, ranges, &mut budget)?;
        }
    }
    if !tests.is_empty()
        && let Err(_err) = map.callers(workspace, conn, depth, &mut budget)
    {
        map.limits
            .insert("Additional caller evidence was unavailable.".into());
    }
    if map
        .expand(workspace, conn, &valid, depth, &mut budget)
        .is_err()
    {
        map.limits
            .insert("Some added subjects could not be checked.".into());
    }
    for location in &res.likely_tests {
        map.additional
            .remove(&(location.path.clone(), location.line));
    }
    if !map.additional.is_empty() {
        let available = MAX_RESULT_LIMIT.saturating_sub(tests.len());
        let locations = std::mem::take(&mut map.additional);
        match resolve_locations(workspace, conn, locations.into_iter(), &mut map.limits) {
            Ok(extra) => {
                if extra.len() > available {
                    map.limits
                        .insert("Additional tests did not fit within 200 identities.".into());
                }
                tests.extend(extra.into_iter().take(available));
            }
            Err(_) => {
                map.limits
                    .insert("Additional test identities could not be resolved.".into());
            }
        }
    }
    let mut identities = HashSet::new();
    let mut commands = HashSet::new();
    let mut broader = BTreeSet::new();
    if res.stopped_at_depth.is_some()
        || res.traversal_ceiling_reached
        || res.likely_tests_truncated
        || res.report_sites_unchecked.is_some()
        || res.report_symbols_failed.is_some()
    {
        broader.extend(valid.iter().cloned());
    }
    for test in tests {
        if !identities.insert(test.symbol_id.clone()) {
            continue;
        }
        let mut links = map.links.remove(&test.symbol_id).unwrap_or_default();
        if changes.contains_key(&test.path)
            && let Some(symbol) = queries::get_symbol_by_id(conn, &test.symbol_id)?
            && let Some(change) = map.subject_change(&symbol)
        {
            links.push(Link {
                change,
                subject: test.name.clone(),
                relation: "edited_test",
                binding: Binding::Proven,
                hops: 0,
            });
        }
        links.retain(|o| {
            o.hops <= depth
                && (valid.contains(&o.change.path)
                    || (o.change.side == "head"
                        && map.removed.iter().any(|h| {
                            h.old_path == o.change.path
                                && h.head_line == o.change.line
                                && valid.contains(&h.path)
                        })))
        });
        let row = selected(test, links);
        if let Some(cmd) = &row.command {
            if commands.insert(cmd.clone()) {
                page.tests.push(row);
            }
        } else {
            if row
                .evidence
                .iter()
                .any(|e| matches!(e.binding, "likely" | "proven"))
            {
                broader.insert(row.path.clone());
            }
            page.without_command.push(row);
        }
    }
    if page.tests.is_empty() && page.without_command.is_empty() {
        map.limits.insert(
            "No supported test link for this diff. Runtime or unindexed tests may exist.".into(),
        );
    }
    page.broader_commands = scoped_suites(workspace, &broader, &mut map.limits);
    page.limits = map.limits.into_iter().collect();
    rank(&mut page.tests);
    rank(&mut page.without_command);
    page.tests_found = page.tests.len();
    page.without_command_found = page.without_command.len();
    page.tests = page.tests.into_iter().skip(offset).take(limit).collect();
    page.without_command = page
        .without_command
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect();
    Ok(page)
}
