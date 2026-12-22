//! Pair a descriptor change with the exact assertions that changed their access operation.
use super::{
    Advisories, ComparedFile, Finding, FindingDisposition, FindingEvidence, MAX_EVIDENCE,
    ReferenceReport, RevisionSide, Row, SiteLabel, Symbol, reference_report_for_edit,
    unchecked_site_count,
};
use crate::edit_check::{Hunks, is_plain_relative};
use crate::models::{LabeledSite, SiteAccess};
use crate::queries::get_file;
use crate::sync::compute_content_hash_matches;
use rusqlite::Connection;
use std::io::Read;
use std::path::Path;

const MAX_FILE_BYTES: u64 = 512 * 1024;

pub(super) fn verified_source(conn: &Connection, root: &Path, path: &str) -> Option<String> {
    if !is_plain_relative(path) {
        return None;
    }
    let fact = get_file(conn, path).ok()??;
    if fact.path != path || !(0..=MAX_FILE_BYTES as i64).contains(&fact.content_bytes) {
        return None;
    }
    let file = root.join(path).canonicalize().ok()?;
    if !dunce::simplified(&file).starts_with(dunce::simplified(&root.canonicalize().ok()?)) {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .ok()?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as i64 != fact.content_bytes
        || !compute_content_hash_matches(&bytes, &fact.content_hash)
    {
        return None;
    }
    String::from_utf8(bytes).ok()
}

pub(super) fn same_owner(file: &ComparedFile, old: &Row, new: &Row) -> bool {
    fn owner<'a>(rows: &'a [Row], row: &Row) -> Option<&'a Row> {
        let parent = row.symbol.parent_symbol_id.as_ref()?;
        let owning = rows
            .iter()
            .find(|r| &r.symbol.symbol_id == parent && r.symbol.kind == "class")?;
        let alone = rows
            .iter()
            .filter(|r| {
                r.parents == row.parents
                    && r.symbol.name == row.symbol.name
                    && matches!(r.symbol.kind.as_str(), "method" | "property")
            })
            .count()
            == 1;
        (alone && rows.iter().filter(|r| r.key() == owning.key()).count() == 1).then_some(owning)
    }
    matches!((owner(&file.before,old),owner(&file.after,new)),(Some(a),Some(b)) if a.key()==b.key())
}

fn complete(report: &ReferenceReport) -> bool {
    unchecked_site_count(report) == 0
        && report.counts.unresolved == 0
        && report.coverage_gap.is_none()
        && report.sites.iter().all(|s| s.label == SiteLabel::Proven)
}

pub(super) fn prioritize_reads(sites: &[LabeledSite], tests: &mut [super::CallingTest]) {
    let reads: std::collections::HashSet<_> = sites
        .iter()
        .filter(|site| site.site.kind == "member_access" && site.label == SiteLabel::Proven)
        .map(|site| &site.site.from_symbol_id)
        .collect();
    tests.sort_by_key(|test| !reads.contains(&test.symbol_id));
}

pub(super) fn compare(
    pass: &Advisories<'_, '_>,
    old: &Symbol,
    new: &Symbol,
    finding: &mut Finding,
    current: &mut ReferenceReport,
    all_files: bool,
) {
    current
        .sites
        .sort_by_key(|site| site.site.kind != "member_access");
    prioritize_reads(&current.sites, &mut current.tests);
    if !all_files
        || pass.budget.spent()
        || !complete(current)
        || current.sites.len() > MAX_EVIDENCE / 2
    {
        finding
            .coverage
            .push("An incomplete comparison prevents pairing the descriptor and its uses.".into());
        return;
    }
    if current
        .sites
        .iter()
        .any(|site| site.site.kind == "member_access")
    {
        return;
    }
    let lister = pass.lister;
    let Ok(base) = reference_report_for_edit(lister.base_conn, lister.base_root, old, None) else {
        finding
            .coverage
            .push("Base descriptor consumers were unavailable.".into());
        return;
    };
    for read in base
        .sites
        .iter()
        .filter(|site| site.label == SiteLabel::Proven && site.access == Some(SiteAccess::Read))
        .take(MAX_EVIDENCE - 1)
    {
        finding.disposition = FindingDisposition::Review;
        if let Some(line) = read.site.start_line
            && let Some(path) = pass
                .compared
                .iter()
                .find(|file| file.changed.path == read.site.path)
                .and_then(|file| file.changed.base_path.as_ref())
        {
            finding.evidence.push(FindingEvidence {
                path: path.clone(),
                line,
                side: RevisionSide::Base,
                reason: "This consumer previously read the property.".into(),
            });
        }
    }
    if current.sites.is_empty()
        || current.sites.len() != base.sites.len()
        || !complete(&base)
        || pass.budget.spent()
        || finding.before.as_deref() != Some("@property")
        || new.name != old.name
        || old.path != new.path
    {
        return;
    }
    let mut paired = Vec::new();
    for site in &current.sites {
        let Some(evidence) = pair(pass, &base, site, &new.name) else {
            finding.coverage.push(
                "No exact assertion transition was established for every indexed use.".into(),
            );
            return;
        };
        paired.extend(evidence);
    }
    if pass.budget.spent() {
        return;
    }
    paired.extend(finding.evidence.drain(..).take(1));
    paired.truncate(MAX_EVIDENCE);
    finding.evidence = paired;
    finding.disposition = FindingDisposition::UpdatedTogether;
}

fn contains(hunks: &Hunks, path: &str, line: usize) -> bool {
    hunks
        .get(path)
        .is_some_and(|ranges| ranges.iter().any(|(a, b)| (*a..=*b).contains(&line)))
}

fn unique<T>(mut iter: impl Iterator<Item = T>) -> Option<T> {
    let first = iter.next()?;
    iter.next().is_none().then_some(first)
}

fn pair(
    pass: &Advisories<'_, '_>,
    base: &ReferenceReport,
    site: &LabeledSite,
    name: &str,
) -> Option<[FindingEvidence; 2]> {
    if pass.budget.spent()
        || site.arg_count != Some(0)
        || !matches!(site.site.kind.as_str(), "call" | "calls")
    {
        return None;
    }
    let path = &site.site.path;
    let file = pass
        .compared
        .iter()
        .find(|file| &file.changed.path == path && !file.changed.untracked)?;
    let old_path = file.changed.base_path.as_ref()?;
    let current = file
        .after
        .iter()
        .find(|r| r.symbol.symbol_id == site.site.from_symbol_id && r.symbol.is_test)?;
    let key = current.key();
    unique(file.after.iter().filter(|r| r.key() == key))?;
    let previous = unique(
        file.before
            .iter()
            .filter(|r| r.key() == key && r.symbol.is_test),
    )?;
    let old = unique(base.sites.iter().filter(|s| {
        s.site.from_symbol_id == previous.symbol.symbol_id
            && s.site.path == *path
            && s.site.kind == "member_access"
            && s.access == Some(SiteAccess::Read)
    }))?;
    let old_line = old.site.start_line?;
    let line = site.site.start_line?;
    if !contains(pass.base_hunks, path, old_line) || !contains(pass.lister.hunks, path, line) {
        return None;
    }
    let old_source = verified_source(pass.lister.base_conn, pass.lister.base_root, path)?;
    let source = verified_source(pass.lister.conn, pass.lister.root, path)?;
    let old_assertion = old_source.lines().nth(old_line.checked_sub(1)?)?;
    let assertion = source.lines().nth(line.checked_sub(1)?)?;
    let col = old.site.start_column?;
    let (receiver, rest) = old_assertion
        .trim_start()
        .strip_prefix("assert ")?
        .split_once('.')?;
    if receiver.is_empty()
        || !receiver.chars().all(|c| c == '_' || c.is_alphanumeric())
        || !rest.strip_prefix(name)?.starts_with(" == ")
        || !old_assertion.get(col..)?.starts_with(name)
        || site.site.start_column != Some(col)
    {
        return None;
    }
    let mut expected = old_assertion.to_owned();
    expected.insert_str(col + name.len(), "()");
    if expected != assertion {
        return None;
    }
    let before_body = old_source.get(previous.symbol.start_byte..previous.symbol.end_byte)?;
    let after_body = source.get(current.symbol.start_byte..current.symbol.end_byte)?;
    if before_body.replacen(old_assertion, assertion, 1) != after_body {
        return None;
    }
    Some([
        FindingEvidence {
            path: old_path.clone(),
            line: old_line,
            side: RevisionSide::Base,
            reason: "The assertion read the property.".into(),
        },
        FindingEvidence {
            path: path.clone(),
            line,
            side: RevisionSide::Current,
            reason: "The same assertion calls the method.".into(),
        },
    ])
}
