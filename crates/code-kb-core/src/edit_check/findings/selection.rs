//! Resolve each additional test target once per explicit check.
use super::{
    Advisories, CallingTest, ComparedFile, Finding, FindingDisposition, FoundTests,
    MAX_TEST_EXAMPLES, ReferenceReport, SiteLabel, Symbol, WalkedTests, reference_report_for_edit,
    unchecked_site_count,
};
use crate::edit_check::{MAX_TESTS, TYPE_KINDS};
use crate::queries::get_symbol_by_id;
use crate::test_commands::CommandFinder;
use rusqlite::{Connection, params};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Selection {
    cache: HashMap<String, Related>,
}

#[derive(Default)]
struct Related {
    tests: Vec<CallingTest>,
    limits: Vec<String>,
    walk: WalkedTests,
}

#[derive(Clone, Copy)]
enum Link {
    Owner,
    Registration,
}

impl Selection {
    pub(super) fn registration(
        &mut self,
        pass: &Advisories<'_, '_>,
        files: &[&ComparedFile],
        base_id: Option<&str>,
        finding: &mut Finding,
        found: &mut FoundTests,
    ) {
        let Some(id) = base_id else { return };
        let Some(target) = surviving_callable(files, id) else {
            finding
                .coverage
                .push("The registration callable could not be paired uniquely.".into());
            return;
        };
        if pass.parameter_changes.contains(&target.symbol_id) {
            found.failures.push(
                "the handler also changed parameters and framework-dispatched clients may be missing".into(),
            );
        }
        let extra = self.related(pass, &target.symbol_id, Link::Registration);
        finish(
            finding,
            found,
            Vec::new(),
            WalkedTests::default(),
            Some(extra),
        );
    }

    pub(super) fn member(
        &mut self,
        pass: &Advisories<'_, '_>,
        target: &Symbol,
        finding: &mut Finding,
        found: &mut FoundTests,
        report: ReferenceReport,
    ) {
        let mut walk = walk(pass, &report);
        let mut direct = report.tests;
        for test in &mut direct {
            test.reason = Some(if test.name_only {
                format!("possible use of {} by name only", finding.subject)
            } else {
                format!("direct call or use of {}", finding.subject)
            });
        }
        for test in &mut walk.tests {
            let limit = if test.name_only {
                " (possible name-only link)"
            } else {
                ""
            };
            test.reason = Some(format!(
                "reaches {} through a caller{limit}",
                finding.subject
            ));
        }
        direct.append(&mut walk.tests);
        #[cfg(test)]
        record(&target.symbol_id, &direct);
        scope(pass, &mut direct);
        let extra = target
            .parent_symbol_id
            .as_deref()
            .map(|id| self.related(pass, id, Link::Owner));
        finish(finding, found, direct, walk, extra);
    }

    fn related(&mut self, pass: &Advisories<'_, '_>, id: &str, link: Link) -> &Related {
        let full = self.cache.len() >= pass.slots;
        self.cache.entry(id.to_owned()).or_insert_with(|| {
            if full || pass.budget.spent() {
                return Related::limited("The test lookup budget was exhausted.");
            }
            let Ok(Some(target)) = get_symbol_by_id(pass.lister.conn, id) else {
                return Related::limited("The test target was unavailable.");
            };
            if matches!(link, Link::Owner) && !TYPE_KINDS.contains(&target.kind.as_str()) {
                return Related::default();
            }
            if pass.stale.contains(&target.path) {
                return Related::limited("The related test target is stale.");
            }
            Related::load(pass, &target, link)
        })
    }
}

fn surviving_callable<'a>(files: &[&'a ComparedFile], id: &str) -> Option<&'a Symbol> {
    for file in files {
        let Some(old) = file.before.iter().find(|row| row.symbol.symbol_id == id) else {
            continue;
        };
        let key = old.key();
        if file.before.iter().filter(|r| r.key() == key).count() != 1 {
            return None;
        }
        let mut paired = file.after.iter().filter(|r| r.key() == key);
        let new = paired.next()?;
        return (paired.next().is_none() && old.symbol.language == new.symbol.language)
            .then_some(&new.symbol);
    }
    None
}

impl Related {
    fn limited(reason: &str) -> Self {
        Self {
            limits: vec![reason.into()],
            ..Self::default()
        }
    }

    fn load(pass: &Advisories<'_, '_>, target: &Symbol, link: Link) -> Self {
        let Ok(mut report) =
            reference_report_for_edit(pass.lister.conn, pass.lister.root, target, None)
        else {
            return Self::limited("The related reference lookup failed.");
        };
        let mut limits = Vec::new();
        let missing = unchecked_site_count(&report);
        if missing > 0 || report.coverage_gap.is_some() || report.counts.unresolved > 0 {
            limits.push(format!(
                "Incomplete references for {} ({} unchecked, {} unresolved).",
                target.name, missing, report.counts.unresolved
            ));
        }
        let mut walk = walk(pass, &report);
        if walk.seeds_cut.is_some()
            || walk.ceiling
            || walk.stopped_at_depth
            || walk.failure.is_some()
        {
            limits.push(format!(
                "The caller walk for {} was incomplete.",
                target.name
            ));
        }
        let mut tests = std::mem::take(&mut report.tests);
        let direct_count = tests.len();
        tests.append(&mut walk.tests);
        let mut inspect = HashSet::new();
        for (i, test) in tests.iter_mut().enumerate() {
            let how = if test.name_only {
                "by name only"
            } else if i >= direct_count {
                "through a caller"
            } else {
                "directly"
            };
            let subject = match link {
                Link::Owner => "declaring type",
                Link::Registration => "registration callable",
            };
            test.reason = Some(format!("references {subject} {} {how}", target.name));
            if matches!(link, Link::Owner)
                && i < direct_count.min(MAX_TESTS)
                && !test.name_only
                && !pass.budget.spent()
                && inspects_members(pass.lister.conn, &report, test)
            {
                inspect.insert(test.symbol_id.clone());
            }
        }
        #[cfg(test)]
        record(&target.symbol_id, &tests);
        tests.sort_by_key(|t| (t.name_only, !inspect.contains(&t.symbol_id)));
        deduplicate(&mut tests);
        if tests.len() > MAX_TESTS {
            limits.push(format!(
                "Kept {MAX_TESTS} of {} tests linked through {}.",
                tests.len(),
                target.name
            ));
            tests.truncate(MAX_TESTS);
        }
        scope(pass, &mut tests);
        Self {
            tests,
            limits,
            walk,
        }
    }
}

fn inspects_members(conn: &Connection, report: &ReferenceReport, test: &CallingTest) -> bool {
    let Some(line) = report
        .sites
        .iter()
        .find(|site| site.site.from_symbol_id == test.symbol_id && site.label == SiteLabel::Proven)
        .and_then(|site| site.site.start_line)
    else {
        return false;
    };
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM identifiers WHERE containing_symbol_id = ?1
         AND start_line = ?2 AND kind = 'call' AND name IN
         ('vars','getmembers','getDeclaredFields','getDeclaredMethods',
          'GetProperties','GetMethods','GetMembers','getOwnPropertyNames','getOwnPropertyDescriptors'))",
        params![test.symbol_id, line as i64], |row| row.get(0)
    ).unwrap_or(false)
}

fn walk(pass: &Advisories<'_, '_>, report: &ReferenceReport) -> WalkedTests {
    let reason = if pass.budget.spent() {
        "time ran out".to_owned()
    } else {
        match pass.lister.walked_tests(report) {
            Ok(mut found) => {
                if report.sites.iter().any(|site| {
                    site.label == SiteLabel::Likely && site.basis.starts_with("name only")
                }) {
                    for test in &mut found.tests {
                        test.name_only = true;
                    }
                }
                return found;
            }
            Err(error) => error.to_string(),
        }
    };
    WalkedTests {
        failure: Some(format!(
            "could not walk callers of {}: {reason}",
            report.target.display_name
        )),
        ..Default::default()
    }
}

fn scope(pass: &Advisories<'_, '_>, tests: &mut [CallingTest]) {
    let mut finder = CommandFinder::new(pass.lister.root);
    for test in tests {
        test.command = test
            .command
            .take()
            .and_then(|command| finder.scoped_test(&test.path, command));
    }
}

fn deduplicate(tests: &mut Vec<CallingTest>) {
    let mut places = HashSet::new();
    let mut commands = HashSet::new();
    tests.retain(|t| {
        places.insert((t.path.clone(), t.line, t.symbol_id.clone()))
            && t.command
                .as_ref()
                .is_none_or(|cmd| commands.insert(cmd.clone()))
    });
}

fn finish(
    finding: &mut Finding,
    found: &mut FoundTests,
    mut tests: Vec<CallingTest>,
    walk: WalkedTests,
    extra: Option<&Related>,
) {
    let review = finding.disposition == FindingDisposition::Review;
    if let Some(related) = extra {
        tests.extend_from_slice(&related.tests);
        finding.coverage.extend_from_slice(&related.limits);
        if review {
            found.failures.extend_from_slice(&related.limits);
            found.add_walked(related.walk.clone());
        }
    }
    tests.sort_by_key(|t| t.name_only);
    deduplicate(&mut tests);
    finding
        .tests
        .extend(tests.iter().take(MAX_TEST_EXAMPLES).cloned());
    if tests.len() > MAX_TEST_EXAMPLES {
        finding.coverage.push(format!(
            "Showing {MAX_TEST_EXAMPLES} of {} related tests here.",
            tests.len()
        ));
    }
    if tests.is_empty() {
        const MISSING: &str = "some findings have no test linked by indexed references";
        if review && !found.failures.iter().any(|reason| reason == MISSING) {
            found.failures.push(MISSING.into());
        }
        finding
            .coverage
            .push("Framework dispatch and unindexed tests may be missing.".into());
    }
    if review {
        found.add_change(Vec::new(), tests, WalkedTests::default(), walk);
    }
}

#[cfg(test)]
thread_local! {
    static TRACE: std::cell::RefCell<Vec<(String, Vec<CallingTest>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn record(id: &str, tests: &[CallingTest]) {
    TRACE.with_borrow_mut(|rows| {
        if rows.len() < 60 {
            rows.push((
                id.to_owned(),
                tests.iter().take(MAX_TESTS).cloned().collect(),
            ));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Workspace, open_read_only, safe_tempdir, scan_workspace, verify_edit_op};
    use std::{fs, process::Command};

    #[test]
    fn development_trace_distinguishes_retrieval_from_ranking_on_a_shared_type() {
        let temp = safe_tempdir();
        let root = temp.path();
        let source = root.join("items.py");
        let code = "class Items:\n    @classmethod\n    def total(self): return 2\n";
        fs::write(&source, code).unwrap();
        fs::write(root.join("test_items.py"), "from items import Items\n\ndef test_first(): assert Items()\ndef test_second(): assert Items()\ndef test_third(): assert Items()\ndef test_members(): assert vars(Items)\n").unwrap();
        for args in [
            vec!["init", "-q"],
            vec!["add", "."],
            vec!["commit", "-qm", "base"],
        ] {
            assert!(
                Command::new("git")
                    .current_dir(root)
                    .args([
                        "-c",
                        "user.name=Test",
                        "-c",
                        "user.email=test@example.invalid",
                        "-c",
                        "commit.gpgsign=false"
                    ])
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let workspace = Workspace::new(root.to_owned());
        let db = root.join(".code-kb/artifact.db");
        scan_workspace(&workspace, &db, true).unwrap();
        fs::write(&source, code.replace("@classmethod", "@staticmethod")).unwrap();
        let conn = open_read_only(&db).unwrap();
        let report = verify_edit_op(&workspace, &db, &conn, None).unwrap();
        let retrieved = TRACE.take();
        assert!(retrieved.iter().any(|(_, tests)| {
            tests.iter().position(|test| test.name == "test_members") == Some(3)
        }));
        assert_eq!(report.findings[0].tests[0].name, "test_members");
    }
}
