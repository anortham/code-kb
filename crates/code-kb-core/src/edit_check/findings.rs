//! Advisory evidence for explicit diff checks. These findings never participate in Stop.
mod conventions;

use super::{
    Budget, ComparedFile, Detector, EditCheck, FoundTests, Row, SiteLister, WalkedTests,
    file_is_indexed,
};
use crate::models::{CallingTest, ReferenceReport, SiteLabel, Symbol};
use crate::queries::{QueryError, find_sibling_conventions, has_table};
use crate::reference_report::{reference_report_for_edit, unchecked_site_count};
use crate::test_commands::CommandFinder;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

const MAX_EVIDENCE: usize = 8;
const MAX_TEST_EXAMPLES: usize = 3;
const MAX_FILE_MARKERS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationReport {
    #[serde(flatten)]
    pub check: EditCheck,
    pub findings: Vec<Finding>,
}

impl From<EditCheck> for VerificationReport {
    fn from(check: EditCheck) -> Self {
        Self {
            check,
            findings: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    MarkerRemoved,
    MissingConvention,
    RegistrationRemoved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevisionSide {
    Base,
    Current,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingEvidence {
    pub path: String,
    pub line: usize,
    pub side: RevisionSide,
    pub reason: String,
}

/// Whether a contract change has an outstanding use supported by indexed evidence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingDisposition {
    #[default]
    Review,
    Observed,
    UpdatedTogether,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    #[serde(default)]
    pub disposition: FindingDisposition,
    pub kind: FindingKind,
    pub subject: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub path: String,
    pub line: usize,
    pub side: RevisionSide,
    pub evidence: Vec<FindingEvidence>,
    pub tests: Vec<CallingTest>,
    pub coverage: Vec<String>,
}

pub(super) struct Advisories<'a, 'db> {
    pub budget: &'a Budget,
    pub slots: usize,
    pub lister: &'a SiteLister<'db>,
    pub stale: &'a HashSet<String>,
    pub files_complete: bool,
    pub parameter_changes: HashSet<(String, String)>,
}

struct Candidate<'a> {
    finding: Finding,
    target: &'a Symbol,
}

impl Advisories<'_, '_> {
    pub(super) fn collect(
        &self,
        detector: &Detector<'_>,
        compared: &[ComparedFile],
        check: &mut EditCheck,
        found: &mut FoundTests,
    ) -> Vec<Finding> {
        if self.budget.spent() {
            check
                .cuts
                .push(self.budget.cut("advisory changes were checked"));
            return Vec::new();
        }
        if self.slots == 0 {
            check
                .cuts
                .push("The changed-symbol limit left no room for advisory checks.".into());
            return Vec::new();
        }
        let files = self.comparable_files(detector, compared, check);
        let mut candidates = Vec::new();
        let moves_known = self.files_complete && files.len() == check.files_changed;
        let mut history = moves_known.then(|| conventions::History::new(&files));
        if !moves_known {
            check.cuts.push("The diff is incomplete. Potential moves prevent checking additions and HTTP registrations.".into());
        }
        let mut findings = Vec::new();
        if moves_known && !self.budget.spent() {
            let changed: Vec<_> = files.iter().map(|file| &file.changed).collect();
            match super::registrations::removed(
                detector,
                &changed,
                self.budget,
                &mut check.cuts,
                self.slots,
            ) {
                Ok(routes) => findings = routes,
                Err(error) => check
                    .cuts
                    .push(format!("HTTP registrations could not be compared: {error}")),
            }
        }
        if has_table(&detector.base.conn, "symbol_annotations")
            && has_table(detector.conn, "symbol_annotations")
        {
            for file in &files {
                if self.budget.spent() {
                    check
                        .cuts
                        .push(self.budget.cut("all markers were compared"));
                    break;
                }
                if let Err(error) = marker_changes(
                    detector,
                    file,
                    &mut candidates,
                    history.as_mut(),
                    self,
                    &mut check.cuts,
                ) {
                    check.cuts.push(format!(
                        "Could not compare annotations in {}: {error}",
                        file.changed.path
                    ));
                }
                if candidates.len() > self.slots {
                    check
                        .cuts
                        .push("The changed-symbol limit cut the advisory checks.".into());
                    break;
                }
            }
        } else {
            check.cuts.push(
                "The annotation table is unavailable. Marker changes could not be checked.".into(),
            );
        }
        let hints = history.map(|history| history.hints).unwrap_or_default();
        if candidates.len() <= self.slots
            && candidates.len() + hints.len() + findings.len() > self.slots
        {
            check
                .cuts
                .push("The changed-symbol limit cut the advisory checks.".into());
        }
        findings.truncate(self.slots.saturating_sub(candidates.len()));
        if findings.iter().any(|route| {
            self.parameter_changes
                .contains(&(route.path.clone(), route.subject.clone()))
        }) {
            found.failures.push(
                "the handler also changed parameters and framework-dispatched clients may be missing".into(),
            );
        }
        candidates.extend(hints);
        for Candidate {
            mut finding,
            target,
        } in candidates.into_iter().take(self.slots - findings.len())
        {
            if self.budget.spent() {
                check
                    .cuts
                    .push(self.budget.cut("all advisory subjects were checked"));
                break;
            }
            self.consumers(&mut finding, target, found);
            findings.push(finding);
        }
        findings.sort_by_key(|finding| {
            (
                finding.disposition != FindingDisposition::Review,
                finding.kind == FindingKind::MissingConvention,
                finding.tests.is_empty()
                    && (finding.kind == FindingKind::RegistrationRemoved
                        || finding.evidence.len() < 2),
            )
        });
        findings
    }

    fn comparable_files<'a>(
        &self,
        detector: &Detector<'_>,
        compared: &'a [ComparedFile],
        check: &mut EditCheck,
    ) -> Vec<&'a ComparedFile> {
        let mut usable = Vec::new();
        if compared.len() != check.files_changed {
            check.cuts.push(
                "Some changed files were not indexed. Advisory checks are incomplete.".into(),
            );
        }
        for file in compared {
            if self.budget.spent() {
                check
                    .cuts
                    .push(self.budget.cut("all advisory inputs were checked"));
                break;
            }
            let path = &file.changed.path;
            let status = if self.stale.contains(path) {
                Err("index refresh failed")
            } else if file.changed.base_path.is_some()
                && !file_is_indexed(&detector.base.conn, path).unwrap_or(false)
            {
                Err("base file unavailable")
            } else if detector.root.join(path).exists()
                && !file_is_indexed(detector.conn, path).unwrap_or(false)
            {
                Err("current file unavailable")
            } else if !parsed(&detector.base.conn, path) || !parsed(detector.conn, path) {
                Err("parse error or unavailable diagnostics")
            } else {
                Ok(())
            };
            match status {
                Ok(()) => usable.push(file),
                Err(reason) => check
                    .cuts
                    .push(format!("Advisory checks skipped {path} ({reason}).")),
            }
        }
        usable
    }

    fn consumers(&self, finding: &mut Finding, target: &Symbol, found: &mut FoundTests) {
        let report =
            match reference_report_for_edit(self.lister.conn, self.lister.root, target, None) {
                Ok(report) => report,
                Err(error) => {
                    let message =
                        format!("Could not check consumers of {}: {error}", finding.subject);
                    if finding.disposition == FindingDisposition::Review {
                        found.paths.push(target.path.clone());
                        found.failures.push(message.clone());
                    }
                    finding.coverage.push(message);
                    return;
                }
            };
        if report.sites.iter().any(|site| {
            site.label == SiteLabel::Proven
                || (site.label == SiteLabel::Likely && !site.basis.starts_with("name only"))
        }) {
            finding.disposition = FindingDisposition::Review;
        }
        add_evidence(finding, &report);
        let review = finding.disposition == FindingDisposition::Review;
        if review {
            found.paths.push(target.path.clone());
        }
        let unchecked = unchecked_site_count(&report);
        if unchecked > 0 {
            let message = format!(
                "{unchecked} reference sites of {} were not checked in time",
                finding.subject
            );
            if review {
                found.failures.push(message.clone());
            }
            finding.coverage.push(message);
        }
        let mut walked = if self.budget.spent() {
            WalkedTests {
                failure: Some(format!(
                    "time ran out before walking callers of {}",
                    finding.subject
                )),
                ..Default::default()
            }
        } else {
            self.lister
                .walked_tests(&report)
                .unwrap_or_else(|error| WalkedTests {
                    failure: Some(format!(
                        "could not walk callers of {}: {error}",
                        finding.subject
                    )),
                    ..Default::default()
                })
        };
        let mut direct = report.tests;
        let mut finder = CommandFinder::new(self.lister.root);
        for test in direct.iter_mut().chain(&mut walked.tests) {
            test.command = test
                .command
                .take()
                .and_then(|command| finder.scoped_test(&test.path, command));
        }
        for test in &mut direct {
            test.reason = Some(if test.name_only {
                format!("possible use of {} by name only", finding.subject)
            } else {
                format!("direct call or use of {}", finding.subject)
            });
        }
        for test in &mut walked.tests {
            test.reason = Some(format!("reaches {} through a caller", finding.subject));
        }
        let mut seen = HashSet::new();
        let distinct = direct
            .iter()
            .chain(&walked.tests)
            .filter(|test| seen.insert((&test.path, test.line)));
        for test in distinct {
            if finding.tests.len() < MAX_TEST_EXAMPLES {
                finding.tests.push(test.clone());
            }
        }
        if seen.len() > MAX_TEST_EXAMPLES {
            finding.coverage.push(format!(
                "Showing {MAX_TEST_EXAMPLES} of {} related tests here.",
                seen.len()
            ));
        }
        if seen.is_empty() {
            const MISSING: &str = "some findings have no test linked by indexed references";
            if review && !found.failures.iter().any(|reason| reason == MISSING) {
                found.failures.push(MISSING.into());
            }
            finding
                .coverage
                .push("Framework dispatch and unindexed tests may be missing.".into());
        }
        if review {
            found.add_change(Vec::new(), direct, WalkedTests::default(), walked);
        }
    }
}

fn parsed(conn: &Connection, path: &str) -> bool {
    conn.query_row(
        "SELECT NOT EXISTS (SELECT 1 FROM parse_diagnostics WHERE kind='error' AND path IN (?1,?2))",
        params![path, path.replace('/', "\\")], |row| row.get(0)
    ).unwrap_or(false)
}

fn add_evidence(finding: &mut Finding, report: &ReferenceReport) {
    let sites = report
        .sites
        .iter()
        .filter(|site| matches!(site.label, SiteLabel::Proven | SiteLabel::Likely));
    let examples: Vec<_> = report
        .tests
        .iter()
        .take(MAX_TEST_EXAMPLES)
        .filter_map(|test| {
            sites
                .clone()
                .find(|site| site.site.from_symbol_id == test.symbol_id)
        })
        .collect();
    let other_sites = sites.filter(|site| !examples.contains(site));
    for site in examples.iter().copied().chain(other_sites) {
        if finding.evidence.len() >= MAX_EVIDENCE {
            finding
                .coverage
                .push("Only a sample of indexed consumer sites is shown.".into());
            break;
        }
        let Some(line) = site.site.start_line else {
            continue;
        };
        let action = site.access.map(|access| access.as_str()).unwrap_or("use");
        finding.evidence.push(FindingEvidence {
            path: site.site.path.clone(),
            line,
            side: RevisionSide::Current,
            reason: format!(
                "{} {action} in {} ({})",
                site.label.as_str(),
                site.site.from_symbol_name,
                site.basis
            ),
        });
    }
    if report.counts.unresolved > 0 {
        let count = report.counts.unresolved;
        let noun = if count == 1 { "site" } else { "sites" };
        finding.coverage.push(format!("{count} unresolved {noun}."));
    }
    if let Some(gap) = &report.coverage_gap {
        finding.coverage.push(format!(
            "Missing reference facts for {}.",
            gap.languages.join(", ")
        ));
    }
    if !report.cannot_see.is_empty() {
        finding.coverage.push(format!(
            "Not visible to the index: {}.",
            report.cannot_see.join(", ")
        ));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Marker {
    key: String,
    carrier: Option<String>,
}

type Markers = BTreeMap<Marker, String>;
type FileMarkers = HashMap<String, Markers>;

fn file_markers(conn: &Connection, path: &str) -> Result<Option<FileMarkers>, QueryError> {
    let mut stmt = conn.prepare(
        "SELECT s.symbol_id, a.annotation_key, NULLIF(a.carrier,''), a.annotation
         FROM symbols s JOIN symbol_annotations a ON a.symbol_id = s.symbol_id
         WHERE s.path IN (?1, ?2) LIMIT ?3",
    )?;
    let mut rows = stmt.query(params![
        path,
        path.replace('/', "\\"),
        MAX_FILE_MARKERS as i64 + 1
    ])?;
    let mut markers = FileMarkers::new();
    for count in 0.. {
        let Some(row) = rows.next()? else { break };
        if count == MAX_FILE_MARKERS {
            return Ok(None);
        }
        let marker = Marker {
            key: row.get(1)?,
            carrier: row.get(2)?,
        };
        markers
            .entry(row.get(0)?)
            .or_default()
            .insert(marker, row.get(3)?);
    }
    Ok(Some(markers))
}

fn marker_name(marker: &Marker, name: &str, language: &str) -> Option<String> {
    let identifier = |s: &str| {
        !s.is_empty()
            && s.len() <= 96
            && s.chars()
                .all(|ch| ch.is_alphanumeric() || "_.$:-".contains(ch))
    };
    let name = if identifier(name) {
        name
    } else if identifier(&marker.key) {
        &marker.key
    } else {
        return None;
    };
    Some(match marker.carrier.as_deref() {
        Some(carrier) if identifier(carrier) => format!("{carrier}({name})"),
        Some(_) => return None,
        None => match language {
            "csharp" | "razor" => format!("[{name}]"),
            "python" | "java" | "typescript" | "javascript" | "kotlin" | "swift" => {
                format!("@{name}")
            }
            "rust" => format!("#[{name}]"),
            _ => name.to_owned(),
        },
    })
}

impl Marker {
    fn routing_name(&self) -> bool {
        let last = self.key.rsplit('.').next().unwrap_or_default();
        matches!(
            last.to_ascii_lowercase().as_str(),
            "route"
                | "api_route"
                | "requestmapping"
                | "get"
                | "post"
                | "put"
                | "delete"
                | "patch"
                | "options"
                | "head"
                | "getmapping"
                | "postmapping"
                | "putmapping"
                | "deletemapping"
                | "patchmapping"
                | "httpget"
                | "httppost"
                | "httpput"
                | "httpdelete"
                | "httppatch"
                | "httpoptions"
                | "httphead"
        )
    }
}

fn registers_route(conn: &Connection, symbol: &Symbol) -> Result<bool, QueryError> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM structural_facts WHERE containing_symbol_id=?1
            AND json_extract(metadata_json, '$.verb') IS NOT NULL
            AND json_extract(metadata_json, '$.route_template') IS NOT NULL)",
        [&symbol.symbol_id],
        |row| row.get(0),
    )?)
}

fn contract_marker(language: &str, marker: &Marker) -> bool {
    if marker.carrier.is_some() {
        return false;
    }
    let key = marker.key.as_str();
    match language {
        "csharp" | "razor" | "vbnet" | "fsharp" => matches!(
            key,
            "parameter"
                | "cascadingparameter"
                | "supplyparameterfromquery"
                | "inject"
                | "pure"
                | "required"
                | "authorize"
                | "allowanonymous"
                | "jsonignore"
                | "jsonpropertyname"
                | "datamember"
                | "fact"
                | "theory"
                | "test"
                | "testmethod"
                | "testcase"
        ),
        "python" => matches!(
            key,
            "staticmethod"
                | "classmethod"
                | "property"
                | "abstractmethod"
                | "abc.abstractmethod"
                | "dataclass"
                | "dataclasses.dataclass"
                | "pytest.fixture"
                | "pytest.mark.parametrize"
                | "functools.cached_property"
                | "cached_property"
                | "login_required"
        ),
        "java" | "kotlin" | "scala" => matches!(
            key.to_ascii_lowercase().as_str(),
            "test"
                | "parameterizedtest"
                | "transactional"
                | "inject"
                | "autowired"
                | "jsonignore"
                | "jsonproperty"
                | "nonnull"
                | "notnull"
                | "nullable"
                | "override"
        ),
        "typescript" | "javascript" | "tsx" | "jsx" => matches!(
            key.to_ascii_lowercase().as_str(),
            "input" | "output" | "injectable" | "component" | "inject"
        ),
        "rust" => matches!(key, "test" | "must_use" | "no_mangle" | "repr" | "serde"),
        "go" => matches!(key, "json" | "xml" | "yaml" | "validate"),
        _ => false,
    }
}

fn unique_rows(rows: &[Row]) -> HashMap<super::Key, Option<&Row>> {
    let mut result = HashMap::new();
    for row in rows {
        result
            .entry(row.key())
            .and_modify(|unique| *unique = None)
            .or_insert(Some(row));
    }
    result
}

fn subject(rows: &[Row], row: &Row) -> String {
    if row.parents.len() > 1
        && rows.iter().any(|other| {
            other.symbol.name == row.symbol.name
                && other.parents != row.parents
                && other.parents.last() == row.parents.last()
        })
    {
        return format!("{}.{}", row.parents.join("."), row.symbol.name);
    }
    row.display()
}

fn declaration_line(conn: &Connection, symbol: &Symbol) -> usize {
    if symbol.language == "python"
        && let Some((_, line)) = crate::queries::decorated_start(conn, symbol)
    {
        return line;
    }
    symbol.start_line
}

fn marker_changes<'a>(
    detector: &Detector<'_>,
    file: &'a ComparedFile,
    out: &mut Vec<Candidate<'a>>,
    history: Option<&mut conventions::History<'a>>,
    pass: &Advisories<'_, '_>,
    cuts: &mut Vec<String>,
) -> Result<(), QueryError> {
    let path = &file.changed.path;
    let Some(base_path) = file.changed.base_path.as_ref() else {
        return Ok(());
    };
    let Some(before) = file_markers(&detector.base.conn, path)? else {
        cuts.push(format!(
            "Over {MAX_FILE_MARKERS} base annotations in {base_path}. Marker checks skipped."
        ));
        return Ok(());
    };
    if before.is_empty() {
        return Ok(());
    }
    let Some(after) = file_markers(detector.conn, path)? else {
        cuts.push(format!(
            "Over {MAX_FILE_MARKERS} current annotations in {path}. Marker checks skipped."
        ));
        return Ok(());
    };
    let old_rows = unique_rows(&file.before);
    let new_rows = unique_rows(&file.after);
    if let Some(history) = history {
        history.compare(
            file,
            conventions::Sides {
                old: &old_rows,
                new: &new_rows,
                before: &before,
                after: &after,
            },
            pass.budget,
            pass.slots,
        );
    }
    for old in &file.before {
        if pass.budget.spent() {
            cuts.push(pass.budget.cut("all markers were compared"));
            break;
        }
        let Some(was) = before.get(&old.symbol.symbol_id) else {
            continue;
        };
        let key = old.key();
        let Some(current) = new_rows.get(&key) else {
            continue;
        };
        let (Some(Some(_)), Some(new)) = (old_rows.get(&key), current) else {
            if !cuts
                .iter()
                .any(|cut| cut.contains("ambiguous marker") && cut.contains(path))
            {
                cuts.push(format!(
                    "Skipped ambiguous marker owners or overloads in {path}."
                ));
            }
            continue;
        };
        if old.symbol.language != new.symbol.language {
            continue;
        }
        let now = after.get(&new.symbol.symbol_id);
        let mut losses = Vec::new();
        let mut conventions = None;
        let mut shared = None;
        let mut coverage = Vec::new();
        for (marker, name) in was {
            if now.is_some_and(|current| current.contains_key(marker)) {
                continue;
            }
            if marker.routing_name() && registers_route(&detector.base.conn, &old.symbol)? {
                continue;
            }
            if !contract_marker(&old.symbol.language, marker) {
                if conventions.is_none() {
                    conventions = Some(find_sibling_conventions(&detector.base.conn, &old.symbol)?);
                }
                let Some(peer) = conventions.as_ref().and_then(|peers| {
                    peers
                        .iter()
                        .find(|peer| peer.annotation == *name && peer.carrier == marker.carrier)
                }) else {
                    continue;
                };
                shared = Some((peer.siblings_with, peer.siblings));
            }
            if losses.len() == MAX_EVIDENCE {
                coverage.push(format!(
                    "Only the first {MAX_EVIDENCE} lost markers are shown."
                ));
                break;
            }
            if let Some(display) = marker_name(marker, name, &old.symbol.language) {
                losses.push(display);
            }
        }
        if losses.is_empty() {
            continue;
        }
        out.push(Candidate {
            finding: Finding {
                kind: FindingKind::MarkerRemoved,
                disposition: FindingDisposition::Observed,
                subject: subject(&file.after, new),
                before: Some(losses.join(", ")),
                after: None,
                path: base_path.clone(),
                line: declaration_line(&detector.base.conn, &old.symbol),
                side: RevisionSide::Base,
                evidence: vec![FindingEvidence {
                    path: path.clone(),
                    line: new.symbol.start_line,
                    side: RevisionSide::Current,
                    reason: match shared {
                        Some((count,total)) => format!("The declaration remains. {count} of {total} siblings carried the marker at the base."),
                        None => "The declaration remains without the base marker.".into(),
                    },
                }],
                tests: Vec::new(),
                coverage,
            },
            target: &new.symbol,
        });
        if out.len() > pass.slots {
            break;
        }
    }
    Ok(())
}
