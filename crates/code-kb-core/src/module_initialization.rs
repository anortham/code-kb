use std::{collections::HashSet, path::Path, time::Instant};

use rusqlite::{Connection, params};

use crate::{
    models::{ReferenceReport, SiteLabel, Symbol, TestTarget},
    queries::{self, QueryError},
    reference_report::{reference_report_for_impact_within, unchecked_site_count},
};

pub(crate) const CONSTRUCTOR_LIMIT: usize = 12;
const SITE_LIMIT: usize = 256;
const INITIALIZER_LIMIT: usize = 24;

#[derive(Debug, Default)]
pub(crate) struct ModuleInitializerTests {
    pub tests: Vec<TestTarget>,
    pub truncated: bool,
    pub unchecked_sites: usize,
    pub failed_reports: usize,
}

impl ModuleInitializerTests {
    fn report(
        &mut self,
        conn: &Connection,
        root: &Path,
        target: &Symbol,
        deadline: Instant,
    ) -> Option<ReferenceReport> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.truncated = true;
            return None;
        }
        match reference_report_for_impact_within(conn, root, target, left) {
            Ok(report) => {
                self.unchecked_sites += unchecked_site_count(&report);
                Some(report)
            }
            Err(_) => {
                self.failed_reports += 1;
                None
            }
        }
    }
}

pub(crate) fn tests_from_python_module_initializers(
    conn: &Connection,
    root: &Path,
    constructors: &[String],
    deadline: Instant,
) -> Result<ModuleInitializerTests, QueryError> {
    let mut result = ModuleInitializerTests::default();
    let mut seen = HashSet::new();
    let mut remaining = INITIALIZER_LIMIT;
    let mut candidates = conn.prepare(PYTHON_INITIALIZERS)?;
    for id in constructors {
        let Some(constructor) = queries::get_symbol_by_id(conn, id)? else {
            continue;
        };
        if constructor.language != "python"
            || constructor.kind != "constructor"
            || constructor.name != "__init__"
        {
            continue;
        }
        let Some(owner_id) = constructor.parent_symbol_id.as_deref() else {
            continue;
        };
        let Some(owner) = queries::get_symbol_by_id(conn, owner_id)? else {
            continue;
        };
        let Some(report) = result.report(conn, root, &owner, deadline) else {
            continue;
        };
        let mut calls = report.sites.iter().filter(|s| {
            s.label == SiteLabel::Proven
                && matches!(s.site.kind.as_str(), "calls" | "call" | "instantiates")
        });
        let ids: Vec<_> = calls
            .by_ref()
            .take(SITE_LIMIT)
            .map(|s| &s.site.from_symbol_id)
            .collect();
        result.truncated |= calls.next().is_some();
        let rows = candidates.query_map(
            params![serde_json::json!(ids).to_string(), remaining as i64 + 1],
            |row| row.get::<_, String>(0),
        )?;
        for id in rows {
            if remaining == 0 || Instant::now() >= deadline {
                result.truncated = true;
                return Ok(result);
            }
            remaining -= 1;
            let Some(initializer) = queries::get_symbol_by_id(conn, &id?)? else {
                continue;
            };
            let Some(uses) = result.report(conn, root, &initializer, deadline) else {
                continue;
            };
            for test in uses.tests.into_iter().filter(|t| !t.name_only) {
                if seen.insert((test.path.clone(), test.line)) {
                    result.tests.push(TestTarget {
                        name: test.name,
                        path: test.path,
                        line: test.line,
                        reason: format!(
                            "uses module initializer `{}` constructed through `{}`",
                            initializer.name, owner.name
                        ),
                    });
                }
                if result.tests.len() == queries::MAX_RESULT_LIMIT {
                    result.truncated = true;
                    return Ok(result);
                }
            }
        }
    }
    Ok(result)
}

const PYTHON_INITIALIZERS: &str = r"
SELECT DISTINCT v.symbol_id
FROM json_each(?1) AS site
JOIN symbols AS v ON v.symbol_id = site.value
WHERE v.language = 'python' AND v.kind = 'variable' AND v.parent_symbol_id IS NULL
  AND v.is_test = 0
  AND EXISTS (
      SELECT 1 FROM symbols AS i
      WHERE i.kind = 'import' AND i.language = 'python' AND i.name = v.name
        AND json_valid(i.metadata_json)
        AND substr('/' || replace(v.path, '\', '/'), -length(json_extract(i.metadata_json, '$.source')) - 4)
            = '/' || replace(json_extract(i.metadata_json, '$.source'), '.', '/') || '.py'
        AND EXISTS (
            SELECT 1 FROM symbols AS t JOIN identifiers AS read ON read.containing_symbol_id = t.symbol_id
            WHERE t.path = i.path AND t.is_test = 1 AND read.name = v.name AND read.kind = 'variable_ref'
        )
  )
ORDER BY v.path, v.start_line, v.symbol_id
LIMIT ?2";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Workspace, open_read_only, safe_tempdir, scan_workspace};
    use std::fs;

    #[test]
    fn a_test_reading_a_module_initialized_instance_reaches_its_constructor_callers() {
        let temp = safe_tempdir();
        let root = temp.path();
        for (path, source) in [
            ("src/cli.py", "class CliGroup:\n    pass\n"),
            (
                "src/app.py",
                "from src.cli import CliGroup\n\nclass App:\n    def __init__(self):\n        self.cli = CliGroup()\n",
            ),
            ("tests/test_apps/__init__.py", ""),
            (
                "tests/test_apps/app.py",
                "from src.app import App\n\napp = App()\n",
            ),
            (
                "tests/test_cli.py",
                "from test_apps.app import app\n\ndef test_cli_name():\n    assert app.cli\n",
            ),
        ] {
            let full = root.join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, source).unwrap();
        }
        let workspace = Workspace::new(root.to_path_buf());
        let db = root.join(".code-kb/artifact.db");
        scan_workspace(&workspace, &db, true).unwrap();
        let conn = open_read_only(&db).unwrap();
        let target = queries::get_symbol_by_name(&conn, "CliGroup", Some("src/cli.py"))
            .unwrap()
            .unwrap();
        let report = reference_report_for_impact_within(
            &conn,
            root,
            &target,
            std::time::Duration::from_secs(3),
        )
        .unwrap();

        let constructors: Vec<String> = report
            .sites
            .iter()
            .filter(|site| {
                site.label == SiteLabel::Proven
                    && matches!(site.site.kind.as_str(), "calls" | "call" | "instantiates")
            })
            .filter_map(|site| queries::get_symbol_by_id(&conn, &site.site.from_symbol_id).unwrap())
            .filter(|symbol| symbol.kind == "constructor")
            .map(|symbol| symbol.symbol_id)
            .collect();
        let tests = tests_from_python_module_initializers(
            &conn,
            root,
            &constructors,
            Instant::now() + std::time::Duration::from_secs(3),
        )
        .unwrap();

        assert!(
            tests.tests.iter().any(|test| test.name == "test_cli_name"),
            "{tests:#?}"
        );
        assert!(
            tests
                .tests
                .iter()
                .all(|test| test.reason.contains("module initializer"))
        );
    }
}
