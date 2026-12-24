use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct McpSession {
    child: Child,
    stdin: ChildStdin,
    reader: BufReader<ChildStdout>,
    telemetry: tempfile::TempDir,
}

impl McpSession {
    fn start(root: &Path) -> Self {
        let telemetry = code_kb_core::safe_tempdir();
        let mut child = Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env("GIT_CEILING_DIRECTORIES", root.parent().unwrap())
            .env_remove("CODE_KB_NO_TELEMETRY")
            .env("CODE_KB_TELEMETRY_DIR", telemetry.path())
            .arg("serve")
            .arg("--root")
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let reader = BufReader::new(child.stdout.take().unwrap());
        let mut session = Self {
            child,
            stdin,
            reader,
            telemetry,
        };
        let initialized = session.request(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "test-selection-test", "version": "1.0"}
            }),
        );
        assert_eq!(initialized["id"], 1);
        session
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let mut line = serde_json::to_string(&request).unwrap();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).unwrap();
        self.stdin.flush().unwrap();
        let mut response = String::new();
        self.reader.read_line(&mut response).unwrap();
        serde_json::from_str(&response).unwrap()
    }

    fn call(&mut self, root: &Path, name: &str, mut arguments: Value) -> Value {
        arguments["project_root"] = json!(root);
        self.request("tools/call", json!({"name": name, "arguments": arguments}))["result"].clone()
    }
}

impl Drop for McpSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Test Selection",
            "-c",
            "user.email=test-selection@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn write(root: &Path, path: &str, contents: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

fn changed_repo() -> tempfile::TempDir {
    let repo = code_kb_core::safe_tempdir();
    git(repo.path(), &["init", "-q"]);
    write(
        repo.path(),
        "pyproject.toml",
        "[project]\nname = 'selection'\nversion = '0.1.0'\n",
    );
    write(
        repo.path(),
        "unit.py",
        "def convert(value):\n    return value\n",
    );
    write(
        repo.path(),
        "tests/test_unit.py",
        "from unit import convert\n\ndef test_first():\n    assert convert(1)\n\ndef test_second():\n    assert convert(2)\n\ndef test_third():\n    assert convert(3)\n\ndef test_fourth():\n    assert convert(4)\n\nclass Helper:\n    def test_hidden_first(self):\n        assert convert(1)\n\n    def test_hidden_second(self):\n        assert convert(2)\n\n    def test_hidden_third(self):\n        assert convert(3)\n\n    def test_hidden_fourth(self):\n        assert convert(4)\n",
    );
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-qm", "base"]);
    write(
        repo.path(),
        "unit.py",
        "def convert(value):\n    return value + 1\n",
    );
    repo
}

fn clean_repo() -> tempfile::TempDir {
    let repo = code_kb_core::safe_tempdir();
    git(repo.path(), &["init", "-q"]);
    write(
        repo.path(),
        "pyproject.toml",
        "[project]\nname = 'selection'\nversion = '0.1.0'\n",
    );
    write(
        repo.path(),
        "unit.py",
        "def convert(value):\n    return value\n",
    );
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo
}

fn first_commit_repo() -> tempfile::TempDir {
    let repo = code_kb_core::safe_tempdir();
    git(repo.path(), &["init", "-q"]);
    write(
        repo.path(),
        "pyproject.toml",
        "[project]\nname = 'selection'\nversion = '0.1.0'\n",
    );
    write(
        repo.path(),
        "unit.py",
        "def convert(value):\n    return value + 1\n",
    );
    write(
        repo.path(),
        "tests/test_unit.py",
        "from unit import convert\n\ndef test_first():\n    assert convert(1)\n",
    );
    repo
}

fn cli(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_code-kb"))
        .env("GIT_CEILING_DIRECTORIES", root.parent().unwrap())
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}

fn cli_text(root: &Path, args: &[&str]) -> String {
    let output = cli(root, args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn result_text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap()
}

#[test]
fn diff_test_selection_records_query_and_reconcile_times() {
    let repo = clean_repo();
    let mut mcp = McpSession::start(repo.path());
    for tool in ["blast_radius", "impact"] {
        let result = mcp.call(repo.path(), tool, json!({"tests_only": true}));
        assert_ne!(result["isError"], true, "{result}");
    }
    let invalid = mcp.call(
        repo.path(),
        "blast_radius",
        json!({"tests_only": true, "depth": -1}),
    );
    assert_eq!(invalid["isError"], true, "{invalid}");

    let db = code_kb_core::Connection::open(mcp.telemetry.path().join("telemetry.db")).unwrap();
    let (calls, reconciles, queries): (i64, i64, i64) = db
        .query_row(
            "SELECT count(*), count(reconcile_ms), count(query_ms) FROM tool_telemetry
         WHERE tool IN ('blast_radius', 'impact')",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!((calls, reconciles, queries), (3, 3, 3));
}

#[test]
fn diff_test_selection_pages_each_list_and_matches_mcp_text() {
    let repo = changed_repo();
    let root = repo.path();
    let output = cli(root, &["--json", "blast-radius", "--tests-only"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["tests_found"], 4, "{report}");
    assert_eq!(report["without_command_found"], 4, "{report}");
    assert_eq!(report["tests"].as_array().unwrap().len(), 3, "{report}");
    assert_eq!(
        report["without_command"].as_array().unwrap().len(),
        3,
        "{report}"
    );
    let selected = &report["tests"][0];
    assert_eq!(selected["path"], "tests/test_unit.py");
    assert!(selected["line"].as_u64().is_some());
    assert!(selected["command"].as_str().unwrap().contains("test_"));
    assert!(selected["reason"].as_str().is_some());
    assert!(selected["changes"][0]["path"].as_str().is_some());
    assert_eq!(selected["changes"][0]["side"], "worktree");
    assert!(selected["evidence"][0]["change_index"].as_u64().is_some());
    assert!(selected["evidence"][0]["binding"].as_str().is_some());
    assert_eq!(report["without_command"][0]["command"], Value::Null);

    let text = cli_text(root, &["blast-radius", "--tests-only"]);
    assert_eq!(cli_text(root, &["impact", "--tests-only"]), text);
    assert!(text.contains("1 more after this page."), "{text}");
    let mut mcp = McpSession::start(root);
    let result = mcp.call(root, "blast_radius", json!({"tests_only": true}));
    assert_ne!(result["isError"], true, "{result}");
    assert_eq!(result_text(&result), text);
    let impact = mcp.call(root, "impact", json!({"tests_only": true}));
    assert_ne!(impact["isError"], true, "{impact}");
    assert_eq!(result_text(&impact), text);

    let page = cli(
        root,
        &[
            "--json",
            "blast-radius",
            "--tests-only",
            "--limit",
            "1",
            "--offset",
            "1",
        ],
    );
    assert!(page.status.success());
    let page: Value = serde_json::from_slice(&page.stdout).unwrap();
    assert_eq!(page["tests"].as_array().unwrap().len(), 1, "{page}");
    assert_eq!(
        page["without_command"].as_array().unwrap().len(),
        1,
        "{page}"
    );
    assert_eq!(page["tests_found"], 4, "{page}");
    assert_eq!(page["without_command_found"], 4, "{page}");
    let page_text = cli_text(
        root,
        &[
            "blast-radius",
            "--tests-only",
            "--limit",
            "1",
            "--offset",
            "1",
        ],
    );
    let mcp_page = mcp.call(
        root,
        "blast_radius",
        json!({"tests_only": true, "limit": 1, "offset": 1}),
    );
    assert_ne!(mcp_page["isError"], true, "{mcp_page}");
    assert_eq!(result_text(&mcp_page), page_text);

    let count = cli(
        root,
        &["--json", "blast-radius", "--tests-only", "--limit", "0"],
    );
    assert!(count.status.success());
    let count: Value = serde_json::from_slice(&count.stdout).unwrap();
    assert!(count["tests"].as_array().unwrap().is_empty(), "{count}");
    assert!(
        count["without_command"].as_array().unwrap().is_empty(),
        "{count}"
    );
    assert_eq!(count["tests_found"], 4, "{count}");
    assert_eq!(count["without_command_found"], 4, "{count}");
    let mcp_count = mcp.call(
        root,
        "blast_radius",
        json!({"tests_only": true, "limit": 0}),
    );
    assert_ne!(mcp_count["isError"], true, "{mcp_count}");
    assert!(
        result_text(&mcp_count)
            .contains("4 specific commands, 4 test locations without a command.")
    );

    let past = cli(
        root,
        &[
            "--json",
            "blast-radius",
            "--tests-only",
            "--limit",
            "1",
            "--offset",
            "20",
        ],
    );
    assert!(past.status.success());
    let past: Value = serde_json::from_slice(&past.stdout).unwrap();
    assert!(past["tests"].as_array().unwrap().is_empty(), "{past}");
    assert!(
        past["without_command"].as_array().unwrap().is_empty(),
        "{past}"
    );
    assert_eq!(past["tests_found"], 4, "{past}");
    assert_eq!(past["without_command_found"], 4, "{past}");
}

#[test]
fn diff_test_selection_rejects_conflicts_and_invalid_mcp_types() {
    let repo = changed_repo();
    let root = repo.path();
    for args in [
        vec!["blast-radius", "convert", "--tests-only"],
        vec!["blast-radius", "--symbol-id", "id", "--tests-only"],
        vec!["blast-radius", "--file", "unit.py", "--tests-only"],
        vec!["blast-radius", "--file-path", "unit.py", "--tests-only"],
        vec!["blast-radius", "--path", "unit.py", "--tests-only"],
        vec!["blast-radius", "--include-low-signal", "--tests-only"],
    ] {
        assert!(!cli(root, &args).status.success(), "{args:?}");
    }
    assert!(
        !cli(root, &["blast-radius", "--tests-only", "--limit", "201"])
            .status
            .success()
    );
    let overflow = usize::MAX.to_string();
    assert!(
        !cli(
            root,
            &[
                "blast-radius",
                "--tests-only",
                "--limit",
                "1",
                "--offset",
                &overflow,
            ],
        )
        .status
        .success()
    );

    let mut mcp = McpSession::start(root);
    for (tool, key, value) in [
        ("blast_radius", "symbol", json!("convert")),
        ("blast_radius", "symbol_name", json!("convert")),
        ("blast_radius", "name", json!("convert")),
        ("blast_radius", "target", json!("convert")),
        ("blast_radius", "symbol_id", json!("id")),
        ("blast_radius", "file", json!("unit.py")),
        ("blast_radius", "file_path", json!("unit.py")),
        ("blast_radius", "path", json!("unit.py")),
        ("impact", "include_low_signal", json!(true)),
    ] {
        let mut arguments = json!({"tests_only": true});
        arguments[key] = value;
        let result = mcp.call(root, tool, arguments);
        assert_eq!(result["isError"], true, "{tool} {key}: {result}");
    }

    for arguments in [
        json!({"tests_only": "true"}),
        json!({"tests_only": true, "depth": "2"}),
        json!({"tests_only": true, "depth": -1}),
        json!({"tests_only": true, "limit": 201}),
        json!({"tests_only": true, "offset": -1}),
        json!({"tests_only": true, "offset": 18446744073709551615_u64, "limit": 1}),
    ] {
        let result = mcp.call(root, "blast_radius", arguments);
        assert_eq!(result["isError"], true, "{result}");
    }

    let omitted = mcp.call(root, "blast_radius", json!({"symbol": "convert"}));
    let false_mode = mcp.call(
        root,
        "blast_radius",
        json!({"symbol": "convert", "tests_only": false}),
    );
    assert_eq!(result_text(&false_mode), result_text(&omitted));

    let specific = mcp.call(
        root,
        "blast_radius",
        json!({"tests_only": true, "depth": 2}),
    );
    let explicit_false_low_signal = mcp.call(
        root,
        "blast_radius",
        json!({"tests_only": true, "depth": 2, "include_low_signal": false}),
    );
    assert_eq!(
        result_text(&explicit_false_low_signal),
        result_text(&specific)
    );
}

#[test]
fn clean_and_pre_first_commit_diffs_keep_their_states() {
    let clean = clean_repo();
    let clean_report = cli(clean.path(), &["--json", "blast-radius", "--tests-only"]);
    assert!(clean_report.status.success());
    let clean_report: Value = serde_json::from_slice(&clean_report.stdout).unwrap();
    assert_eq!(clean_report["clean"], true, "{clean_report}");
    assert!(
        clean_report["broader_commands"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let first_commit = first_commit_repo();
    let report = cli(
        first_commit.path(),
        &["--json", "blast-radius", "--tests-only"],
    );
    assert!(
        report.status.success(),
        "{}",
        String::from_utf8_lossy(&report.stderr)
    );
    let report: Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(report["clean"], false, "{report}");
    assert_eq!(report["tests_found"], 1, "{report}");
}

#[test]
fn diff_test_selection_schema_requires_project_root_and_exposes_tests_only() {
    let repo = changed_repo();
    let mut mcp = McpSession::start(repo.path());
    let listed = mcp.request("tools/list", json!({}))["result"]["tools"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(listed.len(), 7);
    let blast = listed
        .iter()
        .find(|tool| tool["name"] == "blast_radius")
        .unwrap();
    assert_eq!(
        blast["inputSchema"]["properties"]["tests_only"]["type"],
        "boolean"
    );
    assert!(
        blast["inputSchema"]["required"]
            .as_array()
            .unwrap()
            .iter()
            .any(|required| required == "project_root")
    );
    let selected = mcp.call(
        repo.path(),
        "blast_radius",
        json!({"tests_only": true, "max_depth": 0, "limit": 1}),
    );
    let default_depth = mcp.call(
        repo.path(),
        "blast_radius",
        json!({"tests_only": true, "depth": 2, "limit": 1}),
    );
    assert_eq!(result_text(&selected), result_text(&default_depth));
}

#[test]
fn a_project_without_git_has_a_diff_error_on_both_surfaces() {
    let temp = code_kb_core::safe_tempdir();
    let root = temp.path();
    write(root, "pyproject.toml", "[project]\nname = 'checkout'\n");
    let result = cli(root, &["impact", "--tests-only"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("not a git repository"));
    let mut server = McpSession::start(root);
    let result = server.call(root, "blast_radius", json!({"tests_only":true}));
    assert_eq!(result["isError"], true, "{result}");
    assert!(result_text(&result).contains("not a git repository"));
}

mod cross_runner_cli_tests {
    use super::{cli, git, write};
    use serde_json::{Value, json};
    use std::path::Path;
    use tempfile::TempDir;

    struct RunnerCase {
        name: &'static str,
        files: Vec<(&'static str, String)>,
        changed_path: &'static str,
        changed_source: String,
        test_name: &'static str,
        test_path: &'static str,
        command_parts: &'static [&'static str],
        decoy_name: &'static str,
        without_name: Option<&'static str>,
        without_binding: Option<&'static str>,
        broad_command: Option<&'static str>,
    }

    fn changed_repo(case: &RunnerCase) -> TempDir {
        let repo = code_kb_core::safe_tempdir();
        git(repo.path(), &["init", "-q"]);
        for (path, contents) in &case.files {
            write(repo.path(), path, contents);
        }
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "-qm", "base"]);
        write(repo.path(), case.changed_path, &case.changed_source);
        repo
    }

    fn changed_body(source: &str) -> String {
        source.replace("value + 41", "value + 42")
    }

    fn report(root: &Path) -> Value {
        let output = cli(root, &["--json", "blast-radius", "--tests-only"]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn runner_cases() -> Vec<RunnerCase> {
        let python = include_str!("../../../evals/languages/tests/python/sample.py").to_string();
        let rust = include_str!("../../../evals/languages/tests/rust/sample.rs").to_string();
        let rust_inline = format!(
            "{}\n#[cfg(test)]\nmod selection_tests {{\n    use super::anchor_rust;\n\n    #[test]\n    fn anchor_rust_is_stable() {{\n        assert_eq!(anchor_rust(1), 43);\n    }}\n\n    #[test]\n    fn unrelated_test() {{\n        assert_eq!(2 + 2, 4);\n    }}\n}}\n",
            include_str!("../../../evals/languages/tests/rust/sample.rs")
        );
        let go = include_str!("../../../evals/languages/tests/go/sample.go").to_string();
        let javascript = format!(
            "{}\nmodule.exports = {{ anchor_javascript }};\n",
            include_str!("../../../evals/languages/tests/javascript/sample.js")
        );
        let java = format!(
            "package fixture;\n{}",
            include_str!("../../../evals/languages/tests/java/Sample.java")
        );
        let csharp = include_str!("../../../evals/languages/tests/csharp/Sample.cs").to_string();
        let scala = format!(
            "package demo\nobject Lib {{\n{}\n}}\n",
            include_str!("../../../evals/languages/tests/scala/sample.scala")
        );

        vec![
            RunnerCase {
                name: "pytest",
                files: vec![
                    (
                        "pyproject.toml",
                        "[project]\nname = 'runner-case'\nversion = '0.1.0'\n".into(),
                    ),
                    ("pytest.ini", "[pytest]\n".into()),
                    ("lib.py", python.clone()),
                    (
                        "tests/test_runner.py",
                        "from lib import anchor_python\n\ndef test_anchor_python():\n    assert anchor_python(1) == 43\n\ndef test_unrelated():\n    assert True\n"
                            .into(),
                    ),
                ],
                changed_path: "lib.py",
                changed_source: changed_body(&python),
                test_name: "test_anchor_python",
                test_path: "tests/test_runner.py",
                command_parts: &["pytest", "tests/test_runner.py::test_anchor_python"],
                decoy_name: "test_unrelated",
                without_name: None,
                without_binding: None,
                broad_command: None,
            },
            RunnerCase {
                name: "rust integration test name-only control",
                files: vec![
                    (
                        "Cargo.toml",
                        "[package]\nname = \"runner_case\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"
                            .into(),
                    ),
                    ("src/lib.rs", rust.clone()),
                    (
                        "tests/selection_test.rs",
                        "use runner_case::anchor_rust;\n\n#[test]\nfn anchor_rust_is_stable() {\n    assert_eq!(anchor_rust(1), 43);\n}\n\n#[test]\nfn unrelated_test() {\n    assert_eq!(2 + 2, 4);\n}\n"
                            .into(),
                    ),
                ],
                changed_path: "src/lib.rs",
                changed_source: changed_body(&rust),
                test_name: "anchor_rust_is_stable",
                test_path: "tests/selection_test.rs",
                command_parts: &[],
                decoy_name: "unrelated_test",
                without_name: Some("anchor_rust_is_stable"),
                without_binding: Some("name_only"),
                broad_command: None,
            },
            RunnerCase {
                name: "cargo test",
                files: vec![
                    (
                        "Cargo.toml",
                        "[package]\nname = \"runner_case\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"
                            .into(),
                    ),
                    ("src/lib.rs", rust_inline.clone()),
                ],
                changed_path: "src/lib.rs",
                changed_source: changed_body(&rust_inline),
                test_name: "anchor_rust_is_stable",
                test_path: "src/lib.rs",
                command_parts: &["cargo test -p runner_case", "anchor_rust_is_stable"],
                decoy_name: "unrelated_test",
                without_name: None,
                without_binding: None,
                broad_command: None,
            },
            RunnerCase {
                name: "go test",
                files: vec![
                    ("go.mod", "module example.com/conformance\n\ngo 1.22\n".into()),
                    ("calc.go", go.clone()),
                    (
                        "calc_test.go",
                        "package conformance\n\nimport \"testing\"\n\nfunc TestAnchorGo(t *testing.T) {\n    if AnchorGo(1) != 43 { t.Fatal(\"wrong result\") }\n}\n\nfunc TestUnrelated(t *testing.T) {}\n"
                            .into(),
                    ),
                ],
                changed_path: "calc.go",
                changed_source: changed_body(&go),
                test_name: "TestAnchorGo",
                test_path: "calc_test.go",
                command_parts: &["go test", "TestAnchorGo"],
                decoy_name: "TestUnrelated",
                without_name: None,
                without_binding: None,
                broad_command: None,
            },
            RunnerCase {
                name: "node test",
                files: vec![
                    (
                        "package.json",
                        r#"{"scripts":{"test":"node --test"}}"#.into(),
                    ),
                    ("src/calc.cjs", javascript.clone()),
                    (
                        "test/runner.test.cjs",
                        "const assert = require('node:assert/strict');\nconst test = require('node:test');\nconst { anchor_javascript } = require('../src/calc.cjs');\n\ntest('anchor javascript', () => {\n  assert.equal(anchor_javascript(1), 43);\n});\n\ntest('unrelated', () => {});\n"
                            .into(),
                    ),
                ],
                changed_path: "src/calc.cjs",
                changed_source: changed_body(&javascript),
                test_name: "anchor javascript",
                test_path: "test/runner.test.cjs",
                command_parts: &["node --test-name-pattern", "anchor javascript", "runner.test.cjs"],
                decoy_name: "unrelated",
                without_name: None,
                without_binding: None,
                broad_command: None,
            },
            RunnerCase {
                name: "gradle test",
                files: vec![
                    ("build.gradle", "plugins { id 'java' }\n".into()),
                    ("src/main/java/Sample.java", java.clone()),
                    (
                        "src/test/java/SampleTest.java",
                        "package fixture;\nimport org.junit.Test;\nimport static org.junit.Assert.assertEquals;\n\npublic class SampleTest {\n    @Test public void converts() { assertEquals(43, Sample.anchor_java(1)); }\n    @Test public void unrelated() {}\n}\n"
                            .into(),
                    ),
                ],
                changed_path: "src/main/java/Sample.java",
                changed_source: changed_body(&java),
                test_name: "converts",
                test_path: "src/test/java/SampleTest.java",
                command_parts: &["gradle test --tests 'SampleTest.converts'"],
                decoy_name: "unrelated",
                without_name: None,
                without_binding: None,
                broad_command: None,
            },
            RunnerCase {
                name: "dotnet test",
                files: vec![
                    (
                        "Sample.Tests.csproj",
                        "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net8.0</TargetFramework><IsTestProject>true</IsTestProject></PropertyGroup><ItemGroup><PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.8.0\" /><PackageReference Include=\"xunit\" Version=\"2.6.0\" /></ItemGroup></Project>\n"
                            .into(),
                    ),
                    ("Sample.cs", csharp.clone()),
                    (
                        "SampleTests.cs",
                        "using Xunit;\n\npublic class SampleTests {\n    [Fact] public void Converts() { Assert.Equal(43, Sample.AnchorCsharp(1)); }\n    [Fact] public void Unrelated() {}\n}\n"
                            .into(),
                    ),
                ],
                changed_path: "Sample.cs",
                changed_source: changed_body(&csharp),
                test_name: "Converts",
                test_path: "SampleTests.cs",
                command_parts: &["dotnet test Sample.Tests.csproj", "FullyQualifiedName~SampleTests.Converts"],
                decoy_name: "Unrelated",
                without_name: None,
                without_binding: None,
                broad_command: None,
            },
            RunnerCase {
                name: "maven test with a broad-only ScalaTest case",
                files: vec![
                    ("pom.xml", "<project></project>\n".into()),
                    ("src/main/scala/Sample.scala", scala.clone()),
                    (
                        "src/test/scala/SampleSuite.scala",
                        "package demo\nimport org.junit.Test\nimport org.scalatest.funsuite.AnyFunSuite\n\nclass LibJUnitTest {\n  @Test def addsTwo(): Unit = { assert(Lib.anchor_scala(1) == 43) }\n}\n\nclass LibSuite extends AnyFunSuite {\n  test(\"adds two\") { assert(Lib.anchor_scala(1) == 43) }\n  test(\"independent\") { assert(1 == 1) }\n}\n"
                            .into(),
                    ),
                ],
                changed_path: "src/main/scala/Sample.scala",
                changed_source: changed_body(&scala),
                test_name: "addsTwo",
                test_path: "src/test/scala/SampleSuite.scala",
                command_parts: &["mvn test -Dtest=demo.LibJUnitTest#addsTwo"],
                decoy_name: "independent",
                without_name: Some("adds two"),
                without_binding: None,
                broad_command: Some("mvn test"),
            },
        ]
    }

    #[test]
    fn tests_only_selects_specific_commands_across_runner_families() {
        for case in runner_cases() {
            let repo = changed_repo(&case);
            let report = report(repo.path());
            let specific = report["tests"].as_array().unwrap();
            let has_specific = !case.command_parts.is_empty();
            assert_eq!(
                specific.len(),
                usize::from(has_specific),
                "{}: {report}",
                case.name
            );
            assert_eq!(
                report["tests_found"],
                json!(usize::from(has_specific)),
                "{}: {report}",
                case.name
            );
            if has_specific {
                let test = &specific[0];
                assert_eq!(test["name"], case.test_name, "{}: {report}", case.name);
                assert_eq!(test["path"], case.test_path, "{}: {report}", case.name);
                let command = test["command"].as_str().unwrap();
                for part in case.command_parts {
                    assert!(
                        command.contains(part),
                        "{} expected {part:?} in {command:?}: {report}",
                        case.name
                    );
                }
            }

            let without = report["without_command"].as_array().unwrap();
            assert_eq!(
                without.len(),
                usize::from(case.without_name.is_some()),
                "{}: {report}",
                case.name
            );
            assert_eq!(
                report["without_command_found"],
                json!(usize::from(case.without_name.is_some())),
                "{}: {report}",
                case.name
            );
            if let Some(name) = case.without_name {
                assert_eq!(without[0]["name"], name, "{}: {report}", case.name);
                assert_eq!(
                    without[0]["command"],
                    Value::Null,
                    "{}: {report}",
                    case.name
                );
                assert_eq!(
                    without[0]["path"], case.test_path,
                    "{}: {report}",
                    case.name
                );
                if let Some(binding) = case.without_binding {
                    assert_eq!(
                        without[0]["evidence"][0]["binding"], binding,
                        "{}: {report}",
                        case.name
                    );
                }
                let broader = report["broader_commands"].as_array().unwrap();
                if let Some(command) = case.broad_command {
                    assert!(
                        broader.iter().any(|entry| {
                            entry["command"] == command
                                && entry["paths"].as_array().unwrap().iter().any(|path| {
                                    path.as_str() == Some(without[0]["path"].as_str().unwrap())
                                })
                        }),
                        "{}: {report}",
                        case.name
                    );
                } else {
                    assert!(broader.is_empty(), "{}: {report}", case.name);
                }
            } else {
                assert!(
                    report["broader_commands"].as_array().unwrap().is_empty(),
                    "{}: {report}",
                    case.name
                );
            }
            assert!(
                specific.iter().all(|row| row["name"] != case.decoy_name),
                "{}: {report}",
                case.name
            );
            assert!(
                without.iter().all(|row| row["name"] != case.decoy_name),
                "{}: {report}",
                case.name
            );
        }
    }
}

#[test]
fn a_rename_alone_never_proves_a_changed_member() {
    let repo = changed_repo();
    let root = repo.path();
    git(root, &["add", "unit.py"]);
    git(root, &["commit", "-qm", "body"]);
    git(root, &["mv", "unit.py", "renamed with space.py"]);
    let output = cli_text(root, &["blast-radius", "--tests-only", "--json"]);
    let report: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(report["clean"], false, "{report}");
    assert_eq!(report["tests_found"], 0, "{report}");
    assert!(!report["limits"].as_array().unwrap().is_empty(), "{report}");
    assert!(
        report["without_command"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["changes"].as_array().unwrap().is_empty())
    );
}

#[test]
fn runtime_import_with_a_stub_has_the_same_command_in_cli_and_mcp() {
    let repo = code_kb_core::safe_tempdir();
    let root = repo.path();
    git(root, &["init", "-q"]);
    write(root, "pkg/__init__.py", "");
    write(root, "pkg/unit.py", "def convert(n):\n    return n\n");
    write(root, "pkg/unit.pyi", "def convert(n: int) -> int: ...\n");
    write(root, "pytest.ini", "[pytest]\n");
    write(
        root,
        "test_unit.py",
        "from pkg.unit import convert\ndef test_unit():\n    assert convert(1)==1\n",
    );
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    write(root, "pkg/unit.py", "def convert(n):\n    return n + 1\n");
    let text = cli_text(root, &["blast-radius", "--tests-only"]);
    assert!(text.contains("pytest test_unit.py::test_unit"), "{text}");
    let mut mcp = McpSession::start(root);
    let result = mcp.call(root, "blast_radius", json!({"tests_only":true}));
    assert_eq!(result_text(&result), text);
}
