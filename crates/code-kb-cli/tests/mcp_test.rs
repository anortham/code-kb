use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
#[allow(dead_code)]
mod verification;
use verification::marker_removal_repo;

#[test]
fn receiver_reference_labels_match_the_mcp_contract() {
    let repo = code_kb_core::safe_tempdir();
    let root = repo.path();
    for (path, source) in [
        (
            "pyproject.toml",
            "[project]\nname = 'receivers'\nversion = '0.1.0'\n",
        ),
        (
            "runners.py",
            "class Runner:\n    def invoke(self):\n        pass\n\nclass Shell:\n    def invoke(self):\n        pass\n",
        ),
        (
            "client.py",
            "from runners import Runner, Shell\n\ndef supported():\n    receiver = Runner()\n    return receiver.invoke\n\ndef wrong():\n    receiver = Shell()\n    return receiver.invoke\n\ndef unknown(receiver):\n    return receiver.invoke\n",
        ),
    ] {
        std::fs::write(root.join(path), source).unwrap();
    }
    let mut session = McpSession::start(serve_command(root));
    let result = session.call(
        "find_references",
        json!({"project_root": root, "symbol_name": "Runner.invoke"}),
    );
    assert_ne!(result["isError"], true, "{result}");
    let text = result_text(&result);
    assert!(
        text.contains(
            "Proven (1):\n- `supported` [client.py:5] (kind: member_access; builds the class)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "Unresolved (1):\n- `unknown` [client.py:12] (kind: member_access; 2 definitions)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "Excluded (1):\n- `wrong` [client.py:9] (kind: member_access; resolves to `Shell.invoke` (runners.py:6))\n"
        ),
        "{text}"
    );
}

fn three_caller_repo() -> tempfile::TempDir {
    let repo = code_kb_core::safe_tempdir();
    let root = repo.path();
    for (path, source) in [
        (
            "pyproject.toml",
            "[project]\nname = 'three'\nversion = '0.1.0'\n",
        ),
        ("util.py", "def helper():\n    return 1\n"),
        (
            "app.py",
            "from util import helper\n\n\ndef a():\n    return helper()\n\n\ndef b():\n    return helper()\n\n\ndef c():\n    return helper()  # helper again\n",
        ),
        ("notes.md", "The helper function is documented here.\n"),
    ] {
        std::fs::write(root.join(path), source).unwrap();
    }
    repo
}

fn cli_stdout(root: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_code-kb"))
        .env(
            "CODE_KB_TELEMETRY_DIR",
            root.join(".code-kb/telemetry_test"),
        )
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn mcp_and_cli_print_byte_identical_callers_text_for_the_same_call() {
    let repo = three_caller_repo();
    let root = repo.path();
    let report: Value =
        serde_json::from_str(&cli_stdout(root, &["--json", "refs", "helper"])).unwrap();
    let helper_id = report["target"]["symbol_id"].as_str().unwrap().to_string();
    let calls = [
        (json!({"symbol_name": "helper"}), vec!["refs", "helper"]),
        (
            json!({"symbol_name": "helper", "limit": 1}),
            vec!["refs", "helper", "--limit", "1"],
        ),
        (
            json!({"symbol_name": "helper", "file_path": "util.py"}),
            vec!["refs", "helper", "--file", "util.py"],
        ),
        (
            json!({"symbol_id": helper_id}),
            vec!["refs", "--symbol-id", &helper_id],
        ),
    ];
    let cli_texts: Vec<String> = calls
        .iter()
        .map(|(_, cli_args)| cli_stdout(root, cli_args))
        .collect();

    let mut session = McpSession::start(serve_command(root));
    for ((arguments, _), cli_text) in calls.iter().zip(&cli_texts) {
        let mut arguments = arguments.clone();
        arguments["project_root"] = json!(root);
        let result = session.call("find_references", arguments.clone());
        assert_ne!(result["isError"], true, "{arguments}: {result}");

        assert_eq!(result_text(&result), cli_text, "{arguments}");
    }
    session.finish();
}

#[test]
fn test_mcp_find_references_description_names_the_labels_and_keeps_its_schema() {
    let repo = three_caller_repo();
    let mut session = McpSession::start(serve_command(repo.path()));

    let listed = session.request("tools/list", json!({}));

    let tool = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "find_references")
        .unwrap();
    assert_eq!(
        tool["description"],
        "Callers of a symbol: every indexed site with its name, each labeled proven, likely, unresolved, or excluded by its evidence, plus a whole-word text count that accounts for every line of the name. A field, property, variable, or constant lists its writes first. Use instead of rg or grep on a name. Callees: the calls a symbol makes. Pass file_path or a qualified name for a common name. Text reports support bounded per-section pages; each call reads the current index, keep the same project_root and filter, and restart at offset 0 after index changes. Page limit is at most 200; offset may extend beyond 200."
    );
    let mut properties: Vec<&str> = tool["inputSchema"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    properties.sort_unstable();
    assert_eq!(
        properties,
        [
            "direction",
            "file_path",
            "include_external",
            "limit",
            "offset",
            "project_root",
            "symbol_id",
            "symbol_name"
        ]
    );
}

#[test]
fn test_mcp_find_references_counts_sites_as_its_result_count() {
    let repo = reference_baseline_repo();
    let root = repo.path();
    let mut command = serve_command(root);
    command.env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);

    let without_callers = session.call(
        "find_references",
        json!({"project_root": root, "symbol_name": "make_0"}),
    );
    assert_ne!(without_callers["isError"], true, "{without_callers}");
    assert!(
        result_text(&without_callers).contains("Sites: 0 · proven 0"),
        "{without_callers}"
    );
    let with_sites = session.call(
        "find_references",
        json!({"project_root": root, "symbol_name": "Alpha"}),
    );
    assert_ne!(with_sites["isError"], true, "{with_sites}");

    let summary = cli_stats_json(
        root,
        &root.join(".code-kb/telemetry_test"),
        &["--workspace"],
    );
    let refs_stat = summary["tool_stats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|stat| stat["tool"] == "find_references")
        .unwrap();
    assert_eq!(refs_stat["count"], 2, "{refs_stat}");
    assert_eq!(refs_stat["empty_count"], 1, "{refs_stat}");
    assert_eq!(refs_stat["ok_count"], 1, "{refs_stat}");
    session.finish();
}

#[test]
fn lookup_symbol_reports_actionable_candidates_for_qualified_path_scoped_symbols() {
    let repo = code_kb_core::safe_tempdir();
    let root = repo.path();
    std::fs::write(
        root.join("pyproject.toml"),
        "[project]\nname = 'flask-fixture'\nversion = '0.1.0'\n",
    )
    .unwrap();
    let file_path = root.join("src/flask/sansio/scaffold.py");
    std::fs::create_dir_all(file_path.parent().unwrap()).unwrap();
    std::fs::write(
        &file_path,
        r#"class Scaffold:
    def __init__(self):
        self.static_folder = None
        self.static_url_path = None

    @property
    def static_folder(self):
        return self._static_folder

    @static_folder.setter
    def static_folder(self, value):
        self._static_folder = value

    @property
    def static_url_path(self):
        return self._static_url_path

    @static_url_path.setter
    def static_url_path(self, value):
        self._static_url_path = value
"#,
    )
    .unwrap();

    let mut session = McpSession::start(serve_command(root));
    for (query, name, expected_candidates) in [
        (
            "Scaffold.static_folder",
            "static_folder",
            [("property", 7), ("property", 11)],
        ),
        (
            "Scaffold.static_url_path",
            "static_url_path",
            [("property", 15), ("property", 19)],
        ),
    ] {
        let result = session.call(
            "lookup_symbol",
            json!({
                "project_root": root,
                "query": query,
                "path": "src/flask/sansio/scaffold.py",
                "limit": 10
            }),
        );
        assert_eq!(result["isError"], true, "{result}");
        let text = result_text(&result);
        assert!(text.contains("2 matching candidates"), "{text}");
        assert!(
            text.contains("Choose a candidate by its kind and source line")
                && text.contains("`symbol_id`")
                && text.contains("find_references, or blast_radius"),
            "ambiguity response must give actionable advice: {text}"
        );
        assert!(
            !text.contains("Specify file_path or qualified name to disambiguate"),
            "do not recommend refinements already supplied: {text}"
        );
        let candidates: Vec<_> = text.lines().filter(|line| line.starts_with("- ")).collect();
        assert_eq!(candidates.len(), 2, "{text}");

        for (kind, line) in expected_candidates {
            let prefix = format!("- {kind} `{name}` in src/flask/sansio/scaffold.py:{line} (id=");
            let candidate = candidates
                .iter()
                .find(|candidate| candidate.starts_with(&prefix))
                .unwrap_or_else(|| panic!("missing candidate `{prefix}…` in: {text}"));
            let symbol_id = candidate
                .strip_prefix(&prefix)
                .and_then(|id| id.strip_suffix(')'))
                .expect("candidate must expose its complete symbol id");
            assert!(
                !symbol_id.is_empty(),
                "candidate id must not be empty: {candidate}"
            );

            let arguments = json!({"project_root": root, "symbol_id": symbol_id});
            let body = session.call("get_symbol_body", arguments.clone());
            assert_ne!(body["isError"], true, "body lookup for {candidate}: {body}");
            assert!(
                !result_text(&body).trim().is_empty(),
                "body lookup for {candidate} must return content"
            );

            let context = session.call("get_symbol_context", arguments);
            assert_ne!(
                context["isError"], true,
                "context lookup for {candidate}: {context}"
            );
            assert!(
                !result_text(&context).trim().is_empty(),
                "context lookup for {candidate} must return content"
            );
        }
    }

    let unscoped = session.call(
        "lookup_symbol",
        json!({"project_root": root, "query": "Scaffold.static_folder", "limit": 10}),
    );
    assert_eq!(unscoped["isError"], true, "{unscoped}");
    assert!(
        result_text(&unscoped).contains("2 matching candidates"),
        "an actually ambiguous unscoped request must remain ambiguous: {unscoped}"
    );
}

struct ChildGuard(Child);

impl std::ops::Deref for ChildGuard {
    type Target = Child;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for ChildGuard {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn mcp_request(
    stdin: &mut std::process::ChildStdin,
    reader: &mut BufReader<std::process::ChildStdout>,
    request: &Value,
) -> Value {
    let mut line = serde_json::to_string(request).unwrap();
    line.push('\n');
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut response = String::new();
    reader.read_line(&mut response).unwrap();
    serde_json::from_str(&response).unwrap()
}

const TOOLS: [&str; 7] = [
    "blast_radius",
    "check_edit",
    "file_skeleton",
    "find_references",
    "get_symbol_body",
    "get_symbol_context",
    "lookup_symbol",
];
const PROJECT_ROOT_DESCRIPTION: &str =
    "Absolute path of the project or git worktree you work in. Change it when you move to another.";
const MISSING_PROJECT_ROOT: &str = "Missing required parameter: project_root. Pass the absolute path of the project or git worktree you are working in.";

fn serve_command(launch_root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_code-kb"));
    command
        .env(
            "CODE_KB_TELEMETRY_DIR",
            launch_root.join(".code-kb/telemetry_test"),
        )
        .arg("serve")
        .arg("--root")
        .arg(launch_root);
    command
}

struct McpSession {
    _child: ChildGuard,
    stdin: std::process::ChildStdin,
    reader: BufReader<std::process::ChildStdout>,
}

impl McpSession {
    fn start(mut command: Command) -> Self {
        let mut child = ChildGuard(
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .expect("Failed to spawn code-kb serve"),
        );
        let mut stdin = child.stdin.take().unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let initialized = mcp_request(
            &mut stdin,
            &mut reader,
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": { "name": "project-root-test", "version": "1.0" }
                }
            }),
        );
        assert_eq!(initialized["id"], 1);
        Self {
            _child: child,
            stdin,
            reader,
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        mcp_request(
            &mut self.stdin,
            &mut self.reader,
            &json!({"jsonrpc": "2.0", "id": 2, "method": method, "params": params}),
        )
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name": name, "arguments": arguments}))["result"].clone()
    }

    fn finish(self) {
        let Self {
            _child: mut child,
            stdin,
            ..
        } = self;
        drop(stdin);
        child.wait().unwrap();
    }
}

fn cli_stats(root: &Path, telemetry_dir: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_code-kb"))
        .env("CODE_KB_TELEMETRY_DIR", telemetry_dir)
        .arg("--root")
        .arg(root)
        .arg("stats")
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn cli_stats_json(root: &Path, telemetry_dir: &Path, args: &[&str]) -> Value {
    let args: Vec<&str> = args.iter().copied().chain(["--json"]).collect();
    serde_json::from_str(&cli_stats(root, telemetry_dir, &args)).unwrap()
}

fn result_text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap()
}

#[cfg(unix)]
fn call_until_error(session: &mut McpSession, arguments: &Value, deadline: Instant) -> Value {
    loop {
        let result = session.call("lookup_symbol", arguments.clone());
        if result["isError"] == true {
            return result;
        }
        assert!(
            Instant::now() < deadline,
            "no failure reached a read: {result}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn launch_log(root: &Path) -> String {
    let logs = if root.join(".code-kb").is_dir() {
        root.join(".code-kb").join("logs")
    } else {
        root.join("logs")
    };
    std::fs::read_dir(logs)
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect()
}

fn cargo_project(source: &str) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(
        project.path().join("Cargo.toml"),
        "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src").join("lib.rs"), source).unwrap();
    project
}

#[cfg(unix)]
fn extractor_wrapper(dir: &Path, scan_prelude: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let real = code_kb_core::find_julie_extract_binary().expect("julie-extract is installed");
    let wrapper = dir.join("julie-extract");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ \"$1\" = scan ]; then\n{scan_prelude}\nfi\nexec '{}' \"$@\"\n",
            real.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Command::new(&wrapper).arg("--version").output().is_err() {
        assert!(
            Instant::now() < deadline,
            "the wrapper never became runnable"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    wrapper
}

#[cfg(unix)]
fn extractor_wrapper_with_failures(
    dir: &Path,
    active_marker: &Path,
    failure_record: &Path,
    failures: &[(&str, &str)],
) -> PathBuf {
    extractor_wrapper_with_failures_and_scans(dir, active_marker, failure_record, failures, &[])
}

#[cfg(unix)]
fn extractor_wrapper_with_failures_and_scans(
    dir: &Path,
    active_marker: &Path,
    failure_record: &Path,
    failures: &[(&str, &str)],
    scan_roots: &[&Path],
) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let real = code_kb_core::find_julie_extract_binary().expect("julie-extract is installed");
    let wrapper = dir.join("julie-extract-with-failures");
    let cases = failures
        .iter()
        .map(|(operation, path)| format!("'{operation}:{path}'"))
        .collect::<Vec<_>>()
        .join("|");
    let scan_cases = scan_roots
        .iter()
        .map(|root| format!("'{}'", root.display()))
        .collect::<Vec<_>>()
        .join("|");
    let scan_failures = if scan_cases.is_empty() {
        String::new()
    } else {
        format!(
            "  if [ \"$1\" = scan ]; then\n    for arg in \"$@\"; do\n      case \"$arg\" in\n        {scan_cases}) : > '{}'; echo 'controlled offline scan failure' >&2; exit 2;;\n      esac\n    done\n  fi\n",
            failure_record.display()
        )
    };
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ -e '{}' ]; then\n{scan_failures}  for arg in \"$@\"; do\n    case \"$1:$arg\" in\n      {cases}) echo \"$1:$arg\" >> '{}'; sleep 1; echo 'controlled incremental failure' >&2; exit 2;;\n    esac\n  done\nfi\nexec '{}' \"$@\"\n",
            active_marker.display(),
            failure_record.display(),
            real.display(),
            scan_failures = scan_failures
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(&wrapper).arg("--version").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    wrapper
}

#[cfg(unix)]
fn extractor_wrapper_with_scan_failure(
    dir: &Path,
    active_marker: &Path,
    failure_record: &Path,
) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let real = code_kb_core::find_julie_extract_binary().expect("julie-extract is installed");
    let wrapper = dir.join("julie-extract-with-scan-failure");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ \"$1\" = scan ] && [ -e '{}' ]; then : > '{}'; echo 'controlled version rebuild failure' >&2; exit 2; fi\nexec '{}' \"$@\"\n",
            active_marker.display(),
            failure_record.display(),
            real.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(&wrapper).arg("--version").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    wrapper
}

fn canonical_root(dir: &Path) -> PathBuf {
    code_kb_core::Workspace::new(dir.to_path_buf()).canonical_root
}

#[test]
fn test_mcp_blast_radius_stdio_handshake_and_tools() {
    let temp_dir = code_kb_core::safe_tempdir();
    let root = temp_dir.path().to_path_buf();
    let db_path = root.join(".code-kb/artifact.db");
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"mcp-blast-radius-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();

    let src_dir = root.join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let other_content = "int other() { return 0; }\n";
    std::fs::write(src_dir.join("other.cpp"), other_content).unwrap();
    let content = "pub struct Workspace {\n    pub root: String,\n}\nstruct Parent { int run() { return 1; } int run(int) { return 2; } };\nint first() { Parent p; return p.run(); }\nint second() { Parent p; return p.run(2); }\n";
    std::fs::write(src_dir.join("workspace.rs"), content).unwrap();

    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env(
                "CODE_KB_TELEMETRY_DIR",
                root.join(".code-kb/telemetry_test"),
            )
            .arg("serve")
            .arg("--root")
            .arg(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("Failed to spawn code-kb serve"),
    );

    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let stdout = child.stdout.take().expect("Failed to open stdout");
    let mut reader = std::io::BufReader::new(stdout);

    // 1. Send initialize
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {
                "name": "test-agent",
                "version": "1.0"
            }
        }
    });

    let mut line = serde_json::to_string(&init_req).unwrap();
    line.push('\n');
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line = String::new();
    use std::io::BufRead;
    reader.read_line(&mut response_line).unwrap();

    let resp: Value = serde_json::from_str(&response_line).expect("Failed to parse JSON response");
    assert_eq!(resp["id"], 1);
    assert_eq!(resp["result"]["serverInfo"]["name"], "code-kb");
    assert_eq!(
        resp["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert!(
        resp["result"]["instructions"]
            .as_str()
            .is_some_and(|instructions| instructions == "Pass project_root, the absolute path of the project or git worktree you work in, on every call. Call file_skeleton on a folder or a file you do not know. Before you change a symbol, call get_symbol_context for its body, callers, tests, and types. Read the file you will edit. Use lookup_symbol for a name or a concept, and find_references, not grep, for its uses. After you edit, call check_edit before you say the change is done; blast_radius() lists the tests of the whole diff.")
    );

    // 2. Send tools/list
    let list_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {}
    });

    let mut line2 = serde_json::to_string(&list_req).unwrap();
    line2.push('\n');
    stdin.write_all(line2.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line2 = String::new();
    reader.read_line(&mut response_line2).unwrap();

    let resp2: Value =
        serde_json::from_str(&response_line2).expect("Failed to parse JSON response");
    assert_eq!(resp2["id"], 2);
    let tools = resp2["result"]["tools"]
        .as_array()
        .expect("Expected tools array");

    let mut tool_names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    tool_names.sort_unstable();
    assert_eq!(tool_names, TOOLS);
    assert!(!tool_names.contains(&"replace_symbol_body"));
    assert!(!tool_names.contains(&"edit_file"));
    let skeleton_description = tools
        .iter()
        .find(|tool| tool["name"] == "file_skeleton")
        .and_then(|tool| tool["description"].as_str())
        .expect("file_skeleton description");
    assert!(
        skeleton_description.contains("Call this on a folder or a file you do not know")
            && skeleton_description.contains("Read the file you will edit")
            && !skeleton_description.contains("before you read a source file"),
        "{skeleton_description}"
    );

    // Verify zero workspace pollution across all tools
    for tool in tools {
        let schema = &tool["inputSchema"];
        let props = &schema["properties"];
        assert!(
            props.get("workspace").is_none()
                && props.get("workspace_id").is_none()
                && props.get("repo_path").is_none()
                && props.get("root_dir").is_none(),
            "Tool '{}' should NOT expose workspace parameters in schema",
            tool["name"]
        );
    }

    for (id, name) in [
        (13, "edit_file"),
        (14, "replace_symbol_body"),
        (15, "codebase_outline"),
        (16, "search_symbols"),
        (17, "find_structural_facts"),
        (18, "telemetry_summary"),
    ] {
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": { "project_root": root } }
        });
        let mut line = serde_json::to_string(&request).unwrap();
        line.push('\n');
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.flush().unwrap();

        let mut response_line = String::new();
        reader.read_line(&mut response_line).unwrap();
        let response: Value = serde_json::from_str(&response_line).unwrap();
        assert_eq!(response["id"], id);
        assert_eq!(response["result"]["isError"], true, "{response}");
        assert_eq!(
            response["result"]["content"][0]["text"],
            format!("Unknown tool: '{name}'")
        );
    }

    // 3. Send tools/call lookup_symbol
    let call_req = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "lookup_symbol",
            "arguments": { "project_root": root,
                "query": "Workspace",
                "kind": "struct"
            }
        }
    });

    let mut line3 = serde_json::to_string(&call_req).unwrap();
    line3.push('\n');
    stdin.write_all(line3.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line3 = String::new();
    reader.read_line(&mut response_line3).unwrap();

    let resp3: Value =
        serde_json::from_str(&response_line3).expect("Failed to parse JSON response");
    assert_eq!(resp3["id"], 3);
    let content_text = resp3["result"]["content"][0]["text"].as_str().unwrap();
    assert!(content_text.contains("Workspace"));

    let conn = code_kb_core::open_read_write(&db_path).unwrap();
    let (workspace_id, workspace_file_id): (String, String) = conn
        .query_row(
            "SELECT symbol_id, file_id FROM symbols WHERE path = 'src/workspace.rs' AND name = 'Workspace' ORDER BY start_line LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    conn.execute(
        "UPDATE symbols SET doc_comment = ?1 WHERE symbol_id = ?2",
        rusqlite::params![
            "Workspace representation for code-kb workspace discovery root",
            workspace_id
        ],
    )
    .unwrap();
    let insert_symbol = |symbol_id: &str,
                         language: &str,
                         name: &str,
                         kind: &str,
                         signature: Option<&str>,
                         parent_symbol_id: Option<&str>,
                         line: i64,
                         start_byte: i64,
                         end_byte: i64,
                         body_start_byte: Option<i64>,
                         body_end_byte: Option<i64>| {
        conn.execute(
            "INSERT OR REPLACE INTO symbols (
                symbol_id, file_id, path, language, name, kind, signature, doc_comment,
                visibility, parent_symbol_id, start_line, start_column, end_line, end_column,
                start_byte, end_byte, body_start_line, body_start_column, body_end_line,
                body_end_column, body_start_byte, body_end_byte, body_hash, semantic_group,
                is_test, test_container, metadata_json
            ) VALUES (
                ?1, ?2, 'src/workspace.rs', ?3, ?4, ?5, ?6, NULL, 'pub', ?7,
                ?8, 0, ?8, 0, ?9, ?10, ?8, 0, ?8, 0, ?11, ?12, NULL, NULL, 0, 0, NULL
            )",
            rusqlite::params![
                symbol_id,
                workspace_file_id,
                language,
                name,
                kind,
                signature,
                parent_symbol_id,
                line,
                start_byte,
                end_byte,
                body_start_byte,
                body_end_byte
            ],
        )
        .unwrap();
    };
    insert_symbol(
        "s3",
        "rust",
        "caller",
        "function",
        Some("fn caller()"),
        None,
        1,
        0,
        0,
        None,
        None,
    );
    let parent_start = content.find("struct Parent").unwrap() as i64;
    insert_symbol(
        "over_parent",
        "cpp",
        "Parent",
        "struct",
        Some("struct Parent"),
        None,
        4,
        parent_start,
        content.len() as i64,
        None,
        None,
    );
    let first_run = content.find("int run() ").unwrap();
    let second_run = content.find("int run(int)").unwrap();
    for (id, start, body) in [
        ("overload_zero", first_run, "{ return 1; }"),
        ("overload_one", second_run, "{ return 2; }"),
    ] {
        let body_start = content[start..].find(body).unwrap() + start;
        let body_start = body_start as i64;
        let body_end = body_start + body.len() as i64;
        insert_symbol(
            id,
            "cpp",
            "run",
            "method",
            Some("int run"),
            Some("over_parent"),
            4,
            body_start,
            body_end,
            Some(body_start),
            Some(body_end),
        );
    }
    insert_symbol(
        "over_first",
        "cpp",
        "first",
        "function",
        None,
        None,
        5,
        0,
        1,
        None,
        None,
    );
    insert_symbol(
        "over_second",
        "cpp",
        "second",
        "function",
        None,
        None,
        6,
        0,
        1,
        None,
        None,
    );
    let insert_reference_site = |site_id: &str,
                                 containing_symbol_id: &str,
                                 language: &str,
                                 line: i64,
                                 start_byte: i64,
                                 end_byte: i64| {
        conn.execute(
            "INSERT OR REPLACE INTO reference_sites
                (reference_site_id, file_id, path, language, containing_symbol_id, start_line,
                 start_column, end_line, end_column, start_byte, end_byte, is_exact, provenance)
             VALUES (?1, ?2, 'src/workspace.rs', ?3, ?4, ?5, 0, ?5, 1, ?6, ?7, 1, 'target_token')",
            rusqlite::params![
                site_id,
                workspace_file_id,
                language,
                containing_symbol_id,
                line,
                start_byte,
                end_byte
            ],
        )
        .unwrap();
    };
    insert_reference_site("r1-site", "s3", "rust", 1, 0, 1);
    insert_reference_site("over-r1-site", "over_first", "cpp", 5, 0, 1);
    insert_reference_site("over-r2-site", "over_second", "cpp", 6, 0, 1);
    insert_reference_site("workspace-println-site", &workspace_id, "rust", 2, 4, 11);
    conn.execute(
        "INSERT OR REPLACE INTO relationships
            (relationship_id, reference_site_id, from_symbol_id, to_symbol_id, kind, file_id, path, start_line, start_column, confidence)
         VALUES ('r1', 'r1-site', 's3', ?1, 'calls', ?2, 'src/workspace.rs', 1, 0, 1.0)",
        rusqlite::params![workspace_id, workspace_file_id],
    )
    .unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO relationships
            (relationship_id, reference_site_id, from_symbol_id, to_symbol_id, kind, file_id, path, start_line, start_column, confidence)
         VALUES ('over-r1', 'over-r1-site', 'over_first', 'overload_zero', 'calls', ?1, 'src/workspace.rs', 5, 0, 1.0)",
        [&workspace_file_id],
    )
    .unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO relationships
            (relationship_id, reference_site_id, from_symbol_id, to_symbol_id, kind, file_id, path, start_line, start_column, confidence)
         VALUES ('over-r2', 'over-r2-site', 'over_second', 'overload_one', 'calls', ?1, 'src/workspace.rs', 6, 0, 1.0)",
        [&workspace_file_id],
    )
    .unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO pending_relationships
            (pending_relationship_id, reference_site_id, from_symbol_id, caller_scope_symbol_id,
             file_id, path, kind, target_display_name, target_terminal_name, target_receiver,
             target_namespace_json, target_import_context, start_line, start_column, end_line,
             end_column, start_byte, end_byte, confidence)
         VALUES ('workspace-println', 'workspace-println-site', ?1, ?1, ?2,
                 'src/workspace.rs', 'call', 'println', 'println', NULL, '[]', NULL,
                 2, 4, 2, 11, 4, 11, 1.0)",
        rusqlite::params![workspace_id, workspace_file_id],
    )
    .unwrap();
    code_kb_core::db::ensure_fts_index(&conn).unwrap();
    drop(conn);

    for (id, limit) in [(30, json!(u64::MAX)), (31, json!(-1)), (32, json!(1.5))] {
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": {
                "name": "lookup_symbol",
                "arguments": { "project_root": root, "query": "Workspace", "limit": limit }
            }
        });
        let mut line = serde_json::to_string(&request).unwrap();
        line.push('\n');
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.flush().unwrap();

        let mut response_line = String::new();
        reader.read_line(&mut response_line).unwrap();
        let response: Value = serde_json::from_str(&response_line).unwrap();
        assert_eq!(response["id"], id);
        assert_eq!(response["result"]["isError"], true);
        assert!(
            response["result"]["content"][0]["text"]
                .as_str()
                .is_some_and(|text| text.contains("Invalid limit"))
        );
    }

    let zero_limit_request = json!({
        "jsonrpc": "2.0",
        "id": 33,
        "method": "tools/call",
        "params": {
            "name": "lookup_symbol",
            "arguments": { "project_root": root, "query": "Workspace::root", "limit": 0 }
        }
    });
    let mut zero_limit_line = serde_json::to_string(&zero_limit_request).unwrap();
    zero_limit_line.push('\n');
    stdin.write_all(zero_limit_line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut zero_limit_response_line = String::new();
    reader.read_line(&mut zero_limit_response_line).unwrap();
    let zero_limit_response: Value = serde_json::from_str(&zero_limit_response_line).unwrap();
    assert_eq!(zero_limit_response["id"], 33);
    assert_ne!(zero_limit_response["result"]["isError"], true);
    assert!(
        zero_limit_response["result"]["content"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("limit is 0"))
    );

    let filtered_lookup_request = json!({
        "jsonrpc": "2.0",
        "id": 35,
        "method": "tools/call",
        "params": {
            "name": "lookup_symbol",
            "arguments": { "project_root": root, "query": "Workspace::root", "kind": "function" }
        }
    });
    let mut filtered_lookup_line = serde_json::to_string(&filtered_lookup_request).unwrap();
    filtered_lookup_line.push('\n');
    stdin.write_all(filtered_lookup_line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut filtered_lookup_response_line = String::new();
    reader
        .read_line(&mut filtered_lookup_response_line)
        .unwrap();
    let filtered_lookup_response: Value =
        serde_json::from_str(&filtered_lookup_response_line).unwrap();
    assert_eq!(filtered_lookup_response["id"], 35);
    assert_ne!(filtered_lookup_response["result"]["isError"], true);
    assert!(
        filtered_lookup_response["result"]["content"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("No symbols found"))
    );

    // 4. Send tools/call lookup_symbol (FTS5 conceptual search)
    let search_req = json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {
            "name": "lookup_symbol",
            "arguments": { "project_root": root,
                "query": "workspace discovery root"
            }
        }
    });

    let mut line4 = serde_json::to_string(&search_req).unwrap();
    line4.push('\n');
    stdin.write_all(line4.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line4 = String::new();
    reader.read_line(&mut response_line4).unwrap();
    let resp4: Value =
        serde_json::from_str(&response_line4).expect("Failed to parse JSON response");
    assert_eq!(resp4["id"], 4);
    let search_text = resp4["result"]["content"][0]["text"].as_str().unwrap();
    assert!(search_text.contains("Workspace"));

    // 5. Test find_references with alias "symbol" and omitted "direction" (should default to callers)
    let refs_req = json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "find_references",
            "arguments": { "project_root": root,
                "symbol": "Workspace"
            }
        }
    });
    let mut line5 = serde_json::to_string(&refs_req).unwrap();
    line5.push('\n');
    stdin.write_all(line5.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line5 = String::new();
    reader.read_line(&mut response_line5).unwrap();
    let resp5: Value =
        serde_json::from_str(&response_line5).expect("Failed to parse JSON response");
    assert_eq!(resp5["id"], 5);
    assert!(resp5["error"].is_null());
    assert_ne!(resp5["result"]["isError"], true, "{resp5}");
    let refs_text = resp5["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        refs_text.contains("Callers")
            || refs_text.contains("No callers found")
            || refs_text.contains("Workspace")
    );

    for (id, name, arguments) in [
        (
            81,
            "lookup_symbol",
            json!({"project_root": root, "query": "Workspace", "limit": 0}),
        ),
        (
            83,
            "find_references",
            json!({"project_root": root, "symbol_name": "Workspace", "limit": 0}),
        ),
    ] {
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments}
        });
        let response = mcp_request(&mut stdin, &mut reader, &request);
        assert_eq!(response["id"], id);
        assert_ne!(response["result"]["isError"], true, "{name}: {response}");
        let text = response["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("limit is 0"), "{name}: {text}");
        assert!(!text.contains("No symbols found"), "{name}: {text}");
        assert!(!text.contains("No facts match"), "{name}: {text}");
        assert!(!text.contains("(none)"), "{name}: {text}");
    }

    // 7. Test file_skeleton with alias "file" instead of "file_path"
    let skeleton_req = json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "tools/call",
        "params": {
            "name": "file_skeleton",
            "arguments": { "project_root": root,
                "file": "src/workspace.rs"
            }
        }
    });
    let mut line7 = serde_json::to_string(&skeleton_req).unwrap();
    line7.push('\n');
    stdin.write_all(line7.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line7 = String::new();
    reader.read_line(&mut response_line7).unwrap();
    let resp7: Value =
        serde_json::from_str(&response_line7).expect("Failed to parse JSON response");
    assert_eq!(resp7["id"], 7);
    let skeleton_text = resp7["result"]["content"][0]["text"].as_str().unwrap();
    assert!(skeleton_text.contains("pub struct Workspace"));

    let blast_req = json!({
        "jsonrpc": "2.0",
        "id": 8,
        "method": "tools/call",
        "params": {
            "name": "blast_radius",
            "arguments": { "project_root": root,
                "symbol": "Workspace",
                "limit": 1
            }
        }
    });
    let mut line8 = serde_json::to_string(&blast_req).unwrap();
    line8.push('\n');
    stdin.write_all(line8.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line8 = String::new();
    reader.read_line(&mut response_line8).unwrap();
    let resp8: Value =
        serde_json::from_str(&response_line8).expect("Failed to parse JSON response");
    assert_eq!(resp8["id"], 8);
    let blast_text = resp8["result"]["content"][0]["text"].as_str().unwrap();
    assert!(blast_text.contains("Blast Radius"));
    assert!(
        blast_text.contains("Downstream Impact (1 returned)"),
        "{blast_text}"
    );
    assert!(!blast_text.contains("No downstream callers found within depth"));
    let mut zero_blast_req = blast_req.clone();
    zero_blast_req["id"] = json!(80);
    zero_blast_req["params"]["arguments"]["limit"] = json!(0);
    let zero_blast = mcp_request(&mut stdin, &mut reader, &zero_blast_req);
    assert_ne!(zero_blast["result"]["isError"], true, "{zero_blast}");
    assert_eq!(
        result_text(&zero_blast["result"]),
        "Result limit is 0; increase it to check for matches.\n"
    );

    // 9. Test get_symbol_context via MCP with include_external: false
    let slice_req = json!({
        "jsonrpc": "2.0",
        "id": 9,
        "method": "tools/call",
        "params": {
            "name": "get_symbol_context",
            "arguments": { "project_root": root,
                "symbol_name": "Workspace",
                "include_external": false
            }
        }
    });
    let mut line9 = serde_json::to_string(&slice_req).unwrap();
    line9.push('\n');
    stdin.write_all(line9.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line9 = String::new();
    reader.read_line(&mut response_line9).unwrap();
    let resp9: Value =
        serde_json::from_str(&response_line9).expect("Failed to parse JSON response");
    assert_eq!(resp9["id"], 9);
    assert_ne!(resp9["result"]["isError"], true);
    let slice_text = resp9["result"]["content"][0]["text"].as_str().unwrap();
    assert!(slice_text.contains("Workspace"));
    assert!(
        !slice_text.contains("println"),
        "Default get_symbol_context should not contain external callee println"
    );

    // 10. Test get_symbol_context via MCP with include_external: true
    let slice_req10 = json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "tools/call",
        "params": {
            "name": "get_symbol_context",
            "arguments": { "project_root": root,
                "symbol_name": "Workspace",
                "include_external": true
            }
        }
    });
    let mut line10 = serde_json::to_string(&slice_req10).unwrap();
    line10.push('\n');
    stdin.write_all(line10.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line10 = String::new();
    reader.read_line(&mut response_line10).unwrap();
    let resp10: Value =
        serde_json::from_str(&response_line10).expect("Failed to parse JSON response");
    assert_eq!(resp10["id"], 10);
    assert_ne!(resp10["result"]["isError"], true);
    let slice_text10 = resp10["result"]["content"][0]["text"].as_str().unwrap();
    assert!(slice_text10.contains("Workspace"));
    assert!(
        slice_text10.contains("println"),
        "Extended get_context_slice must contain external callee println"
    );

    let id_slice = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({"jsonrpc":"2.0","id":55,"method":"tools/call","params":{"name":"get_symbol_context","arguments":{"project_root":root,"symbol_id":workspace_id,"include_external":true}}}),
    );
    assert_ne!(id_slice["result"]["isError"], true, "{id_slice}");
    assert!(
        id_slice["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("println")
    );
    let id_references_default = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({"jsonrpc":"2.0","id":56,"method":"tools/call","params":{"name":"find_references","arguments":{"project_root":root,"symbol_id":workspace_id,"direction":"callees"}}}),
    );
    assert_ne!(id_references_default["result"]["isError"], true);
    assert!(
        !id_references_default["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("println")
    );
    let id_references_external = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({"jsonrpc":"2.0","id":57,"method":"tools/call","params":{"name":"find_references","arguments":{"project_root":root,"symbol_id":workspace_id,"direction":"callees","include_external":true}}}),
    );
    assert_ne!(id_references_external["result"]["isError"], true);
    assert!(
        id_references_external["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("println")
    );

    let mut overload_bodies = Vec::new();
    let mut overload_contexts = Vec::new();
    let mut overload_refs = Vec::new();
    let mut overload_impacts = Vec::new();
    for (id, symbol_id) in [(40, "overload_zero"), (41, "overload_one")] {
        for (offset, tool) in [
            (0, "get_symbol_body"),
            (10, "get_symbol_context"),
            (20, "find_references"),
            (30, "blast_radius"),
        ] {
            let arguments = if tool == "blast_radius" {
                json!({"project_root":root,"symbol_id":symbol_id,"file_path":"src/workspace.rs"})
            } else {
                json!({"project_root":root,"symbol_id":symbol_id})
            };
            let request = json!({"jsonrpc":"2.0","id":id + offset,"method":"tools/call","params":{"name":tool,"arguments":arguments}});
            let mut line = serde_json::to_string(&request).unwrap();
            line.push('\n');
            stdin.write_all(line.as_bytes()).unwrap();
            stdin.flush().unwrap();
            let mut response = String::new();
            reader.read_line(&mut response).unwrap();
            let response: Value = serde_json::from_str(&response).unwrap();
            assert_ne!(response["result"]["isError"], true, "{response}");
            let text = response["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .to_string();
            if tool == "get_symbol_body" {
                overload_bodies.push(text);
            } else if tool == "get_symbol_context" {
                overload_contexts.push(text);
            } else if tool == "find_references" {
                overload_refs.push(text);
            } else if tool == "blast_radius" {
                overload_impacts.push(text);
            }
        }
    }
    assert_ne!(overload_bodies[0], overload_bodies[1]);
    assert_ne!(overload_contexts[0], overload_contexts[1]);
    for refs in &overload_refs {
        assert!(refs.contains("- `first` [src/workspace.rs:5]"), "{refs}");
        assert!(refs.contains("- `second` [src/workspace.rs:6]"), "{refs}");
    }
    assert!(overload_impacts[0].contains("first") && !overload_impacts[0].contains("second"));
    assert!(overload_impacts[1].contains("second") && !overload_impacts[1].contains("first"));

    let mismatch = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({"jsonrpc":"2.0","id":52,"method":"tools/call","params":{"name":"blast_radius","arguments":{"project_root":root,"symbol_id":"overload_zero","file_path":"src/other.cpp"}}}),
    );
    assert_eq!(mismatch["result"]["isError"], true);
    assert!(
        mismatch["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("not requested file")
    );

    let exact_lookup = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({"jsonrpc":"2.0","id":53,"method":"tools/call","params":{"name":"lookup_symbol","arguments":{"project_root":root,"query":"Workspace"}}}),
    );
    assert!(
        exact_lookup["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains(&format!("id={workspace_id}"))
    );
    let notification = json!({
        "jsonrpc": "2.0",
        "method": "notifications/roots/list_changed"
    });
    let mut notification_line = serde_json::to_string(&notification).unwrap();
    notification_line.push('\n');
    stdin.write_all(notification_line.as_bytes()).unwrap();

    let ping_req = json!({
        "jsonrpc": "2.0",
        "id": 12,
        "method": "ping"
    });
    let mut ping_line = serde_json::to_string(&ping_req).unwrap();
    ping_line.push('\n');
    stdin.write_all(ping_line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line12 = String::new();
    reader.read_line(&mut response_line12).unwrap();
    let resp12: Value =
        serde_json::from_str(&response_line12).expect("Failed to parse JSON response");
    assert_eq!(resp12["id"], 12);

    drop(stdin);
    let _ = child.wait();
}

#[test]
fn test_mcp_invalid_project_root_or_path_does_not_poison_later_calls() {
    let temp_dir = code_kb_core::safe_tempdir();
    let root = temp_dir.path().to_path_buf();
    let db_dir = root.join(".code-kb");
    std::fs::create_dir_all(&db_dir).unwrap();
    let db_path = db_dir.join("artifact.db");

    let src_dir = root.join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let content = "pub fn valid_func() {}\n";
    let file_path = src_dir.join("lib.rs");
    std::fs::write(&file_path, content).unwrap();

    let conn = code_kb_core::open_read_write(&db_path).unwrap();
    conn.execute_batch(
        "CREATE TABLE files (
            file_id TEXT PRIMARY KEY, path TEXT, language TEXT, content_hash TEXT,
            content_bytes INTEGER, line_count INTEGER, indexed_at TEXT
        );
        CREATE TABLE symbols (
            symbol_id TEXT PRIMARY KEY, file_id TEXT, path TEXT, language TEXT, name TEXT, kind TEXT,
            signature TEXT, doc_comment TEXT, visibility TEXT, parent_symbol_id TEXT,
            start_line INTEGER, start_column INTEGER, end_line INTEGER, end_column INTEGER,
            start_byte INTEGER, end_byte INTEGER, body_start_line INTEGER,
            body_start_column INTEGER, body_end_line INTEGER, body_end_column INTEGER,
            body_start_byte INTEGER, body_end_byte INTEGER, body_hash TEXT,
            semantic_group TEXT, is_test INTEGER, test_container INTEGER
        );
        CREATE TABLE relationships (
            relationship_id TEXT PRIMARY KEY, from_symbol_id TEXT, to_symbol_id TEXT,
            kind TEXT, path TEXT, start_line INTEGER, start_column INTEGER
        );
        CREATE TABLE pending_relationships (
            from_symbol_id TEXT, target_terminal_name TEXT, kind TEXT,
            path TEXT, start_line INTEGER, start_column INTEGER
        );",
    )
    .unwrap();
    let bytes = content.len() as i64;
    let hash = format!("blake3:{}", blake3::hash(content.as_bytes()).to_hex());
    conn.execute(
        "INSERT INTO files VALUES ('f1', 'src/lib.rs', 'rust', ?1, ?2, 1, '2026-01-01')",
        rusqlite::params![hash, bytes],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO symbols VALUES (
            's1', 'f1', 'src/lib.rs', 'rust', 'valid_func', 'function',
            'pub fn valid_func()', NULL, 'pub', NULL,
            1, 0, 1, 22, 0, ?1, 1, 0, 1, 22, 0, ?1, 'b3:hash',
            NULL, 0, 0
        )",
        rusqlite::params![bytes],
    )
    .unwrap();
    code_kb_core::db::ensure_fts_index(&conn).unwrap();
    drop(conn);

    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env(
                "CODE_KB_TELEMETRY_DIR",
                root.join(".code-kb/telemetry_test"),
            )
            .arg("serve")
            .arg("--root")
            .arg(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("Failed to spawn code-kb serve"),
    );

    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let stdout = child.stdout.take().expect("Failed to open stdout");
    let mut reader = std::io::BufReader::new(stdout);
    use std::io::BufRead;

    // 1. Initialize
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "test-agent", "version": "1.0" }
        }
    });
    let mut line = serde_json::to_string(&init_req).unwrap();
    line.push('\n');
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).unwrap();

    // 2. Call file_skeleton with an invalid non-workspace path
    let invalid_call = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "file_skeleton",
            "arguments": {
                "project_root": root,
                "file": "/nonexistent_abs_path/nowhere/does_not_exist.rs"
            }
        }
    });
    let mut line2 = serde_json::to_string(&invalid_call).unwrap();
    line2.push('\n');
    stdin.write_all(line2.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut resp_line2 = String::new();
    reader.read_line(&mut resp_line2).unwrap();
    let resp2: Value = serde_json::from_str(&resp_line2).unwrap();
    assert_eq!(resp2["id"], 2);
    assert!(resp2["result"]["isError"] == true || resp2["error"].is_object());

    let invalid_root = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "file_skeleton",
                "arguments": {
                    "project_root": "/nonexistent_abs_path/nowhere",
                    "file": "src/lib.rs"
                }
            }
        }),
    );
    assert_eq!(invalid_root["result"]["isError"], true, "{invalid_root}");

    // 3. Subsequent call with valid relative path must STILL succeed (session not poisoned)
    let valid_call = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "file_skeleton",
            "arguments": {
                "project_root": root,
                "file": "src/lib.rs"
            }
        }
    });
    let mut line3 = serde_json::to_string(&valid_call).unwrap();
    line3.push('\n');
    stdin.write_all(line3.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut resp_line3 = String::new();
    reader.read_line(&mut resp_line3).unwrap();
    let resp3: Value = serde_json::from_str(&resp_line3).unwrap();
    assert_eq!(resp3["id"], 3);
    assert_ne!(resp3["result"]["isError"], true);
    let text = resp3["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("valid_func"),
        "Must retrieve valid_func from original workspace"
    );

    drop(stdin);
    let _ = child.wait();
}

#[test]
fn test_mcp_project_root_switches_between_main_checkout_and_worktree() {
    let temp_dir = code_kb_core::safe_tempdir();
    let main_root = temp_dir.path().join("main_repo");
    let wt_root = main_root.join(".worktrees").join("feature-x");

    std::fs::create_dir_all(main_root.join(".git")).unwrap();
    std::fs::create_dir_all(main_root.join(".code-kb")).unwrap();
    std::fs::create_dir_all(main_root.join("src")).unwrap();

    let main_file = main_root.join("src").join("main.rs");
    let main_content = "pub fn main_fn() {}\n";
    std::fs::write(&main_file, main_content).unwrap();

    let main_db = main_root.join(".code-kb").join("artifact.db");
    code_kb_core::sync::scan_workspace(
        &code_kb_core::Workspace::new(main_root.clone()),
        &main_db,
        false,
    )
    .unwrap();

    std::fs::create_dir_all(wt_root.join(".code-kb")).unwrap();
    std::fs::create_dir_all(wt_root.join("src")).unwrap();
    let gitdir_path = main_root.join(".git").join("worktrees").join("feature-x");
    std::fs::create_dir_all(&gitdir_path).unwrap();
    std::fs::write(
        wt_root.join(".git"),
        format!("gitdir: {}\n", gitdir_path.display()),
    )
    .unwrap();

    let wt_file = wt_root.join("src").join("feature.rs");
    let wt_content = "pub fn feature_fn() {}\n";
    std::fs::write(&wt_file, wt_content).unwrap();

    let wt_db = wt_root.join(".code-kb").join("artifact.db");
    code_kb_core::sync::scan_workspace(
        &code_kb_core::Workspace::new(wt_root.clone()),
        &wt_db,
        false,
    )
    .unwrap();

    // Spawn server pointing to main_root
    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env("CODE_KB_TELEMETRY_DIR", temp_dir.path().join("telemetry"))
            .arg("serve")
            .arg("--root")
            .arg(&main_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("Failed to spawn code-kb serve"),
    );

    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let stdout = child.stdout.take().expect("Failed to open stdout");
    let mut reader = std::io::BufReader::new(stdout);
    use std::io::BufRead;

    // 1. Initialize
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "test-agent", "version": "1.0" }
        }
    });
    let mut line = serde_json::to_string(&init_req).unwrap();
    line.push('\n');
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).unwrap();

    // 2. Query symbol from main_repo
    let main_call = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "lookup_symbol",
            "arguments": { "project_root": main_root, "query": "main_fn" }
        }
    });
    let mut line2 = serde_json::to_string(&main_call).unwrap();
    line2.push('\n');
    stdin.write_all(line2.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut resp_line2 = String::new();
    reader.read_line(&mut resp_line2).unwrap();
    let resp2: Value = serde_json::from_str(&resp_line2).unwrap();
    assert_eq!(resp2["id"], 2);
    let main_text = resp2["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        main_text.starts_with("Found 1 symbols matching \"main_fn\":"),
        "{main_text}"
    );
    assert!(main_text.contains("- function `main_fn` [src/main.rs:1-1]"));

    // 3. Query file_skeleton with absolute path to file in worktree
    let wt_call = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "file_skeleton",
            "arguments": { "project_root": wt_root, "file_path": wt_file.to_string_lossy().to_string() }
        }
    });
    let mut line3 = serde_json::to_string(&wt_call).unwrap();
    line3.push('\n');
    stdin.write_all(line3.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut resp_line3 = String::new();
    reader.read_line(&mut resp_line3).unwrap();
    let resp3: Value = serde_json::from_str(&resp_line3).unwrap();
    assert_eq!(resp3["id"], 3);
    assert!(
        resp3["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("feature_fn")
    );

    let worktree_lookup = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "lookup_symbol",
                "arguments": { "project_root": wt_root, "query": "feature_fn" }
            }
        }),
    );
    assert_eq!(worktree_lookup["id"], 4);
    let worktree_text = worktree_lookup["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(worktree_text.starts_with("Found 1 symbols matching \"feature_fn\":"));
    assert!(worktree_text.contains("- function `feature_fn` [src/feature.rs:1-1]"));
    assert!(!worktree_text.contains("main_fn"));

    // 4. Query file_skeleton with absolute path back to main repo
    let back_call = json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "file_skeleton",
            "arguments": { "project_root": main_root, "file": main_file.to_string_lossy().to_string() }
        }
    });
    let mut line4 = serde_json::to_string(&back_call).unwrap();
    line4.push('\n');
    stdin.write_all(line4.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut resp_line4 = String::new();
    reader.read_line(&mut resp_line4).unwrap();
    let resp4: Value = serde_json::from_str(&resp_line4).unwrap();
    assert_eq!(resp4["id"], 5);
    assert!(
        resp4["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("main_fn")
    );

    let main_lookup = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "lookup_symbol",
                "arguments": { "project_root": main_root, "query": "main_fn" }
            }
        }),
    );
    assert_eq!(main_lookup["id"], 6);
    let main_text = main_lookup["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(main_text.starts_with("Found 1 symbols matching \"main_fn\":"));
    assert!(main_text.contains("- function `main_fn` [src/main.rs:1-1]"));
    assert!(!main_text.contains("feature_fn"));

    let worktree_symbol_in_main = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "lookup_symbol",
                "arguments": { "project_root": main_root, "query": "feature_fn" }
            }
        }),
    );
    assert_ne!(
        worktree_symbol_in_main["result"]["isError"], true,
        "{worktree_symbol_in_main}"
    );
    assert!(
        !worktree_symbol_in_main["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("function `feature_fn` ["),
        "{worktree_symbol_in_main}"
    );

    drop(stdin);
    let _ = child.wait();
}

#[test]
fn test_mcp_worktree_auto_copy_fast_path() {
    let temp_dir = code_kb_core::safe_tempdir();
    let main_root = temp_dir.path().join("main_repo");
    let wt_root = main_root.join(".worktrees").join("feature-y");

    std::fs::create_dir_all(main_root.join(".git")).unwrap();
    std::fs::create_dir_all(main_root.join(".code-kb")).unwrap();
    std::fs::create_dir_all(main_root.join("src")).unwrap();

    let main_file = main_root.join("src").join("main.rs");
    let main_content = "pub fn shared_fn() {}\n";
    std::fs::write(&main_file, main_content).unwrap();

    // Set up main repo DB
    let main_db = main_root.join(".code-kb").join("artifact.db");
    let conn = code_kb_core::open_read_write(&main_db).unwrap();
    conn.execute_batch(
        "CREATE TABLE files (
            file_id TEXT PRIMARY KEY, path TEXT, language TEXT, content_hash TEXT,
            content_bytes INTEGER, line_count INTEGER, indexed_at TEXT
        );
        CREATE TABLE symbols (
            symbol_id TEXT PRIMARY KEY, file_id TEXT, path TEXT, language TEXT, name TEXT, kind TEXT,
            signature TEXT, doc_comment TEXT, visibility TEXT, parent_symbol_id TEXT,
            start_line INTEGER, start_column INTEGER, end_line INTEGER, end_column INTEGER,
            start_byte INTEGER, end_byte INTEGER, body_start_line INTEGER,
            body_start_column INTEGER, body_end_line INTEGER, body_end_column INTEGER,
            body_start_byte INTEGER, body_end_byte INTEGER, body_hash TEXT,
            semantic_group TEXT, is_test INTEGER, test_container INTEGER
        );
        CREATE TABLE relationships (
            relationship_id TEXT PRIMARY KEY, from_symbol_id TEXT, to_symbol_id TEXT,
            kind TEXT, path TEXT, start_line INTEGER, start_column INTEGER
        );
        CREATE TABLE pending_relationships (
            from_symbol_id TEXT, target_terminal_name TEXT, kind TEXT,
            path TEXT, start_line INTEGER, start_column INTEGER
        );",
    )
    .unwrap();
    let bytes = main_content.len() as i64;
    let hash = format!("blake3:{}", blake3::hash(main_content.as_bytes()).to_hex());
    conn.execute(
        "INSERT INTO files VALUES ('f1', 'src/main.rs', 'rust', ?1, ?2, 1, '2026-01-01')",
        rusqlite::params![hash, bytes],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO symbols VALUES (
            's1', 'f1', 'src/main.rs', 'rust', 'shared_fn', 'function',
            'pub fn shared_fn()', NULL, 'pub', NULL,
            1, 0, 1, 21, 0, ?1, 1, 0, 1, 21, 0, ?1, 'b3:hash',
            NULL, 0, 0
        )",
        rusqlite::params![bytes],
    )
    .unwrap();
    conn.execute_batch(
        "CREATE TABLE artifact_metadata (
            key TEXT PRIMARY KEY, value TEXT NOT NULL
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO artifact_metadata VALUES ('root_path', ?1)",
        rusqlite::params![code_kb_core::to_forward_slash(&main_root)],
    )
    .unwrap();
    code_kb_core::db::ensure_fts_index(&conn).unwrap();
    drop(conn);

    std::fs::create_dir_all(wt_root.join("src")).unwrap();
    let gitdir_path = main_root.join(".git").join("worktrees").join("feature-y");
    std::fs::create_dir_all(&gitdir_path).unwrap();
    std::fs::write(
        wt_root.join(".git"),
        format!("gitdir: {}\n", gitdir_path.display()),
    )
    .unwrap();

    let wt_file = wt_root.join("src").join("main.rs");
    std::fs::write(&wt_file, main_content).unwrap();

    let wt_db = wt_root.join(".code-kb").join("artifact.db");
    assert!(!wt_db.exists(), "Worktree DB must NOT exist initially");

    // Spawn server pointing to main_root
    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env(
                "CODE_KB_TELEMETRY_DIR",
                main_root.join(".code-kb/telemetry_test"),
            )
            .arg("serve")
            .arg("--root")
            .arg(&main_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("Failed to spawn code-kb serve"),
    );

    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let stdout = child.stdout.take().expect("Failed to open stdout");
    let mut reader = std::io::BufReader::new(stdout);
    use std::io::BufRead;

    // 1. Initialize
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "test-agent", "version": "1.0" }
        }
    });
    let mut line = serde_json::to_string(&init_req).unwrap();
    line.push('\n');
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).unwrap();

    // 2. Query file_skeleton on worktree file -> triggers auto-copy of parent DB!
    let wt_call = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "file_skeleton",
            "arguments": { "project_root": wt_root, "file": wt_file.to_string_lossy().to_string() }
        }
    });
    let mut line2 = serde_json::to_string(&wt_call).unwrap();
    line2.push('\n');
    stdin.write_all(line2.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut resp_line2 = String::new();
    reader.read_line(&mut resp_line2).unwrap();
    let resp2: Value = serde_json::from_str(&resp_line2).unwrap();
    assert_eq!(resp2["id"], 2);
    assert!(
        resp2["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("shared_fn"),
        "Worktree query should succeed using copied parent DB"
    );

    let lookup = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "lookup_symbol",
                "arguments": { "project_root": wt_root, "query": "shared_fn" }
            }
        }),
    );
    assert_eq!(lookup["id"], 3);
    assert_ne!(lookup["result"]["isError"], true, "{lookup}");
    let lookup_text = lookup["result"]["content"][0]["text"].as_str().unwrap();
    assert!(lookup_text.starts_with("Found 1 symbols matching \"shared_fn\":"));
    assert!(lookup_text.contains("- function `shared_fn` [src/main.rs:1-1]"));

    // Verify worktree DB was copied
    assert!(wt_db.exists(), "Worktree DB should now exist on disk");

    // Verify artifact_metadata root_path was retargeted to worktree
    {
        let wt_conn = code_kb_core::open_read_only(&wt_db).unwrap();
        let retargeted_root: String = wt_conn
            .query_row(
                "SELECT value FROM artifact_metadata WHERE key = 'root_path'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            code_kb_core::workspace::paths_equal(std::path::Path::new(&retargeted_root), &wt_root),
            "artifact_metadata root_path must be retargeted to worktree root: got {retargeted_root}, expected {}",
            wt_root.display()
        );
    }

    drop(stdin);
    let _ = child.wait();
}

fn setup_test_repo() -> tempfile::TempDir {
    fixture_repo("Workspace")
}

fn fixture_repo(struct_name: &str) -> tempfile::TempDir {
    let temp_dir = code_kb_core::safe_tempdir();
    let root = temp_dir.path().to_path_buf();
    let db_dir = root.join(".code-kb");
    std::fs::create_dir_all(&db_dir).unwrap();
    let db_path = db_dir.join("artifact.db");

    let src_dir = root.join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let content = format!("pub struct {struct_name} {{\n    pub root: String,\n}}\n");
    std::fs::write(src_dir.join("workspace.rs"), &content).unwrap();
    let bytes = content.len() as i64;
    let hash = format!("blake3:{}", blake3::hash(content.as_bytes()).to_hex());

    let conn = code_kb_core::open_read_write(&db_path).unwrap();
    conn.execute_batch(
        "CREATE TABLE files (
            file_id TEXT PRIMARY KEY, path TEXT, language TEXT, content_hash TEXT,
            content_bytes INTEGER, line_count INTEGER, indexed_at TEXT
        );
        CREATE TABLE symbols (
            symbol_id TEXT PRIMARY KEY, file_id TEXT, path TEXT, language TEXT, name TEXT, kind TEXT,
            signature TEXT, doc_comment TEXT, visibility TEXT, parent_symbol_id TEXT,
            start_line INTEGER, start_column INTEGER, end_line INTEGER, end_column INTEGER,
            start_byte INTEGER, end_byte INTEGER, body_start_line INTEGER,
            body_start_column INTEGER, body_end_line INTEGER, body_end_column INTEGER,
            body_start_byte INTEGER, body_end_byte INTEGER, body_hash TEXT,
            semantic_group TEXT, is_test INTEGER, test_container INTEGER
        );
        CREATE TABLE relationships (
            relationship_id TEXT PRIMARY KEY, from_symbol_id TEXT, to_symbol_id TEXT,
            kind TEXT, path TEXT, start_line INTEGER, start_column INTEGER
        );
        CREATE TABLE pending_relationships (
            from_symbol_id TEXT, target_terminal_name TEXT, kind TEXT,
            path TEXT, start_line INTEGER, start_column INTEGER
        );
        CREATE TABLE structural_facts (
            structural_fact_id TEXT PRIMARY KEY, file_id TEXT, path TEXT NOT NULL, language TEXT,
            pattern_id TEXT, capture_name TEXT, node_kind TEXT, containing_symbol_id TEXT,
            start_line INTEGER, end_line INTEGER, confidence REAL, metadata_json TEXT
        );
        CREATE TABLE literals (
            literal_id TEXT PRIMARY KEY, file_id TEXT, path TEXT NOT NULL, language TEXT,
            kind TEXT, literal_text TEXT, carrier TEXT, containing_symbol_id TEXT,
            start_line INTEGER, start_column INTEGER, end_line INTEGER, end_column INTEGER,
            start_byte INTEGER, end_byte INTEGER
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO files VALUES ('f1', 'src/workspace.rs', 'rust', ?1, ?2, 3, '2026-01-01')",
        rusqlite::params![hash, bytes],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO symbols VALUES (
            's1', 'f1', 'src/workspace.rs', 'rust', ?2, 'struct',
            ?3, ?4, 'pub', NULL,
            1, 0, 3, 1, 0, ?1, 1, 21, 3, 1, 21, ?1, 'b3:hash',
            NULL, 0, 0
        )",
        rusqlite::params![
            bytes,
            struct_name,
            format!("pub struct {struct_name}"),
            format!("{struct_name} representation for code-kb workspace discovery root")
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO pending_relationships VALUES ('s1', 'println', 'call', 'src/workspace.rs', 2, 4)",
        [],
    )
    .unwrap();

    conn.execute_batch(
        "ALTER TABLE pending_relationships ADD COLUMN pending_relationship_id TEXT;
         ALTER TABLE pending_relationships ADD COLUMN caller_scope_symbol_id TEXT;
         ALTER TABLE pending_relationships ADD COLUMN file_id TEXT;
         ALTER TABLE pending_relationships ADD COLUMN target_display_name TEXT;
         ALTER TABLE pending_relationships ADD COLUMN target_receiver TEXT;
         ALTER TABLE pending_relationships ADD COLUMN target_namespace_json TEXT;
         ALTER TABLE pending_relationships ADD COLUMN target_import_context TEXT;
         ALTER TABLE pending_relationships ADD COLUMN end_line INTEGER;
         ALTER TABLE pending_relationships ADD COLUMN metadata_json TEXT;
         ALTER TABLE relationships ADD COLUMN file_id TEXT;
         ALTER TABLE relationships ADD COLUMN end_line INTEGER;
         ALTER TABLE relationships ADD COLUMN metadata_json TEXT;
         ALTER TABLE symbols ADD COLUMN metadata_json TEXT;
         CREATE TABLE identifiers (
            identifier_id TEXT PRIMARY KEY, file_id TEXT, path TEXT, language TEXT, name TEXT,
            kind TEXT, containing_symbol_id TEXT, start_line INTEGER, start_column INTEGER,
            end_line INTEGER, end_column INTEGER, metadata_json TEXT
        );
        CREATE TABLE type_facts (
            type_fact_id TEXT PRIMARY KEY, symbol_id TEXT NOT NULL, language TEXT,
            resolved_type TEXT NOT NULL, generic_params_json TEXT
        );",
    )
    .unwrap();
    code_kb_core::db::ensure_fts_index(&conn).unwrap();
    drop(conn);

    temp_dir
}

#[test]
fn test_mcp_initialize_roots_are_ignored_and_file_uri_project_roots_resolve() {
    let repo = fixture_repo("Alpha");
    let root = repo.path();
    let bait = cargo_project("pub fn bait() {}\n");
    let root_str = root.to_string_lossy().replace('\\', "/");
    let three_slash_uri = format!("file:///{root_str}");
    let two_slash_uri = format!("file://{root_str}");

    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env(
                "CODE_KB_TELEMETRY_DIR",
                root.join(".code-kb/telemetry_test"),
            )
            .current_dir(root)
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("Failed to spawn code-kb serve without --root"),
    );
    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let mut reader = BufReader::new(child.stdout.take().expect("Failed to open stdout"));

    let initialized = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "uri-test", "version": "1.0" },
                "roots": [{ "uri": file_uri(bait.path()) }]
            }
        }),
    );
    assert_eq!(initialized["id"], 1);

    for (id, project_root) in [(2, three_slash_uri), (3, two_slash_uri)] {
        let call_val = mcp_request(
            &mut stdin,
            &mut reader,
            &json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": {
                    "name": "lookup_symbol",
                    "arguments": { "project_root": project_root, "query": "Alpha" }
                }
            }),
        );
        assert_eq!(call_val["id"], id);
        assert_ne!(call_val["result"]["isError"], true, "{call_val}");
        assert!(
            result_text(&call_val["result"]).contains("struct `Alpha` ["),
            "{call_val}"
        );
    }
    assert!(!bait.path().join(".code-kb").exists());

    drop(stdin);
    let _ = child.wait();
}

#[test]
fn test_mcp_project_root_drive_casing_and_trailing_slash_variants_reach_the_same_index() {
    let repo = setup_test_repo();
    let root = repo.path();
    let launch = fixture_repo("Alpha");
    let mut session = McpSession::start(serve_command(launch.path()));

    let toggle_drive_letter = |path: String| -> String {
        if path.len() >= 2 && path.as_bytes()[1] == b':' {
            let first_char = path.chars().next().unwrap();
            let toggled = if first_char.is_ascii_uppercase() {
                first_char.to_ascii_lowercase()
            } else {
                first_char.to_ascii_uppercase()
            };
            format!("{}{}", toggled, &path[1..])
        } else {
            path
        }
    };
    let inverted_root = toggle_drive_letter(root.to_string_lossy().to_string());
    let trailing_slash_root = format!("{}/", root.display());
    let inverted_abs_file = toggle_drive_letter(
        root.join("src")
            .join("workspace.rs")
            .to_string_lossy()
            .to_string(),
    );

    let skeleton = session.call(
        "file_skeleton",
        json!({ "project_root": inverted_root, "file": inverted_abs_file }),
    );
    assert_ne!(
        skeleton["isError"], true,
        "file_skeleton should not error on inverted drive casing: {skeleton:?}"
    );
    assert!(
        result_text(&skeleton).contains("pub struct Workspace"),
        "file_skeleton should return symbol signatures"
    );

    let body = session.call(
        "get_symbol_body",
        json!({
            "project_root": trailing_slash_root,
            "symbol": "Workspace",
            "file": inverted_abs_file
        }),
    );
    assert_ne!(
        body["isError"], true,
        "get_symbol_body should not error on a trailing slash or inverted drive casing: {body:?}"
    );
    assert!(
        result_text(&body).contains("pub struct Workspace"),
        "get_symbol_body should return symbol body"
    );
}

#[test]
fn test_mcp_server_start_creates_missing_index() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"unindexed\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let src = root.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("lib.rs"), "pub fn unindexed_func() {}\n").unwrap();

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_code-kb"));
    cmd.env(
        "CODE_KB_TELEMETRY_DIR",
        root.join(".code-kb/telemetry_test"),
    )
    .env("CODE_KB_INDEX_WAIT_MS", "60000")
    .arg("serve")
    .arg("--root")
    .arg(root)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::inherit());

    let mut child = ChildGuard(cmd.spawn().expect("Failed to spawn code-kb mcp"));
    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let mut reader = BufReader::new(child.stdout.take().expect("Failed to open stdout"));

    // 1. Initialize
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "clientInfo": { "name": "test-client", "version": "1.0" },
            "capabilities": {}
        }
    });
    let mut line = serde_json::to_string(&init_req).unwrap();
    line.push('\n');
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut response_line = String::new();
    reader.read_line(&mut response_line).unwrap();

    let db = root.join(".code-kb").join("artifact.db");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !db.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        db.exists(),
        "server start must create the index without a tool call"
    );

    let call_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "lookup_symbol",
            "arguments": { "project_root": root, "query": "unindexed_func" }
        }
    });
    let mut call_line = serde_json::to_string(&call_req).unwrap();
    call_line.push('\n');
    stdin.write_all(call_line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut call_resp_line = String::new();
    reader.read_line(&mut call_resp_line).unwrap();
    let resp: Value = serde_json::from_str(&call_resp_line).expect("Failed to parse JSON response");
    assert_eq!(resp["id"], 2);
    assert_ne!(resp["result"]["isError"], true, "{resp}");
    let text = resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("unindexed_func"), "{text}");

    drop(stdin);
    let _ = child.wait();
}

#[test]
fn test_cli_stats_scoped_errors_no_cross_workspace_leak() {
    let telem_dir = code_kb_core::safe_tempdir();
    let telem_db_path = telem_dir.path().join("telemetry.db");
    let telem_conn = code_kb_core::Connection::open(&telem_db_path).unwrap();
    telem_conn
        .execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS tool_telemetry (
                 id TEXT PRIMARY KEY,
                 timestamp TEXT NOT NULL,
                 workspace_root TEXT NOT NULL,
                 workspace_name TEXT NOT NULL,
                 tool TEXT NOT NULL,
                 duration_ms INTEGER NOT NULL,
                 outcome TEXT NOT NULL,
                 error_message TEXT,
                 result_count INTEGER NOT NULL DEFAULT 0,
                 bytes_returned INTEGER NOT NULL DEFAULT 0,
                 est_tokens INTEGER NOT NULL DEFAULT 0,
                 est_tokens_saved INTEGER NOT NULL DEFAULT 0,
                 code_kb_version TEXT NOT NULL
             );",
        )
        .unwrap();

    // 1. Record error from unrelated workspace B
    let ws_b_dir = code_kb_core::safe_tempdir();
    let ws_b_root = code_kb_core::to_forward_slash(
        &code_kb_core::Workspace::new(ws_b_dir.path().to_path_buf()).canonical_root,
    );
    let secret_error = "SECRET_PATH_EXPOSURE: failed to parse /secret/unrelated/project/token.key";
    let current_version = env!("CARGO_PKG_VERSION");
    telem_conn
        .execute(
            "INSERT INTO tool_telemetry (
                id, timestamp, workspace_root, workspace_name, tool,
                duration_ms, outcome, error_message, result_count, bytes_returned,
                est_tokens, est_tokens_saved, code_kb_version
            ) VALUES (
                'err-b-1', datetime('now'), ?1, 'unrelated-repo', 'get_symbol_body',
                10, 'error', ?2, 0, 100, 25, 0, ?3
            )",
            rusqlite::params![ws_b_root, secret_error, current_version],
        )
        .unwrap();

    // 2. Set up workspace A
    let ws_a_dir = code_kb_core::safe_tempdir();
    let root = ws_a_dir.path().to_path_buf();
    let ws_a_root =
        code_kb_core::to_forward_slash(&code_kb_core::Workspace::new(root.clone()).canonical_root);
    let local_error = "Active repo local error: symbol MissingSymbol not found";
    telem_conn
        .execute(
            "INSERT INTO tool_telemetry (
                id, timestamp, workspace_root, workspace_name, tool,
                duration_ms, outcome, error_message, result_count, bytes_returned,
                est_tokens, est_tokens_saved, code_kb_version
            ) VALUES (
                'err-a-1', datetime('now'), ?1, 'active-repo', 'get_symbol_body',
                10, 'error', ?2, 0, 100, 25, 0, ?3
            )",
            rusqlite::params![ws_a_root, local_error, current_version],
        )
        .unwrap();
    drop(telem_conn);

    let db_dir = root.join(".code-kb");
    std::fs::create_dir_all(&db_dir).unwrap();
    let db_path = db_dir.join("artifact.db");

    let src_dir = root.join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let content = "// 40 bytes line of source code text!\n".repeat(10);
    let file_bytes = content.len() as i64;
    let hash = format!("blake3:{}", blake3::hash(content.as_bytes()).to_hex());
    std::fs::write(src_dir.join("lib.rs"), &content).unwrap();

    let conn = code_kb_core::open_read_write(&db_path).unwrap();
    conn.execute_batch(
        "CREATE TABLE files (
            file_id TEXT PRIMARY KEY, path TEXT, language TEXT, content_hash TEXT,
            content_bytes INTEGER, line_count INTEGER, indexed_at TEXT
        );
        CREATE TABLE symbols (
            symbol_id TEXT PRIMARY KEY, file_id TEXT, path TEXT, language TEXT, name TEXT, kind TEXT,
            signature TEXT, doc_comment TEXT, visibility TEXT, parent_symbol_id TEXT,
            start_line INTEGER, start_column INTEGER, end_line INTEGER, end_column INTEGER,
            start_byte INTEGER, end_byte INTEGER, body_start_line INTEGER,
            body_start_column INTEGER, body_end_line INTEGER, body_end_column INTEGER,
            body_start_byte INTEGER, body_end_byte INTEGER, body_hash TEXT,
            semantic_group TEXT, is_test INTEGER, test_container INTEGER
        );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO files VALUES ('f1', 'src/lib.rs', 'rust', ?1, ?2, 10, '2026-01-01')",
        rusqlite::params![hash, file_bytes],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO symbols VALUES (
            's1', 'f1', 'src/lib.rs', 'rust', 'sample_func', 'function',
            'pub fn sample_func()', NULL, 'pub', NULL,
            1, 0, 2, 1, 0, ?1, 1, 20, 2, 1, 20, ?1, 'b3:hash',
            NULL, 0, 0
        )",
        rusqlite::params![file_bytes],
    )
    .unwrap();
    drop(conn);

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_code-kb"));
    cmd.arg("serve")
        .arg("--root")
        .arg(&root)
        .env("CODE_KB_TELEMETRY_DIR", telem_dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());

    let mut child = ChildGuard(cmd.spawn().expect("Failed to spawn code-kb serve"));
    let mut stdin = child.stdin.take().expect("Failed to open stdin");
    let mut reader = BufReader::new(child.stdout.take().expect("Failed to open stdout"));

    // Handshake
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" }
        }
    });
    let mut line = serde_json::to_string(&init_req).unwrap();
    line.push('\n');
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut init_resp_line = String::new();
    reader.read_line(&mut init_resp_line).unwrap();

    let summary_text = cli_stats(&root, telem_dir.path(), &[]);

    assert!(summary_text.contains("Total Tool Calls: 2"));
    assert!(summary_text.contains(local_error));
    assert!(
        !summary_text.contains(secret_error),
        "Global telemetry summary must not leak error messages from other workspaces"
    );

    let summary_data = cli_stats_json(&root, telem_dir.path(), &[]);

    assert_eq!(summary_data["total_calls"], 2);
    let recent_errors = summary_data["recent_errors"].as_array().unwrap();
    assert_eq!(recent_errors.len(), 1);
    assert_eq!(recent_errors[0]["error_message"], local_error);

    // 5. Test grounded token savings calculation for file_skeleton
    let skeleton_req = json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {
            "name": "file_skeleton",
            "arguments": {
                "project_root": root,
                "file_path": "src/lib.rs"
            }
        }
    });
    let mut skel_line = serde_json::to_string(&skeleton_req).unwrap();
    skel_line.push('\n');
    stdin.write_all(skel_line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut skel_resp_line = String::new();
    reader.read_line(&mut skel_resp_line).unwrap();
    let resp_skel: Value = serde_json::from_str(&skel_resp_line).unwrap();
    assert_eq!(resp_skel["id"], 4);
    assert_ne!(resp_skel["result"]["isError"], true);
    let skel_text = resp_skel["result"]["content"][0]["text"].as_str().unwrap();
    let skel_tokens = skel_text.len() / 4;
    let expected_saved = ((file_bytes as usize) / 4).saturating_sub(skel_tokens);

    let stats_json = cli_stats_json(&root, telem_dir.path(), &["--workspace"]);

    let skel_stat = stats_json["tool_stats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["tool"] == "file_skeleton")
        .expect("file_skeleton stat should be present");
    assert_eq!(skel_stat["tokens_saved"], expected_saved);

    drop(stdin);
    let _ = child.wait();
}

#[test]
fn test_mcp_removed_tool_call_does_not_switch_the_active_root_or_create_an_index() {
    let repo1 = setup_test_repo();
    let root1 = repo1.path();

    let repo2 = tempfile::tempdir().unwrap();
    let root2 = repo2.path();
    std::fs::write(
        root2.join("Cargo.toml"),
        "[package]\nname = \"unindexed\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(root2.join("src")).unwrap();
    std::fs::write(root2.join("src").join("lib.rs"), "pub fn other() {}\n").unwrap();

    let telem_dir = code_kb_core::safe_tempdir();
    let mut command = serve_command(root1);
    command.env("CODE_KB_TELEMETRY_DIR", telem_dir.path());
    let mut session = McpSession::start(command);

    let lookup = session.call(
        "lookup_symbol",
        json!({ "project_root": root1, "query": "Workspace" }),
    );
    assert_ne!(lookup["isError"], true, "{lookup}");

    for removed in ["telemetry_summary", "codebase_outline"] {
        let answer = session.call(
            removed,
            json!({
                "project_root": root2,
                "workspace": root2,
                "file_path": root2.join("src").join("lib.rs")
            }),
        );
        assert_eq!(answer["isError"], true, "{answer}");
        assert_eq!(result_text(&answer), format!("Unknown tool: '{removed}'"));
    }
    assert!(!root2.join(".code-kb").exists());

    let scoped = cli_stats_json(root1, telem_dir.path(), &["--workspace"]);
    assert!(
        scoped["tool_stats"]
            .as_array()
            .unwrap()
            .iter()
            .any(|stat| stat["tool"] == "lookup_symbol"),
        "{scoped}"
    );
}

#[test]
fn test_mcp_lookup_symbol_accepts_symbol_name_and_symbol_aliases() {
    let repo = setup_test_repo();
    let root = repo.path();

    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env(
                "CODE_KB_TELEMETRY_DIR",
                root.join(".code-kb/telemetry_test"),
            )
            .current_dir(root)
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("Failed to spawn code-kb serve"),
    );

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    // 1. initialize
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" },
            "rootUri": format!("file://{}", root.display())
        }
    });
    let mut init_line = serde_json::to_string(&init_req).unwrap();
    init_line.push('\n');
    stdin.write_all(init_line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut init_resp_line = String::new();
    reader.read_line(&mut init_resp_line).unwrap();
    let init_resp: Value = serde_json::from_str(&init_resp_line).unwrap();
    assert_eq!(init_resp["id"], 1);

    // 2. lookup_symbol using symbol_name alias
    let lookup_symbol_name = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "lookup_symbol",
            "arguments": { "project_root": root,
                "symbol_name": "Workspace"
            }
        }
    });
    let mut line = serde_json::to_string(&lookup_symbol_name).unwrap();
    line.push('\n');
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).unwrap();
    let resp: Value = serde_json::from_str(&resp_line).unwrap();
    assert_ne!(resp["result"]["isError"], true);

    // 3. lookup_symbol using symbol alias
    let lookup_symbol = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "lookup_symbol",
            "arguments": { "project_root": root,
                "symbol": "Workspace"
            }
        }
    });
    let mut line = serde_json::to_string(&lookup_symbol).unwrap();
    line.push('\n');
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.flush().unwrap();

    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).unwrap();
    let resp: Value = serde_json::from_str(&resp_line).unwrap();
    assert_ne!(resp["result"]["isError"], true);

    drop(stdin);
    let _ = child.wait();
}

#[test]
fn test_first_tool_call_sees_files_changed_while_no_server_ran() {
    let temp_dir = code_kb_core::safe_tempdir();
    let root = temp_dir.path().to_path_buf();
    std::fs::create_dir_all(root.join(".code-kb")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "pub fn indexed_by_scan() {}\n").unwrap();
    let workspace = code_kb_core::Workspace::new(root.clone());
    let db_path = root.join(".code-kb/artifact.db");
    code_kb_core::scan_workspace(&workspace, &db_path, false).unwrap();
    std::fs::write(
        root.join("src/offline.rs"),
        "pub fn added_while_no_server_ran() {}\n",
    )
    .unwrap();

    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env(
                "CODE_KB_TELEMETRY_DIR",
                root.join(".code-kb/telemetry_test"),
            )
            .env("CODE_KB_INDEX_WAIT_MS", "60000")
            .arg("serve")
            .arg("--root")
            .arg(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("Failed to spawn code-kb serve"),
    );
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut rpc = |request: Value| -> Value {
        let mut line = serde_json::to_string(&request).unwrap();
        line.push('\n');
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.flush().unwrap();
        let mut response = String::new();
        reader.read_line(&mut response).unwrap();
        serde_json::from_str(&response).unwrap()
    };

    rpc(json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}
    }));
    let response = rpc(json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "lookup_symbol", "arguments": {"project_root": root, "query": "added_while_no_server_ran"}}
    }));

    let text = response["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("added_while_no_server_ran"), "{text}");
}

#[test]
fn test_mcp_lookup_symbol_reports_a_broken_search_index() {
    let repo = setup_test_repo();
    let root = repo.path();

    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env(
                "CODE_KB_TELEMETRY_DIR",
                root.join(".code-kb/telemetry_test"),
            )
            .current_dir(root)
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("Failed to spawn code-kb serve"),
    );

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    let mut rpc = |request: Value| -> Value {
        let mut line = serde_json::to_string(&request).unwrap();
        line.push('\n');
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.flush().unwrap();
        let mut response = String::new();
        reader.read_line(&mut response).unwrap();
        serde_json::from_str(&response).unwrap()
    };

    rpc(json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}
    }));

    let ready = rpc(json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "lookup_symbol", "arguments": {"project_root": root, "query": "Workspace"}}
    }));
    assert_ne!(ready["result"]["isError"], true, "{ready}");
    assert!(
        ready["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Workspace")
    );

    let conn = code_kb_core::open_read_write(&root.join(".code-kb").join("artifact.db")).unwrap();
    conn.execute_batch("DROP TABLE symbols_fts_data;").unwrap();
    drop(conn);

    let response = rpc(json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "lookup_symbol", "arguments": {"project_root": root, "query": "ZzzAbsentSymbol"}}
    }));
    assert_eq!(response["result"]["isError"], true);
    let text = response["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("symbols_fts"), "{text}");
    assert!(!text.contains("No exact name match"), "{text}");

    let summary_json = cli_stats_json(
        root,
        &root.join(".code-kb/telemetry_test"),
        &["--workspace"],
    );
    let recent_errors = summary_json["recent_errors"].as_array().unwrap();
    assert!(
        recent_errors
            .iter()
            .any(|entry| entry["tool"] == "lookup_symbol"
                && entry["error_message"]
                    .as_str()
                    .is_some_and(|message| message.contains("symbols_fts"))),
        "{summary_json}"
    );
}

fn reference_baseline_repo() -> tempfile::TempDir {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"baseline\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    let padding = "x".repeat(80);
    let mut source = String::from("pub struct Alpha {\n    pub n: u32,\n}\n");
    for index in 0..40 {
        source.push_str(&format!(
            "\npub fn make_{index}(seed: u32) -> Alpha {{\n    let note = \"{padding}\";\n    let _ = note;\n    Alpha {{ n: seed + {index} }}\n}}\n"
        ));
    }
    std::fs::write(root.join("src").join("lib.rs"), &source).unwrap();
    temp_dir
}

#[test]
fn test_mcp_records_a_known_baseline_for_references_and_none_for_a_folder_skeleton() {
    let repo = reference_baseline_repo();
    let root = repo.path();

    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env(
                "CODE_KB_TELEMETRY_DIR",
                root.join(".code-kb/telemetry_test"),
            )
            .env("CODE_KB_INDEX_WAIT_MS", "60000")
            .arg("serve")
            .arg("--root")
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("Failed to spawn code-kb serve"),
    );
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());

    let mut call = |id: u64, request: Value| -> Value {
        let mut line = serde_json::to_string(&request).unwrap();
        line.push('\n');
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.flush().unwrap();
        let mut response = String::new();
        reader.read_line(&mut response).unwrap();
        let parsed: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(parsed["id"], id, "{parsed}");
        parsed
    };

    call(
        1,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "test-client", "version": "1.0" }
            }
        }),
    );

    let refs = call(
        2,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "find_references", "arguments": { "project_root": root, "symbol_name": "Alpha" } }
        }),
    );
    assert_ne!(refs["result"]["isError"], true, "{refs}");

    let folder = call(
        3,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "file_skeleton", "arguments": { "project_root": root, "file_path": "src" } }
        }),
    );
    assert_ne!(folder["result"]["isError"], true, "{folder}");

    let summary = cli_stats_json(
        root,
        &root.join(".code-kb/telemetry_test"),
        &["--workspace"],
    );

    let refs_stat = summary["tool_stats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["tool"] == "find_references")
        .expect("find_references stat should be present");
    assert_eq!(refs_stat["saved_known_count"], 1, "{refs_stat}");
    assert!(
        refs_stat["tokens_saved"].as_u64().unwrap() > 0,
        "{refs_stat}"
    );

    let folder_stat = summary["tool_stats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["tool"] == "file_skeleton")
        .expect("file_skeleton stat should be present");
    assert_eq!(folder_stat["saved_known_count"], 0, "{folder_stat}");
    assert_eq!(folder_stat["tokens_saved"], 0, "{folder_stat}");
    assert_eq!(summary["saved_known_calls"], 1, "{summary}");

    drop(stdin);
    let _ = child.wait();
}

#[test]
fn test_mcp_lookup_baseline_counts_only_the_files_its_answer_shows() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"folded\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src").join("lib.rs"), "pub struct Widget;\n").unwrap();
    let hidden = format!(
        "pub struct WidgetFactory;\n{}",
        "// padding that makes this file a large baseline\n".repeat(400)
    );
    std::fs::write(root.join("src").join("factory.rs"), &hidden).unwrap();

    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env(
                "CODE_KB_TELEMETRY_DIR",
                root.join(".code-kb/telemetry_test"),
            )
            .env("CODE_KB_INDEX_WAIT_MS", "60000")
            .arg("serve")
            .arg("--root")
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("Failed to spawn code-kb serve"),
    );
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut call = |id: u64, method: &str, params: Value| -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let mut line = serde_json::to_string(&request).unwrap();
        line.push('\n');
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.flush().unwrap();
        let mut response = String::new();
        reader.read_line(&mut response).unwrap();
        serde_json::from_str(&response).unwrap()
    };
    call(
        1,
        "initialize",
        json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" }
        }),
    );

    let lookup = call(
        2,
        "tools/call",
        json!({ "name": "lookup_symbol", "arguments": { "project_root": root, "query": "Widget" } }),
    );
    let text = result_text(&lookup["result"]);
    assert!(text.contains("WidgetFactory"), "{text}");
    assert!(!text.contains("src/factory.rs"), "{text}");

    let summary = cli_stats_json(
        root,
        &root.join(".code-kb/telemetry_test"),
        &["--workspace"],
    );
    let lookup_stat = summary["tool_stats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["tool"] == "lookup_symbol")
        .expect("lookup_symbol stat should be present");
    assert_eq!(
        lookup_stat["tokens_saved"], 0,
        "only src/lib.rs is shown, and it is smaller than the answer: {lookup_stat}"
    );

    drop(stdin);
    let _ = child.wait();
}

#[test]
fn mcp_read_tool_handlers_validate_selectors_and_preserve_git_discovery() {
    let repo = code_kb_core::safe_tempdir();
    let root = repo.path().to_path_buf();
    let src = root.join("src");
    let db_dir = root.join(".code-kb");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&db_dir).unwrap();
    std::fs::write(
        src.join("workspace.rs"),
        "pub fn run_task() { helper(); }\nfn helper() {}\n",
    )
    .unwrap();
    let workspace = code_kb_core::Workspace::new(root.clone());
    code_kb_core::scan_workspace(&workspace, &db_dir.join("artifact.db"), true).unwrap();
    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_code-kb"))
            .env(
                "CODE_KB_TELEMETRY_DIR",
                root.join(".code-kb/telemetry_test"),
            )
            .arg("serve")
            .arg("--root")
            .arg(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let initialized = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "selector-test", "version": "1.0" },
                "rootUri": format!("file://{}", root.display())
            }
        }),
    );
    assert_eq!(initialized["id"], 1);

    let lookup = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"lookup_symbol","arguments":{"project_root":root,"query":"run_task"}}}),
    );
    assert_ne!(lookup["result"]["isError"], true, "{lookup}");
    let lookup_text = lookup["result"]["content"][0]["text"].as_str().unwrap();
    let selected_id = lookup_text
        .lines()
        .find_map(|line| line.split_once("id=").map(|(_, id)| id))
        .unwrap_or_else(|| panic!("{lookup_text}"));
    assert!(!selected_id.is_empty());
    assert!(
        lookup_text
            .lines()
            .any(|line| { line.starts_with("- ") && line.contains(&format!("id={selected_id}")) })
    );
    let search = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({"jsonrpc":"2.0","id":15,"method":"tools/call","params":{"name":"lookup_symbol","arguments":{"project_root":root,"query":"run task"}}}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    assert!(
        search["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains(&format!("id={selected_id}"))
    );
    let selected_body = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({"jsonrpc":"2.0","id":16,"method":"tools/call","params":{"name":"get_symbol_body","arguments":{"project_root":root,"symbol_id":selected_id}}}),
    );
    assert_ne!(selected_body["result"]["isError"], true, "{selected_body}");
    for arguments in [
        json!({"project_root":root,"symbol_name":"run_task","symbol_id":null}),
        json!({"project_root":root,"symbol_name":"run_task","symbol":"run_task"}),
        json!({"project_root":root,"symbol_id":selected_id,"symbol_name":null}),
    ] {
        let response = mcp_request(
            &mut stdin,
            &mut reader,
            &json!({"jsonrpc":"2.0","id":17,"method":"tools/call","params":{"name":"get_symbol_body","arguments":arguments}}),
        );
        assert_ne!(response["result"]["isError"], true, "{response}");
    }

    let invalid_selectors = [
        (json!({"project_root":root}), "exactly one non-empty"),
        (
            json!({"project_root":root,"symbol_name":""}),
            "must not be empty",
        ),
        (
            json!({"project_root":root,"symbol_id":""}),
            "must not be empty",
        ),
        (
            json!({"project_root":root,"symbol_name":7}),
            "must be a string",
        ),
        (
            json!({"project_root":root,"symbol_name":"run_task","symbol_id":"s2"}),
            "exactly one of",
        ),
        (
            json!({"project_root":root,"symbol":"run_task","symbol_id":"s2"}),
            "exactly one of",
        ),
    ];
    let mut request_id = 3;
    for tool in ["get_symbol_body", "get_symbol_context", "find_references"] {
        for (arguments, error_text) in &invalid_selectors {
            let response = mcp_request(
                &mut stdin,
                &mut reader,
                &json!({"jsonrpc":"2.0","id":request_id,"method":"tools/call","params":{"name":tool,"arguments":arguments.clone()}}),
            );
            assert_eq!(response["result"]["isError"], true, "{tool}: {response}");
            assert!(
                response["result"]["content"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains(error_text)
            );
            request_id += 1;
        }
    }

    for (arguments, error_text) in [
        (
            json!({"project_root":root,"symbol_id":""}),
            "must not be empty",
        ),
        (
            json!({"project_root":root,"symbol_id":7}),
            "must be a string",
        ),
        (
            json!({"project_root":root,"symbol":"run_task","symbol_id":"s2"}),
            "exactly one of",
        ),
    ] {
        let response = mcp_request(
            &mut stdin,
            &mut reader,
            &json!({"jsonrpc":"2.0","id":request_id,"method":"tools/call","params":{"name":"blast_radius","arguments":arguments}}),
        );
        assert_eq!(response["result"]["isError"], true, "{response}");
        assert!(
            response["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(error_text)
        );
        request_id += 1;
    }

    std::fs::write(root.join(".code-kb/.gitignore"), "*\n").unwrap();
    assert!(
        Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&root)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("git")
            .args(["add", "-A"])
            .current_dir(&root)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("git")
            .args([
                "-c",
                "user.name=code-kb test",
                "-c",
                "user.email=code-kb@example.invalid",
                "commit",
                "--quiet",
                "-m",
                "fixture",
            ])
            .current_dir(&root)
            .status()
            .unwrap()
            .success()
    );
    std::fs::write(
        root.join("src/workspace.rs"),
        "pub struct Workspace { pub root: String }\npub fn changed() {}\n",
    )
    .unwrap();

    let discovery = mcp_request(
        &mut stdin,
        &mut reader,
        &json!({"jsonrpc":"2.0","id":request_id,"method":"tools/call","params":{"name":"blast_radius","arguments":{"project_root":root}}}),
    );
    assert_ne!(discovery["result"]["isError"], true, "{discovery}");
    assert!(
        discovery["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("src/workspace.rs")
    );
    for arguments in [
        json!({"project_root":root,"symbol":null}),
        json!({"project_root":root,"symbol_id":null}),
        json!({"project_root":root,"symbol":null,"file":"src/workspace.rs"}),
    ] {
        let response = mcp_request(
            &mut stdin,
            &mut reader,
            &json!({"jsonrpc":"2.0","id":request_id + 1,"method":"tools/call","params":{"name":"blast_radius","arguments":arguments}}),
        );
        assert_ne!(response["result"]["isError"], true, "{response}");
        assert!(
            response["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("src/workspace.rs")
        );
    }

    drop(stdin);
    let _ = child.wait();
}

fn file_uri(dir: &Path) -> String {
    let path = dir.to_string_lossy().replace('\\', "/");
    if path.starts_with('/') {
        format!("file://{path}")
    } else {
        format!("file:///{path}")
    }
}

#[test]
fn test_mcp_tools_list_requires_project_root_on_every_tool() {
    let repo = setup_test_repo();
    let mut session = McpSession::start(serve_command(repo.path()));

    let listed = session.request("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    let mut names: Vec<&str> = tools
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, TOOLS);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let schema = &tool["inputSchema"];
        let required: Vec<&str> = schema["required"]
            .as_array()
            .map(|names| names.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        assert_eq!(
            schema["properties"]["project_root"]["type"], "string",
            "{tool}"
        );
        assert_eq!(
            schema["properties"]["project_root"]["description"], PROJECT_ROOT_DESCRIPTION,
            "{tool}"
        );
        assert!(required.contains(&"project_root"), "{tool}");
        for forbidden in ["workspace", "workspace_id", "repo_path", "root_dir"] {
            assert!(
                schema["properties"].get(forbidden).is_none(),
                "{name} exposes {forbidden}"
            );
        }
    }
}

#[test]
fn test_mcp_lookup_symbol_is_described_as_the_one_tool_for_a_name_or_a_concept() {
    let repo = setup_test_repo();
    let mut session = McpSession::start(serve_command(repo.path()));

    let listed = session.request("tools/list", json!({}));
    let lookup = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "lookup_symbol")
        .unwrap();

    assert_eq!(
        lookup["description"],
        "Find symbols by name, qualified name ('Type::method'), prefix, or concept; returns kind, path, line, signature, and id. A query that names no symbol exactly also gets the ranked matches by name words, signatures, and docs. A query that names one definition with a short body also gets that body. Use instead of grep on a name."
    );
    assert_eq!(
        lookup["inputSchema"]["properties"]["query"]["description"],
        "Identifier, qualified name, prefix, or a few words that describe the code."
    );
}

#[test]
fn test_mcp_get_symbol_context_description_names_the_overload_cap() {
    let repo = setup_test_repo();
    let mut session = McpSession::start(serve_command(repo.path()));

    let listed = session.request("tools/list", json!({}));
    let context = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "get_symbol_context")
        .unwrap();

    assert_eq!(
        context["description"],
        "A symbol's body and return type, its callers summary, the tests to run with their commands, the markers its sibling symbols share, the signatures of what it calls, its parameter types, and open ends, in one call. Overloads return one context each, at most 4. Use before you change a function."
    );
}

#[test]
fn test_mcp_check_edit_is_described_and_takes_an_optional_base() {
    let repo = setup_test_repo();
    let mut session = McpSession::start(serve_command(repo.path()));

    let listed = session.request("tools/list", json!({}));
    let check = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "check_edit")
        .unwrap();

    assert_eq!(
        check["description"],
        "After you edit, compare the working tree with base, the session base or HEAD. Find stale callers, lost markers and HTTP registrations, and new members missing a shared convention. Findings show evidence and suggested tests and never block Stop. Run it before you say a change is done. Text shows 12 rows per shape section and 3 findings by default. The page limit is 200. The offset may exceed 200. Keep project_root and base fixed and restart at offset 0 after index changes."
    );
    let properties = check["inputSchema"]["properties"].as_object().unwrap();
    let mut names: Vec<&str> = properties.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, ["base", "limit", "offset", "project_root"]);
    assert_eq!(properties["base"]["type"], "string");
    assert_eq!(
        properties["base"]["description"],
        "Git revision to compare with (default: the session base, else HEAD)."
    );
    assert_eq!(check["inputSchema"]["required"], json!(["project_root"]));
}

#[test]
fn mcp_check_edit_keeps_findings_on_empty_and_paged_shape_reports() {
    let repo = marker_removal_repo();
    let root = repo.path();
    let cli = cli_stdout(root, &["check"]);
    let json = verification::run_cli(root, &["--json", "check"]);
    assert!(json.status.success());
    let report: Value = serde_json::from_slice(&json.stdout).unwrap();
    let last_subject = report["findings"][3]["subject"].as_str().unwrap();
    let mut session = McpSession::start(serve_command(root));

    let result = session.call("check_edit", json!({"project_root": root}));
    assert_ne!(result["isError"], true, "{result}");
    let text = result_text(&result);
    assert_eq!(text, cli);
    assert!(text.contains("no symbol changed shape"), "{text}");
    assert!(text.contains("Rating.Stars"), "{text}");
    assert!(text.contains("3 of 4"), "{text}");
    assert!(text.contains("offset 3"), "{text}");
    assert!(!text.contains(last_subject), "{text}");

    let page_cli = cli_stdout(root, &["check", "--offset", "3", "--limit", "1"]);
    let page = session.call(
        "check_edit",
        json!({"project_root": root, "offset": 3, "limit": 1}),
    );
    assert_ne!(page["isError"], true, "{page}");
    assert_eq!(result_text(&page), page_cli);
    assert!(result_text(&page).contains(last_subject), "{page}");
    assert!(
        result_text(&page).contains("observed marker_removed `Card.Title`"),
        "{page}"
    );
    assert!(!result_text(&page).contains("No linked test"), "{page}");
    assert!(
        !result_text(&page).contains("Tests to run (not run by this check)"),
        "{page}"
    );
    session.finish();
}

#[test]
fn route_loss_and_new_member_hint_match_across_explicit_checks_and_do_not_block() {
    let repo = code_kb_core::safe_tempdir();
    let root = repo.path();
    let api = "from flask import Flask\napp = Flask(__name__)\n@app.route('/preferences', methods=['GET', 'POST'])\ndef prefs(): return 'ok'\n";
    let peers = "class Options {\n    [Pure] public int One() => 1;\n    [Pure] public int Two() => 2;\n    [Pure] public int Three() => 3;\n}\n";
    git_in(root, &["init", "-q", "-b", "main"]);
    std::fs::write(root.join("api.py"), api).unwrap();
    std::fs::write(root.join("Options.cs"), peers).unwrap();
    git_in(root, &["add", "."]);
    git_in(root, &["commit", "-q", "-m", "base"]);
    std::fs::write(root.join("api.py"), api.replace(", 'POST'", "")).unwrap();
    std::fs::write(
        root.join("Options.cs"),
        peers.replace('}', "    public int Four() => 4;\n}"),
    )
    .unwrap();

    let output = verification::run_cli(root, &["--json", "check", "--fail-on-proven"]);
    assert_eq!(output.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let findings = report["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2, "{report:#}");
    assert_eq!(findings[0]["kind"], "missing_convention");
    assert_eq!(findings[0]["disposition"], "review", "{report:#}");
    assert_eq!(findings[0]["subject"], "Options.Four");
    assert_eq!(findings[1]["kind"], "registration_removed");
    assert_eq!(findings[1]["disposition"], "observed", "{report:#}");
    assert_eq!(findings[1]["before"], "POST /preferences");
    let cli = cli_stdout(root, &["check"]);
    let page_cli = cli_stdout(root, &["check", "--offset", "1", "--limit", "1"]);
    let mut session = McpSession::start(serve_command(root));
    let result = session.call("check_edit", json!({"project_root": root}));
    assert_ne!(result["isError"], true, "{result}");
    assert_eq!(result_text(&result), cli);
    assert!(cli.contains("3 of 3") && cli.contains("[Pure]"), "{cli}");
    assert!(
        cli.find("review missing_convention").unwrap()
            < cli.find("observed registration_removed").unwrap(),
        "{cli}"
    );
    let page = session.call(
        "check_edit",
        json!({"project_root": root, "offset": 1, "limit": 1}),
    );
    assert_ne!(page["isError"], true, "{page}");
    assert_eq!(result_text(&page), page_cli);
    assert!(
        result_text(&page).contains("observed registration_removed"),
        "{page}"
    );
    session.finish();
    assert_eq!(verification::stop_output(root), "");
}

fn git_in(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"])
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn committed_area_repo() -> tempfile::TempDir {
    let repo = code_kb_core::safe_tempdir();
    let root = repo.path();
    git_in(root, &["init", "-q", "-b", "main"]);
    for (path, source) in [
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        ),
        (
            "src/lib.rs",
            "pub mod geometry;\npub mod first;\npub mod second;\n",
        ),
        (
            "src/geometry.rs",
            "pub fn area(w: i32, h: i32) -> i32 {\n    w * h\n}\n",
        ),
        (
            "src/first.rs",
            "use crate::geometry::area;\n\npub fn first() -> i32 {\n    area(2, 3)\n}\n",
        ),
        (
            "src/second.rs",
            "use crate::geometry::area;\n\npub fn second() -> i32 {\n    area(4, 5)\n}\n",
        ),
    ] {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, source).unwrap();
    }
    git_in(root, &["add", "."]);
    git_in(root, &["commit", "-q", "-m", "base"]);
    cli_stdout(root, &["scan"]);
    repo
}

fn add_depth_parameter_to_area(root: &Path) {
    std::fs::write(
        root.join("src/geometry.rs"),
        "pub fn area(w: i32, h: i32, depth: i32) -> i32 {\n    w * h * depth\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/first.rs"),
        "use crate::geometry::area;\n\npub fn first() -> i32 {\n    area(2, 3, 1)\n}\n",
    )
    .unwrap();
}

#[test]
fn mcp_and_cli_print_byte_identical_check_text_for_the_same_call() {
    let repo = committed_area_repo();
    let root = repo.path();
    let base = git_in(root, &["rev-parse", "HEAD"]);

    let quiet_cli = cli_stdout(root, &["check"]);
    assert!(
        quiet_cli.contains("no symbol changed shape."),
        "{quiet_cli}"
    );

    add_depth_parameter_to_area(root);
    let default_cli = cli_stdout(root, &["check"]);
    let base_cli = cli_stdout(root, &["check", "--base", &base]);
    assert!(
        default_cli.contains("function `area` (src/geometry.rs): parameters 2 → 3"),
        "{default_cli}"
    );
    assert!(
        default_cli.contains("src/second.rs:4  `second`  passes 2 args; takes 3"),
        "{default_cli}"
    );

    let mut session = McpSession::start(serve_command(root));
    let default_mcp = session.call("check_edit", json!({"project_root": root}));
    let base_mcp = session.call("check_edit", json!({"project_root": root, "base": base}));
    assert_ne!(default_mcp["isError"], true, "{default_mcp}");
    assert_eq!(result_text(&default_mcp), default_cli);
    assert_eq!(result_text(&base_mcp), base_cli);
    session.finish();
}

#[test]
fn mcp_and_cli_name_a_revision_that_does_not_exist() {
    let repo = committed_area_repo();
    let root = repo.path();

    let mut session = McpSession::start(serve_command(root));
    let result = session.call(
        "check_edit",
        json!({"project_root": root, "base": "no-such-revision"}),
    );
    assert_eq!(result["isError"], true, "{result}");
    assert!(result_text(&result).contains("no-such-revision"));
    session.finish();

    let output = Command::new(env!("CARGO_BIN_EXE_code-kb"))
        .env(
            "CODE_KB_TELEMETRY_DIR",
            root.join(".code-kb/telemetry_test"),
        )
        .arg("--root")
        .arg(root)
        .args(["check", "--base", "no-such-revision"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no-such-revision"));
}

#[test]
fn cli_check_json_prints_the_whole_check() {
    let repo = committed_area_repo();
    let root = repo.path();
    add_depth_parameter_to_area(root);

    let check: Value = serde_json::from_str(&cli_stdout(root, &["--json", "check"])).unwrap();
    assert_eq!(check["source"], "head");
    assert_eq!(check["files_changed"], 2);
    let change = &check["changes"][0];
    assert_eq!(change["display"], "area");
    assert_eq!(change["change"], "parameters 2 → 3");
    assert_eq!(change["in_diff"][0]["path"], "src/first.rs");
    let outside: Vec<&Value> = ["proven", "likely"]
        .iter()
        .flat_map(|label| change[label].as_array().unwrap())
        .collect();
    assert_eq!(outside.len(), 1);
    assert_eq!(outside[0]["path"], "src/second.rs");
    assert!(check["diff_hash"].as_str().is_some_and(|h| !h.is_empty()));
}

#[test]
fn test_mcp_tools_list_asks_claude_to_load_every_code_tool_at_start() {
    let repo = setup_test_repo();
    let mut session = McpSession::start(serve_command(repo.path()));

    let listed = session.request("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), TOOLS.len());
    for tool in tools {
        assert_eq!(
            &tool["_meta"]["anthropic/alwaysLoad"],
            &json!(true),
            "{tool}"
        );
    }
}

#[test]
fn test_mcp_call_without_project_root_asks_for_the_absolute_project_path() {
    let repo = setup_test_repo();
    let mut session = McpSession::start(serve_command(repo.path()));

    for arguments in [
        json!({"query": "Workspace"}),
        json!({"query": "Workspace", "project_root": "  "}),
    ] {
        let result = session.call("lookup_symbol", arguments);
        assert_eq!(result["isError"], true, "{result}");
        assert_eq!(result_text(&result), MISSING_PROJECT_ROOT);
    }
}

#[test]
fn test_mcp_relative_project_root_is_an_error() {
    let repo = setup_test_repo();
    let mut session = McpSession::start(serve_command(repo.path()));

    let result = session.call(
        "lookup_symbol",
        json!({"query": "Workspace", "project_root": "src"}),
    );
    assert_eq!(result["isError"], true, "{result}");
    assert_eq!(
        result_text(&result),
        "project_root 'src' is a relative path. Pass the absolute path of the project or git worktree you are working in as project_root."
    );
}

#[test]
fn test_mcp_project_root_subfolder_answers_from_the_enclosing_project() {
    let launch = fixture_repo("Alpha");
    let target = fixture_repo("Beta");
    let mut session = McpSession::start(serve_command(launch.path()));

    let result = session.call(
        "lookup_symbol",
        json!({"query": "Beta", "project_root": target.path().join("src")}),
    );
    assert_ne!(result["isError"], true, "{result}");
    assert!(result_text(&result).contains("struct `Beta` ["), "{result}");
}

#[test]
fn test_mcp_file_uri_project_root_answers_from_that_project() {
    let launch = fixture_repo("Alpha");
    let target = fixture_repo("Beta");
    let mut session = McpSession::start(serve_command(launch.path()));

    let arguments = json!({"query": "Beta", "project_root": file_uri(target.path())});
    let deadline = Instant::now() + Duration::from_secs(60);
    let result = loop {
        let result = session.call("lookup_symbol", arguments.clone());
        if !result_text(&result).starts_with("Indexing ") {
            break result;
        }
        assert!(Instant::now() < deadline, "{result}");
    };
    assert_ne!(result["isError"], true, "{result}");
    assert!(result_text(&result).contains("struct `Beta` ["), "{result}");
}

#[test]
fn test_mcp_unindexed_project_root_starts_indexing_and_answers_later() {
    let launch = setup_test_repo();
    let target = tempfile::tempdir().unwrap();
    std::fs::write(
        target.path().join("Cargo.toml"),
        "[package]\nname = \"fresh\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(target.path().join("src")).unwrap();
    std::fs::write(
        target.path().join("src").join("lib.rs"),
        "pub fn freshly_indexed() {}\n",
    )
    .unwrap();
    let mut command = serve_command(launch.path());
    command.env("CODE_KB_INDEX_WAIT_MS", "0");
    let mut session = McpSession::start(command);
    let arguments = json!({"query": "freshly_indexed", "project_root": target.path()});

    let first = session.call("lookup_symbol", arguments.clone());
    assert_ne!(first["isError"], true, "{first}");
    assert_eq!(
        result_text(&first),
        format!(
            "Indexing {} started; call again in a few seconds.",
            canonical_root(target.path()).display()
        )
    );

    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let later = session.call("lookup_symbol", arguments.clone());
        if result_text(&later).contains("function `freshly_indexed` [") {
            break;
        }
        assert!(Instant::now() < deadline, "{later}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn test_mcp_filesystem_root_project_root_is_refused() {
    let launch = setup_test_repo();
    let filesystem_root = launch.path().ancestors().last().unwrap().to_path_buf();
    let mut session = McpSession::start(serve_command(launch.path()));

    let result = session.call(
        "file_skeleton",
        json!({"project_root": filesystem_root, "file_path": "src"}),
    );
    assert_eq!(result["isError"], true, "{result}");
    assert!(
        result_text(&result).contains("is refused: it is a filesystem root"),
        "{result}"
    );
}

#[test]
fn test_mcp_home_directory_project_root_is_refused_without_creating_an_index() {
    let launch = setup_test_repo();
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("package.json"), "{}\n").unwrap();
    let mut command = serve_command(launch.path());
    command
        .env("HOME", home.path())
        .env("USERPROFILE", home.path());
    let mut session = McpSession::start(command);

    let result = session.call(
        "file_skeleton",
        json!({"project_root": home.path(), "file_path": "src"}),
    );
    assert_eq!(result["isError"], true, "{result}");
    assert!(
        result_text(&result).contains("is refused: it is the home directory"),
        "{result}"
    );
    assert!(!home.path().join(".code-kb").exists());
}

#[test]
fn test_mcp_serve_launched_in_the_home_directory_does_not_index_it() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("package.json"), "{}\n").unwrap();
    let project = setup_test_repo();
    let telemetry = tempfile::tempdir().unwrap();
    let mut command = serve_command(home.path());
    command
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("CODE_KB_TELEMETRY_DIR", telemetry.path())
        .env_remove("RUST_LOG");
    let mut session = McpSession::start(command);

    let result = session.call(
        "lookup_symbol",
        json!({"query": "Workspace", "project_root": project.path()}),
    );
    assert!(
        result_text(&result).contains("struct `Workspace` ["),
        "{result}"
    );
    session.finish();

    let log = launch_log(telemetry.path());
    assert!(log.contains("Startup index skipped"), "{log}");
    assert!(!log.contains("running automatic initial scan"), "{log}");
    assert!(!home.path().join(".code-kb").exists());
}

#[test]
fn test_mcp_serve_launched_in_a_project_under_a_dotfiles_home_prewarms_that_project() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".git")).unwrap();
    let app = home.path().join("work").join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(app.join("src").join("lib.rs"), "pub struct DotfilesApp;\n").unwrap();
    let telemetry = tempfile::tempdir().unwrap();
    let mut command = serve_command(&app.join("src"));
    command
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("CODE_KB_TELEMETRY_DIR", telemetry.path())
        .env("CODE_KB_INDEX_WAIT_MS", "60000")
        .env_remove("RUST_LOG");
    let mut session = McpSession::start(command);

    let result = session.call(
        "lookup_symbol",
        json!({"query": "DotfilesApp", "project_root": app}),
    );
    assert!(
        result_text(&result).contains("struct `DotfilesApp` ["),
        "{result}"
    );
    session.finish();

    let log = launch_log(&app);
    assert!(!log.contains("Startup index skipped"), "{log}");
    assert!(log.contains("running automatic initial scan"), "{log}");
    assert!(!home.path().join(".code-kb").join("artifact.db").exists());
}

#[test]
fn test_mcp_absolute_path_outside_project_root_is_an_error_that_changes_nothing() {
    let launch = fixture_repo("Alpha");
    let other = fixture_repo("Beta");
    let mut session = McpSession::start(serve_command(launch.path()));
    let outside = other
        .path()
        .join("src")
        .join("workspace.rs")
        .to_string_lossy()
        .to_string();

    let refused = session.call(
        "file_skeleton",
        json!({"file_path": outside, "project_root": launch.path()}),
    );
    assert_eq!(refused["isError"], true, "{refused}");
    assert_eq!(
        result_text(&refused),
        format!(
            "Path '{outside}' is outside project_root '{}'. Pass a path inside project_root, or change project_root to the project that holds the path.",
            canonical_root(launch.path()).display()
        )
    );

    let next = session.call(
        "lookup_symbol",
        json!({"query": "Alpha", "project_root": launch.path()}),
    );
    assert!(result_text(&next).contains("struct `Alpha` ["), "{next}");
}

#[test]
fn test_mcp_pinned_db_serves_only_the_launch_root() {
    let launch = fixture_repo("Alpha");
    let other = fixture_repo("Beta");
    let pin_dir = tempfile::tempdir().unwrap();
    let pinned = pin_dir.path().join("pinned.db");
    std::fs::copy(launch.path().join(".code-kb").join("artifact.db"), &pinned).unwrap();
    let mut command = serve_command(launch.path());
    command.arg("--db").arg(&pinned);
    let mut session = McpSession::start(command);

    let launch_answer = session.call(
        "lookup_symbol",
        json!({"query": "Alpha", "project_root": launch.path()}),
    );
    assert!(
        result_text(&launch_answer).contains("struct `Alpha` ["),
        "{launch_answer}"
    );
    let pinned_bytes = std::fs::read(&pinned).unwrap();

    let other_answer = session.call(
        "lookup_symbol",
        json!({"query": "Beta", "project_root": other.path()}),
    );
    assert!(
        result_text(&other_answer).contains("struct `Beta` ["),
        "{other_answer}"
    );
    assert_eq!(std::fs::read(&pinned).unwrap(), pinned_bytes);
}

#[test]
fn test_mcp_symbol_id_from_lookup_resolves_in_get_symbol_body_for_the_same_project_root() {
    let launch = fixture_repo("Alpha");
    let target = fixture_repo("Beta");
    let mut session = McpSession::start(serve_command(launch.path()));

    let lookup = session.call(
        "lookup_symbol",
        json!({"query": "Beta", "project_root": target.path()}),
    );
    let lookup_text = result_text(&lookup);
    let symbol_id = lookup_text
        .lines()
        .find_map(|line| line.split_once("id=").map(|(_, id)| id.trim().to_string()))
        .unwrap_or_else(|| panic!("{lookup_text}"));

    let body = session.call(
        "get_symbol_body",
        json!({"symbol_id": symbol_id, "project_root": target.path()}),
    );
    assert_ne!(body["isError"], true, "{body}");
    assert!(result_text(&body).contains("pub struct Beta"), "{body}");
}

#[test]
fn test_mcp_telemetry_records_the_launch_root_for_a_refused_call_and_the_resolved_root_otherwise() {
    let launch = fixture_repo("Alpha");
    let target = fixture_repo("Beta");
    let telemetry = tempfile::tempdir().unwrap();
    let mut command = serve_command(launch.path());
    command.env("CODE_KB_TELEMETRY_DIR", telemetry.path());
    let mut session = McpSession::start(command);

    session.call(
        "lookup_symbol",
        json!({"query": "Beta", "project_root": target.path()}),
    );
    session.call("lookup_symbol", json!({"query": "Beta"}));

    let conn = code_kb_core::Connection::open(telemetry.path().join("telemetry.db")).unwrap();
    let rows = conn
        .prepare(
            "SELECT outcome, workspace_root FROM tool_telemetry
             WHERE tool = 'lookup_symbol' ORDER BY rowid",
        )
        .unwrap()
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        rows,
        vec![
            (
                "ok".to_string(),
                code_kb_core::to_forward_slash(&canonical_root(target.path()))
            ),
            (
                "error".to_string(),
                code_kb_core::to_forward_slash(&canonical_root(launch.path()))
            ),
        ]
    );
    let clients = conn
        .prepare("SELECT client FROM tool_telemetry WHERE tool = 'lookup_symbol'")
        .unwrap()
        .query_map([], |row| row.get::<_, Option<String>>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(clients, vec![Some("project-root-test".to_string()); 2]);
}

fn markerless_folder(source: &str) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join("src")).unwrap();
    std::fs::write(folder.path().join("src").join("lib.rs"), source).unwrap();
    folder
}

fn cli_scan(root: &Path, db: Option<&Path>, telemetry_dir: &Path) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_code-kb"));
    command
        .env("CODE_KB_TELEMETRY_DIR", telemetry_dir)
        .arg("--root")
        .arg(root);
    if let Some(db) = db {
        command.arg("--db").arg(db);
    }
    let scanned = command.arg("scan").output().unwrap();
    assert!(scanned.status.success(), "{scanned:?}");
}

#[test]
fn test_mcp_pinned_db_is_the_index_of_a_markerless_launch_root() {
    let folder = markerless_folder("pub fn pinned_only() {}\n");
    let telemetry = tempfile::tempdir().unwrap();
    let pin_dir = tempfile::tempdir().unwrap();
    let pinned = pin_dir.path().join("pinned.db");
    cli_scan(folder.path(), Some(&pinned), telemetry.path());
    let mut command = serve_command(folder.path());
    command
        .env("CODE_KB_TELEMETRY_DIR", telemetry.path())
        .arg("--db")
        .arg(&pinned);
    let mut session = McpSession::start(command);

    let result = session.call(
        "lookup_symbol",
        json!({"query": "pinned_only", "project_root": folder.path()}),
    );
    assert_ne!(result["isError"], true, "{result}");
    assert!(
        result_text(&result).contains("function `pinned_only` ["),
        "{result}"
    );
    assert!(!folder.path().join(".code-kb").join("artifact.db").exists());
}

#[test]
fn test_mcp_markerless_launch_root_without_a_pinned_db_is_refused() {
    let folder = markerless_folder("pub fn unpinned() {}\n");
    let telemetry = tempfile::tempdir().unwrap();
    let mut command = serve_command(folder.path());
    command.env("CODE_KB_TELEMETRY_DIR", telemetry.path());
    let mut session = McpSession::start(command);

    let result = session.call(
        "lookup_symbol",
        json!({"query": "unpinned", "project_root": folder.path()}),
    );
    assert_eq!(result["isError"], true, "{result}");
    assert!(
        result_text(&result).contains(code_kb_core::workspace::NO_PROJECT_MARKER_REASON),
        "{result}"
    );
}

#[test]
fn test_mcp_launch_root_indexed_during_the_session_is_reconciled_on_first_use() {
    let folder = markerless_folder("pub fn indexed_by_cli() {}\n");
    let telemetry = tempfile::tempdir().unwrap();
    let mut command = serve_command(folder.path());
    command
        .env("CODE_KB_TELEMETRY_DIR", telemetry.path())
        .env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);
    cli_scan(folder.path(), None, telemetry.path());
    std::fs::write(
        folder.path().join("src").join("offline.rs"),
        "pub fn added_after_the_scan() {}\n",
    )
    .unwrap();

    let result = session.call(
        "lookup_symbol",
        json!({"query": "added_after_the_scan", "project_root": folder.path()}),
    );
    assert_ne!(result["isError"], true, "{result}");
    assert!(
        result_text(&result).contains("function `added_after_the_scan` ["),
        "{result}"
    );
}

#[test]
fn test_mcp_path_in_a_nested_worktree_is_refused_without_indexing_it() {
    let main = fixture_repo("Alpha");
    let worktree = main.path().join(".claude").join("worktrees").join("x");
    std::fs::create_dir_all(worktree.join("src")).unwrap();
    std::fs::write(
        worktree.join(".git"),
        "gitdir: /nonexistent/main/.git/worktrees/x\n",
    )
    .unwrap();
    std::fs::write(
        worktree.join("src").join("a.rs"),
        "pub fn worktree_only() {}\n",
    )
    .unwrap();
    let mut session = McpSession::start(serve_command(main.path()));
    let main_ready = session.call(
        "lookup_symbol",
        json!({"project_root": main.path(), "query": "Alpha"}),
    );
    assert_ne!(main_ready["isError"], true, "{main_ready}");
    assert!(result_text(&main_ready).contains("Alpha"));
    let nested = canonical_root(&worktree);
    let root = canonical_root(main.path());
    let worktree_file = worktree
        .join("src")
        .join("a.rs")
        .to_string_lossy()
        .to_string();
    let worktree_src = worktree.join("src").to_string_lossy().to_string();
    let relative_file = ".claude/worktrees/x/src/a.rs".to_string();

    for (tool, path, arguments) in [
        (
            "file_skeleton",
            &worktree_file,
            json!({"project_root": main.path(), "file_path": worktree_file}),
        ),
        (
            "file_skeleton",
            &relative_file,
            json!({"project_root": main.path(), "file_path": relative_file}),
        ),
        (
            "lookup_symbol",
            &worktree_src,
            json!({"project_root": main.path(), "query": "worktree_only", "path": worktree_src}),
        ),
    ] {
        let result = session.call(tool, arguments);
        assert_eq!(result["isError"], true, "{tool}: {result}");
        assert_eq!(
            result_text(&result),
            format!(
                "Path '{path}' belongs to the nested project '{}', not to project_root '{}'. Pass '{}' as project_root.",
                nested.display(),
                root.display(),
                nested.display()
            ),
            "{tool}"
        );
    }

    let conn =
        code_kb_core::open_read_only(&main.path().join(".code-kb").join("artifact.db")).unwrap();
    let nested_rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM files WHERE path LIKE '.claude/%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(nested_rows, 0);
}

#[test]
fn test_mcp_file_written_after_an_unwaited_prepare_reaches_the_index() {
    let launch = setup_test_repo();
    let target = cargo_project("pub fn first_indexed() {}\n");
    let mut command = serve_command(launch.path());
    command.env("CODE_KB_INDEX_WAIT_MS", "0");
    let mut session = McpSession::start(command);
    let arguments = json!({"query": "written_later", "project_root": target.path()});

    let first = session.call("lookup_symbol", arguments.clone());
    assert!(result_text(&first).starts_with("Indexing "), "{first}");
    let db = target.path().join(".code-kb").join("artifact.db");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !db.exists() {
        assert!(Instant::now() < deadline, "the index was never created");
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_secs(3));
    std::fs::write(
        target.path().join("src").join("later.rs"),
        "pub fn written_later() {}\n",
    )
    .unwrap();

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let later = session.call("lookup_symbol", arguments.clone());
        if result_text(&later).contains("function `written_later` [") {
            break;
        }
        assert!(Instant::now() < deadline, "{later}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn test_mcp_indexing_answer_records_no_token_savings() {
    let launch = setup_test_repo();
    let target =
        cargo_project(&"// a long source line that makes the file a large baseline\n".repeat(200));
    let telemetry = tempfile::tempdir().unwrap();
    let mut command = serve_command(launch.path());
    command
        .env("CODE_KB_TELEMETRY_DIR", telemetry.path())
        .env("CODE_KB_INDEX_WAIT_MS", "0");
    let mut session = McpSession::start(command);

    let result = session.call(
        "file_skeleton",
        json!({"project_root": target.path(), "file_path": "src/lib.rs"}),
    );
    assert!(result_text(&result).starts_with("Indexing "), "{result}");

    let conn = code_kb_core::Connection::open(telemetry.path().join("telemetry.db")).unwrap();
    let savings = conn
        .query_row(
            "SELECT est_tokens_saved, est_tokens_saved_known FROM tool_telemetry
             WHERE tool = 'file_skeleton'",
            [],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .unwrap();
    assert_eq!(savings, (0, 0));
}

#[cfg(unix)]
#[test]
fn test_mcp_failed_initial_scan_is_retried_on_the_next_call() {
    let launch = setup_test_repo();
    let target = cargo_project("pub fn scanned_on_retry() {}\n");
    let tools = tempfile::tempdir().unwrap();
    let marker = tools.path().join("fail-scan");
    let wrapper = extractor_wrapper(
        tools.path(),
        &format!(
            "if [ -e '{marker}' ]; then echo 'simulated scan failure' >&2; exit 2; fi",
            marker = marker.display()
        ),
    );
    let mut command = serve_command(launch.path());
    command
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);
    let launch_ready = session.call(
        "lookup_symbol",
        json!({"query": "Workspace", "project_root": launch.path()}),
    );
    assert_ne!(launch_ready["isError"], true, "{launch_ready}");
    assert!(result_text(&launch_ready).contains("Workspace"));

    std::fs::write(&marker, "fail").unwrap();
    let arguments = json!({"query": "scanned_on_retry", "project_root": target.path()});

    let first = session.call("lookup_symbol", arguments.clone());
    assert_eq!(first["isError"], true, "{first}");
    let first_text = result_text(&first);
    assert!(
        first_text.starts_with(&format!(
            "Initial scan of '{}' failed: ",
            canonical_root(target.path()).display()
        )),
        "{first_text}"
    );
    assert!(
        first_text.contains("simulated scan failure"),
        "{first_text}"
    );
    assert!(
        first_text.ends_with("; it will be retried on the next tool call."),
        "{first_text}"
    );
    std::fs::remove_file(&marker).unwrap();

    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let later = session.call("lookup_symbol", arguments.clone());
        if result_text(&later).contains("function `scanned_on_retry` [") {
            break;
        }
        assert!(Instant::now() < deadline, "{later}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(unix)]
#[test]
fn test_mcp_version_check_failure_does_not_answer_from_the_existing_index() {
    let launch = setup_test_repo();
    let target = cargo_project("pub fn version_guard_symbol() {}\n");
    let telemetry = tempfile::tempdir().unwrap();
    cli_scan(target.path(), None, telemetry.path());
    let db_path = target.path().join(".code-kb/artifact.db");
    let conn = code_kb_core::Connection::open(&db_path).unwrap();
    conn.execute(
        "UPDATE artifact_metadata SET value = '0.0.1' WHERE key = 'binary_version'",
        [],
    )
    .unwrap();
    drop(conn);

    let tools = tempfile::tempdir().unwrap();
    let active_marker = tools.path().join("fail-version-rebuild");
    let failure_record = tools.path().join("failed-scan");
    std::fs::write(&active_marker, "fail").unwrap();
    let wrapper =
        extractor_wrapper_with_scan_failure(tools.path(), &active_marker, &failure_record);
    let mut command = serve_command(launch.path());
    command
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);
    let arguments = json!({
        "project_root": target.path(),
        "query": "version_guard_symbol"
    });

    for _ in 0..2 {
        let failed = session.call("lookup_symbol", arguments.clone());
        let text = result_text(&failed);
        assert_eq!(failed["isError"], true, "{failed}");
        assert!(text.contains(&canonical_root(target.path()).display().to_string()));
        assert!(
            text.contains("controlled version rebuild failure"),
            "{text}"
        );
        assert!(text.contains("retried"), "{text}");
        assert!(
            !text.contains("function `version_guard_symbol` ["),
            "{text}"
        );
    }

    std::fs::remove_file(active_marker).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let recovered = session.call("lookup_symbol", arguments.clone());
        if result_text(&recovered).contains("function `version_guard_symbol` [") {
            assert_ne!(recovered["isError"], true, "{recovered}");
            break;
        }
        assert_eq!(recovered["isError"], true, "{recovered}");
        assert!(Instant::now() < deadline, "{recovered}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(unix)]
#[test]
fn test_mcp_offline_update_and_delete_failures_return_errors_and_retry() {
    let launch = setup_test_repo();
    let update_project = cargo_project("pub fn old_update_symbol() {}\n");
    let delete_project = cargo_project("pub fn deleted_symbol() {}\n");
    let healthy_project = cargo_project("pub fn healthy_symbol() {}\n");
    let offline_project = cargo_project("pub fn old_offline_symbol() {}\n");
    std::fs::write(
        offline_project.path().join("src/removed.rs"),
        "pub fn offline_deleted_symbol() {}\n",
    )
    .unwrap();
    let telemetry = tempfile::tempdir().unwrap();
    cli_scan(update_project.path(), None, telemetry.path());
    cli_scan(delete_project.path(), None, telemetry.path());
    cli_scan(healthy_project.path(), None, telemetry.path());
    cli_scan(offline_project.path(), None, telemetry.path());
    std::fs::write(
        offline_project.path().join("src/lib.rs"),
        "pub fn new_offline_symbol() {}\n",
    )
    .unwrap();
    std::fs::remove_file(offline_project.path().join("src/removed.rs")).unwrap();

    let tools = tempfile::tempdir().unwrap();
    let active_marker = tools.path().join("fail-refresh");
    let failure_record = tools.path().join("failed-path");
    let update_root = canonical_root(update_project.path());
    let offline_root = canonical_root(offline_project.path());
    let scan_roots = [update_root.as_path(), offline_root.as_path()];
    let wrapper = extractor_wrapper_with_failures_and_scans(
        tools.path(),
        &active_marker,
        &failure_record,
        &[("update", "src/lib.rs"), ("delete", "src/lib.rs")],
        &scan_roots,
    );
    let mut command = serve_command(launch.path());
    command
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);

    let update_ready = session.call(
        "lookup_symbol",
        json!({
            "query": "old_update_symbol",
            "project_root": update_project.path()
        }),
    );
    assert_ne!(update_ready["isError"], true, "{update_ready}");
    assert!(result_text(&update_ready).contains("function `old_update_symbol` ["));
    std::fs::write(&active_marker, "fail").unwrap();
    std::fs::write(
        update_project.path().join("src/lib.rs"),
        "pub fn new_update_symbol() {}\n",
    )
    .unwrap();
    std::fs::write(
        update_project.path().join("src/another.rs"),
        "pub fn another_update_symbol() {}\n",
    )
    .unwrap();
    let update_deadline = Instant::now() + Duration::from_secs(20);
    while !failure_record.exists() {
        assert!(
            Instant::now() < update_deadline,
            "watcher did not attempt the failed update"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    let update_arguments = json!({
        "query": "old_update_symbol",
        "project_root": update_project.path()
    });
    let failed_update = call_until_error(&mut session, &update_arguments, update_deadline);
    let update_text = result_text(&failed_update);
    assert_eq!(failed_update["isError"], true, "{failed_update}");
    assert!(update_text.contains(&canonical_root(update_project.path()).display().to_string()));
    assert!(
        update_text.contains("controlled incremental failure"),
        "{update_text}"
    );
    assert!(update_text.contains("code-kb scan --root"), "{update_text}");
    assert!(
        !update_text.contains("`old_update_symbol` ["),
        "{update_text}"
    );
    loop {
        let update_conn =
            code_kb_core::open_read_only(&update_project.path().join(".code-kb/artifact.db"))
                .unwrap();
        let another_exists = code_kb_core::get_symbol_by_name(
            &update_conn,
            "another_update_symbol",
            Some("src/another.rs"),
        )
        .unwrap()
        .is_some();
        drop(update_conn);
        if another_exists {
            break;
        }
        assert!(
            Instant::now() < update_deadline,
            "unrelated file update did not complete"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let update_conn =
        code_kb_core::open_read_only(&update_project.path().join(".code-kb/artifact.db")).unwrap();
    assert!(
        code_kb_core::get_symbol_by_name(
            &update_conn,
            "another_update_symbol",
            Some("src/another.rs")
        )
        .unwrap()
        .is_some()
    );
    assert!(
        code_kb_core::get_symbol_by_name(&update_conn, "old_update_symbol", Some("src/lib.rs"))
            .unwrap()
            .is_some()
    );
    assert!(
        code_kb_core::get_symbol_by_name(&update_conn, "new_update_symbol", Some("src/lib.rs"))
            .unwrap()
            .is_none()
    );
    drop(update_conn);

    let repeated_update = session.call("lookup_symbol", update_arguments.clone());
    assert_eq!(repeated_update["isError"], true, "{repeated_update}");

    let healthy = session.call(
        "lookup_symbol",
        json!({
            "query": "healthy_symbol",
            "project_root": healthy_project.path()
        }),
    );
    assert_ne!(healthy["isError"], true, "{healthy}");
    assert!(result_text(&healthy).contains("function `healthy_symbol` ["));

    if failure_record.exists() {
        std::fs::remove_file(&failure_record).unwrap();
    }
    let delete_ready = session.call(
        "lookup_symbol",
        json!({
            "query": "deleted_symbol",
            "project_root": delete_project.path()
        }),
    );
    assert_ne!(delete_ready["isError"], true, "{delete_ready}");
    assert!(result_text(&delete_ready).contains("function `deleted_symbol` ["));
    std::fs::remove_file(delete_project.path().join("src/lib.rs")).unwrap();
    let delete_deadline = Instant::now() + Duration::from_secs(20);
    while !failure_record.exists() {
        assert!(
            Instant::now() < delete_deadline,
            "watcher did not attempt the failed delete"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let failed_delete = call_until_error(
        &mut session,
        &json!({
            "query": "deleted_symbol",
            "project_root": delete_project.path()
        }),
        delete_deadline,
    );
    let delete_text = result_text(&failed_delete);
    assert_eq!(failed_delete["isError"], true, "{failed_delete}");
    assert!(delete_text.contains(&canonical_root(delete_project.path()).display().to_string()));
    assert!(
        delete_text.contains("controlled incremental failure"),
        "{delete_text}"
    );
    assert!(delete_text.contains("code-kb scan --root"), "{delete_text}");

    let still_failed_update = session.call("lookup_symbol", update_arguments.clone());
    assert_eq!(
        still_failed_update["isError"], true,
        "{still_failed_update}"
    );

    if failure_record.exists() {
        std::fs::remove_file(&failure_record).unwrap();
    }
    let offline_arguments = json!({
        "query": "new_offline_symbol",
        "project_root": offline_project.path()
    });
    let offline_failure = session.call("lookup_symbol", offline_arguments.clone());
    let offline_text = result_text(&offline_failure);
    assert_eq!(offline_failure["isError"], true, "{offline_failure}");
    assert!(
        offline_text.contains(&offline_root.display().to_string()),
        "{offline_text}"
    );
    assert!(
        offline_text.contains("controlled offline scan failure"),
        "{offline_text}"
    );
    assert!(failure_record.exists());
    let offline_conn =
        code_kb_core::open_read_only(&offline_project.path().join(".code-kb/artifact.db")).unwrap();
    assert!(
        code_kb_core::get_symbol_by_name(&offline_conn, "old_offline_symbol", Some("src/lib.rs"))
            .unwrap()
            .is_some()
    );
    assert!(
        code_kb_core::get_symbol_by_name(
            &offline_conn,
            "offline_deleted_symbol",
            Some("src/removed.rs")
        )
        .unwrap()
        .is_some()
    );
    assert!(
        code_kb_core::get_symbol_by_name(&offline_conn, "new_offline_symbol", Some("src/lib.rs"))
            .unwrap()
            .is_none()
    );
    drop(offline_conn);

    std::fs::remove_file(&active_marker).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let recovered = session.call("lookup_symbol", update_arguments.clone());
        if result_text(&recovered).contains("function `new_update_symbol` [") {
            assert_ne!(recovered["isError"], true, "{recovered}");
            break;
        }
        assert_eq!(recovered["isError"], true, "{recovered}");
        assert!(Instant::now() < deadline, "{recovered}");
        std::thread::sleep(Duration::from_millis(100));
    }

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let deleted = session.call(
            "lookup_symbol",
            json!({
                "query": "deleted_symbol",
                "project_root": delete_project.path()
            }),
        );
        if deleted["isError"] != true {
            assert!(
                !result_text(&deleted).contains("function `deleted_symbol` ["),
                "{}",
                result_text(&deleted)
            );
            break;
        }
        assert!(Instant::now() < deadline, "{deleted}");
        std::thread::sleep(Duration::from_millis(100));
    }

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let recovered = session.call("lookup_symbol", offline_arguments.clone());
        if result_text(&recovered).contains("function `new_offline_symbol` [") {
            assert_ne!(recovered["isError"], true, "{recovered}");
            break;
        }
        assert_eq!(recovered["isError"], true, "{recovered}");
        assert!(Instant::now() < deadline, "{recovered}");
        std::thread::sleep(Duration::from_millis(100));
    }
    let offline_deleted = session.call(
        "lookup_symbol",
        json!({
            "query": "offline_deleted_symbol",
            "project_root": offline_project.path()
        }),
    );
    assert_ne!(offline_deleted["isError"], true, "{offline_deleted}");
    assert!(!result_text(&offline_deleted).contains("function `offline_deleted_symbol` ["));
}

#[cfg(unix)]
#[test]
fn test_mcp_watcher_failure_stays_pending_through_unrelated_successful_event() {
    let launch = setup_test_repo();
    let target = cargo_project("pub fn original_symbol() {}\n");
    let telemetry = tempfile::tempdir().unwrap();
    cli_scan(target.path(), None, telemetry.path());

    let tools = tempfile::tempdir().unwrap();
    let active_marker = tools.path().join("fail-refresh");
    let failure_record = tools.path().join("failed-path");
    std::fs::write(&active_marker, "fail").unwrap();
    let wrapper = extractor_wrapper_with_failures(
        tools.path(),
        &active_marker,
        &failure_record,
        &[("update", "src/lib.rs")],
    );
    let mut command = serve_command(launch.path());
    command
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);
    let target_root = target.path();
    let initial = session.call(
        "lookup_symbol",
        json!({"query": "original_symbol", "project_root": target_root}),
    );
    assert_ne!(initial["isError"], true, "{initial}");

    std::fs::write(
        target_root.join("src/lib.rs"),
        "pub fn latest_symbol_after_retry() {}\n",
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !failure_record.exists() {
        assert!(
            Instant::now() < deadline,
            "watcher did not attempt the failed update"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    std::fs::write(
        target_root.join("src/other.rs"),
        "pub fn unrelated_symbol() {}\n",
    )
    .unwrap();
    let db_path = target_root.join(".code-kb/artifact.db");
    loop {
        let conn = code_kb_core::open_read_only(&db_path).unwrap();
        if code_kb_core::get_symbol_by_name(&conn, "unrelated_symbol", Some("src/other.rs"))
            .unwrap()
            .is_some()
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "unrelated watcher update did not complete"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    let pending = session.call(
        "lookup_symbol",
        json!({"query": "unrelated_symbol", "project_root": target_root}),
    );
    assert_eq!(pending["isError"], true, "{pending}");
    assert!(result_text(&pending).contains("controlled incremental failure"));

    std::fs::remove_file(&active_marker).unwrap();
    let recovered = session.call(
        "lookup_symbol",
        json!({"query": "latest_symbol_after_retry", "project_root": target_root}),
    );
    assert_ne!(recovered["isError"], true, "{recovered}");
    assert!(result_text(&recovered).contains("function `latest_symbol_after_retry` ["));
}

#[cfg(unix)]
#[test]
fn test_mcp_watcher_runs_a_failing_update_once_per_refresh() {
    let launch = setup_test_repo();
    let target = cargo_project("pub fn original_symbol() {}\n");
    let telemetry = tempfile::tempdir().unwrap();
    cli_scan(target.path(), None, telemetry.path());

    let tools = tempfile::tempdir().unwrap();
    let active_marker = tools.path().join("fail-refresh");
    let failure_record = tools.path().join("failed-path");
    std::fs::write(&active_marker, "fail").unwrap();
    let wrapper = extractor_wrapper_with_failures(
        tools.path(),
        &active_marker,
        &failure_record,
        &[("update", "src/lib.rs")],
    );
    let mut command = serve_command(launch.path());
    command
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "60000")
        .env_remove("RUST_LOG");
    let mut session = McpSession::start(command);
    let target_root = target.path();
    let initial = session.call(
        "lookup_symbol",
        json!({"query": "original_symbol", "project_root": target_root}),
    );
    assert_ne!(initial["isError"], true, "{initial}");

    std::fs::write(
        target_root.join("src/lib.rs"),
        "pub fn changed_symbol() {}\n",
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !failure_record.exists() {
        assert!(
            Instant::now() < deadline,
            "watcher did not attempt the failed update"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    std::fs::write(
        target_root.join("src/other.rs"),
        "pub fn unrelated_symbol() {}\n",
    )
    .unwrap();
    let db_path = target_root.join(".code-kb/artifact.db");
    loop {
        let conn = code_kb_core::open_read_only(&db_path).unwrap();
        if code_kb_core::get_symbol_by_name(&conn, "unrelated_symbol", Some("src/other.rs"))
            .unwrap()
            .is_some()
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "unrelated watcher update did not complete"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    session.finish();

    let attempts = std::fs::read_to_string(&failure_record).unwrap();
    let failed_refreshes = launch_log(launch.path())
        .lines()
        .filter(|line| line.contains("Failed to refresh 'src/lib.rs' from watcher"))
        .count();
    assert!(failed_refreshes > 0, "{attempts}");
    assert_eq!(attempts.lines().count(), failed_refreshes, "{attempts}");
}

#[cfg(unix)]
#[test]
fn test_mcp_switching_back_reuses_the_running_prepare() {
    let launch = setup_test_repo();
    let target = cargo_project("pub fn slow_scan() {}\n");
    let tools = tempfile::tempdir().unwrap();
    let wrapper = extractor_wrapper(tools.path(), "sleep 1");
    let mut command = serve_command(launch.path());
    command
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "0")
        .env_remove("RUST_LOG");
    let mut session = McpSession::start(command);
    let arguments = json!({"query": "slow_scan", "project_root": target.path()});

    let first = session.call("lookup_symbol", arguments.clone());
    assert!(result_text(&first).starts_with("Indexing "), "{first}");
    session.call(
        "lookup_symbol",
        json!({"query": "Workspace", "project_root": launch.path()}),
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let later = session.call("lookup_symbol", arguments.clone());
        if result_text(&later).contains("function `slow_scan` [") {
            break;
        }
        assert!(Instant::now() < deadline, "{later}");
        std::thread::sleep(Duration::from_millis(100));
    }
    session.finish();

    let target_root = canonical_root(target.path()).display().to_string();
    let log = launch_log(launch.path());
    let initial_scans = log
        .lines()
        .filter(|line| {
            line.contains("running automatic initial scan") && line.contains(&target_root)
        })
        .count();
    assert_eq!(initial_scans, 1, "{log}");
}

#[test]
fn test_mcp_serve_launched_in_a_folder_that_is_not_a_project_logs_to_the_global_folder() {
    let app = tempfile::tempdir().unwrap();
    let project = setup_test_repo();
    let telemetry = tempfile::tempdir().unwrap();
    let mut command = serve_command(app.path());
    command
        .env("CODE_KB_TELEMETRY_DIR", telemetry.path())
        .env_remove("RUST_LOG");
    let mut session = McpSession::start(command);

    let result = session.call(
        "lookup_symbol",
        json!({"query": "Workspace", "project_root": project.path()}),
    );
    assert!(
        result_text(&result).contains("struct `Workspace` ["),
        "{result}"
    );
    session.finish();

    assert!(!app.path().join(".code-kb").exists());
    let log = std::fs::read_dir(telemetry.path().join("logs"))
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect::<String>();
    assert!(log.contains("Startup index skipped"), "{log}");
}

#[cfg(unix)]
#[test]
fn test_mcp_unknown_tool_is_rejected_while_initial_scan_fails() {
    let launch = cargo_project("pub fn launch() {}\n");
    let tools = tempfile::tempdir().unwrap();
    let active_marker = tools.path().join("fail-scan");
    let failure_record = tools.path().join("failure-record");
    std::fs::write(&active_marker, "fail").unwrap();
    let wrapper =
        extractor_wrapper_with_scan_failure(tools.path(), &active_marker, &failure_record);
    let mut command = serve_command(launch.path());
    command
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);

    let deadline = Instant::now() + Duration::from_secs(10);
    while !failure_record.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(failure_record.exists());

    let result = session.call("edit_file", json!({"file_path": "src/lib.rs"}));
    assert_eq!(result["isError"], true, "{result}");
    assert_eq!(result_text(&result), "Unknown tool: 'edit_file'");
}

#[test]
fn test_mcp_unknown_tool_without_project_root_is_reported_as_unknown() {
    let launch = fixture_repo("Alpha");
    let mut session = McpSession::start(serve_command(launch.path()));

    for name in [
        "edit_file",
        "codebase_outline",
        "search_symbols",
        "find_structural_facts",
        "telemetry_summary",
    ] {
        let result = session.call(name, json!({"file_path": "src/lib.rs"}));

        assert_eq!(result["isError"], true, "{result}");
        assert_eq!(result_text(&result), format!("Unknown tool: '{name}'"));
    }
}

#[cfg(unix)]
#[test]
fn test_mcp_failed_scan_of_a_markerless_root_does_not_promise_a_retry() {
    use std::os::unix::fs::PermissionsExt;
    let launch = tempfile::tempdir().unwrap();
    let pin_dir = tempfile::tempdir().unwrap();
    let pinned = pin_dir.path().join("pinned.db");
    let real = code_kb_core::find_julie_extract_binary().expect("julie-extract is installed");
    let wrapper = pin_dir.path().join("julie-extract");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ \"$1\" = --version ] && [ -f '{db}' ]; then sleep 1; rm -f '{db}'; fi\nif [ \"$1\" = scan ]; then exit 1; fi\nexec '{real}' \"$@\"\n",
            db = pinned.display(),
            real = real.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let source = fixture_repo("Alpha");
    std::fs::copy(source.path().join(".code-kb").join("artifact.db"), &pinned).unwrap();
    let mut command = serve_command(launch.path());
    command
        .arg("--db")
        .arg(&pinned)
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "60000")
        .env_remove("RUST_LOG");
    let mut session = McpSession::start(command);

    let result = session.call(
        "lookup_symbol",
        json!({"query": "Alpha", "project_root": launch.path()}),
    );

    let text = result_text(&result);
    assert_eq!(result["isError"], true, "{result}");
    assert!(text.contains("failed"), "{text}");
    assert!(!text.contains("retried on the next tool call"), "{text}");
    assert!(text.contains("will not be retried"), "{text}");
}

#[cfg(unix)]
#[test]
fn test_mcp_parked_root_loses_its_watcher_at_the_next_call() {
    let launch = setup_test_repo();
    let target = cargo_project("pub fn slow_scan() {}\n");
    let tools = tempfile::tempdir().unwrap();
    let wrapper = extractor_wrapper(tools.path(), "sleep 1");
    let mut command = serve_command(launch.path());
    command
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "0")
        .env_remove("RUST_LOG");
    let mut session = McpSession::start(command);
    let target_root = canonical_root(target.path()).display().to_string();
    let launch_lookup = json!({"query": "Workspace", "project_root": launch.path()});

    let first = session.call(
        "lookup_symbol",
        json!({"query": "slow_scan", "project_root": target.path()}),
    );
    assert!(result_text(&first).starts_with("Indexing "), "{first}");
    session.call("lookup_symbol", launch_lookup.clone());
    let deadline = Instant::now() + Duration::from_secs(60);
    while !launch_log(launch.path())
        .lines()
        .any(|line| line.contains("file watcher active") && line.contains(&target_root))
    {
        assert!(
            Instant::now() < deadline,
            "the parked prepare never started its watcher"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(500));
    session.call("lookup_symbol", launch_lookup);

    std::fs::write(
        target.path().join("src").join("lib.rs"),
        "pub fn slow_scan() {}\npub fn added_while_parked() {}\n",
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(4));
    let conn =
        code_kb_core::open_read_only(&target.path().join(".code-kb").join("artifact.db")).unwrap();
    let indexed: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM symbols WHERE name = 'added_while_parked'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(indexed, 0);
    drop(conn);

    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let later = session.call(
            "lookup_symbol",
            json!({"query": "added_while_parked", "project_root": target.path()}),
        );
        if result_text(&later).contains("function `added_while_parked` [") {
            break;
        }
        assert!(Instant::now() < deadline, "{later}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn blast_radius_without_a_target_outside_a_git_repository_is_the_check_edit_error() {
    let project = cargo_project("pub fn a() { b(); }\npub fn b() {}\n");
    let root = project.path();
    let ceiling = root.parent().unwrap();
    let expected = format!("not a git repository: {}", canonical_root(root).display());

    let mut command = serve_command(root);
    command
        .env("GIT_CEILING_DIRECTORIES", ceiling)
        .env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);
    for tool in ["blast_radius", "check_edit"] {
        let result = session.call(tool, json!({ "project_root": root }));
        assert_eq!(result["isError"], true, "{tool}: {result}");
        assert!(result_text(&result).contains(&expected), "{tool}: {result}");
    }
    session.finish();

    let output = Command::new(env!("CARGO_BIN_EXE_code-kb"))
        .env(
            "CODE_KB_TELEMETRY_DIR",
            root.join(".code-kb/telemetry_test"),
        )
        .env("GIT_CEILING_DIRECTORIES", ceiling)
        .arg("--root")
        .arg(root)
        .arg("blast-radius")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(&expected),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn corrupt_index(project: &Path) {
    let db = project.join(".code-kb").join("artifact.db");
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    std::fs::write(&db, b"not a database ".repeat(4096)).unwrap();
    std::fs::write(project.join(".code-kb/artifact.db-wal"), b"stale").unwrap();
}

#[test]
fn test_mcp_first_call_rebuilds_an_index_that_is_not_a_database() {
    let launch = tempfile::tempdir().unwrap();
    let target = cargo_project("pub fn survives_corruption() {}\n");
    corrupt_index(target.path());
    let mut command = serve_command(launch.path());
    command.env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);

    let result = session.call(
        "lookup_symbol",
        json!({"query": "survives_corruption", "project_root": target.path()}),
    );

    assert_ne!(result["isError"], true, "{result}");
    assert!(
        result_text(&result).contains("function `survives_corruption` ["),
        "{result}"
    );
}

#[test]
fn test_mcp_startup_rebuilds_an_index_that_is_not_a_database() {
    let target = cargo_project("pub fn survives_corruption() {}\n");
    corrupt_index(target.path());
    let mut command = serve_command(target.path());
    command.env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);

    let result = session.call(
        "lookup_symbol",
        json!({"query": "survives_corruption", "project_root": target.path()}),
    );

    assert_ne!(result["isError"], true, "{result}");
    assert!(
        result_text(&result).contains("function `survives_corruption` ["),
        "{result}"
    );
}

#[cfg(unix)]
#[test]
fn test_mcp_names_the_scan_remedy_when_an_unreadable_index_cannot_be_rebuilt() {
    let launch = setup_test_repo();
    let target = cargo_project("pub fn never_indexed() {}\n");
    let tools = tempfile::tempdir().unwrap();
    let target_root = canonical_root(target.path());
    let wrapper = extractor_wrapper(
        tools.path(),
        &format!(
            "for arg in \"$@\"; do if [ \"$arg\" = '{target_root}' ]; then echo 'simulated scan failure' >&2; exit 2; fi; done",
            target_root = target_root.display()
        ),
    );
    let mut command = serve_command(launch.path());
    command
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);
    let launch_ready = session.call(
        "lookup_symbol",
        json!({
            "query": "Workspace",
            "project_root": launch.path()
        }),
    );
    assert_ne!(launch_ready["isError"], true, "{launch_ready}");
    assert!(result_text(&launch_ready).contains("Workspace"));
    corrupt_index(target.path());

    let arguments = json!({"query": "never_indexed", "project_root": target.path()});
    let remedy = scan_remedy_tail(target.path());

    let first = session.call("lookup_symbol", arguments.clone());
    let second = session.call("lookup_symbol", arguments);

    for result in [&first, &second] {
        let text = result_text(result);
        assert_eq!(result["isError"], true, "{result}");
        assert!(text.contains("Run `"), "{text}");
        assert!(text.contains(&remedy), "{text}");
        assert!(text.contains("simulated scan failure"), "{text}");
    }
}

#[cfg(unix)]
fn scan_remedy_tail(root: &Path) -> String {
    format!(
        "{} scan --root {}` to rebuild the index.",
        Path::new(env!("CARGO_BIN_EXE_code-kb"))
            .file_name()
            .unwrap()
            .to_string_lossy(),
        canonical_root(root).display()
    )
}

#[cfg(unix)]
#[test]
fn test_mcp_does_not_rebuild_an_unreadable_index_again_until_a_scan_repairs_it() {
    let launch = setup_test_repo();
    let target = cargo_project("pub fn repaired_by_scan() {}\n");
    let tools = tempfile::tempdir().unwrap();
    let rebuilds = tools.path().join("rebuilds");
    let wrapper = extractor_wrapper(
        tools.path(),
        &format!(
            "side=0; target=0\nfor arg in \"$@\"; do case \"$arg\" in *artifact.db.rebuild|*artifact.db.rescan-*) side=1;; '{target_root}') target=1;; esac; done\nif [ $side = 1 ] && [ $target = 1 ]; then echo rebuild >> '{rebuilds}'; echo 'simulated rebuild failure' >&2; exit 2; fi",
            target_root = canonical_root(target.path()).display(),
            rebuilds = rebuilds.display()
        ),
    );
    let mut command = serve_command(launch.path());
    command
        .env("JULIE_EXTRACT_BIN", &wrapper)
        .env("CODE_KB_INDEX_WAIT_MS", "60000");
    let mut session = McpSession::start(command);
    corrupt_index(target.path());
    let arguments = json!({"query": "repaired_by_scan", "project_root": target.path()});

    for _ in 0..3 {
        let result = session.call("lookup_symbol", arguments.clone());
        let text = result_text(&result);
        assert_eq!(result["isError"], true, "{result}");
        assert!(text.contains(&scan_remedy_tail(target.path())), "{text}");
        assert!(text.contains("simulated rebuild failure"), "{text}");
    }
    assert_eq!(
        std::fs::read_to_string(&rebuilds).unwrap().lines().count(),
        1
    );

    let scan = Command::new(env!("CARGO_BIN_EXE_code-kb"))
        .env("CODE_KB_TELEMETRY_DIR", tools.path().join("telemetry"))
        .arg("--root")
        .arg(target.path())
        .arg("scan")
        .output()
        .unwrap();
    assert!(scan.status.success(), "{scan:?}");

    let repaired = session.call("lookup_symbol", arguments);
    assert_ne!(repaired["isError"], true, "{repaired}");
    assert!(
        result_text(&repaired).contains("function `repaired_by_scan` ["),
        "{repaired}"
    );
    assert_eq!(
        std::fs::read_to_string(&rebuilds).unwrap().lines().count(),
        1
    );
}

#[cfg(unix)]
struct SlowFailingRebuild {
    session: McpSession,
    launch: tempfile::TempDir,
    target: tempfile::TempDir,
    rebuilds: PathBuf,
    _tools: tempfile::TempDir,
}

#[cfg(unix)]
impl SlowFailingRebuild {
    /// A server whose launch root answers, and whose other root holds an unreadable index
    /// that the server cannot rebuild: each rebuild of it fails after one second.
    fn start() -> Self {
        let launch = cargo_project("pub fn launch_marker() {}\n");
        let target = cargo_project("pub fn behind_a_failed_rebuild() {}\n");
        let tools = tempfile::tempdir().unwrap();
        let rebuilds = tools.path().join("rebuilds");
        let wrapper = extractor_wrapper(
            tools.path(),
            &format!(
                "side=0; target=0\nfor arg in \"$@\"; do case \"$arg\" in *artifact.db.rebuild|*artifact.db.rescan-*) side=1;; '{target_root}') target=1;; esac; done\nif [ $side = 1 ] && [ $target = 1 ]; then sleep 1; echo rebuild >> '{rebuilds}'; echo 'simulated rebuild failure' >&2; exit 2; fi",
                target_root = canonical_root(target.path()).display(),
                rebuilds = rebuilds.display()
            ),
        );
        let mut command = serve_command(launch.path());
        command
            .env("JULIE_EXTRACT_BIN", &wrapper)
            .env("CODE_KB_INDEX_WAIT_MS", "100");
        let mut fixture = SlowFailingRebuild {
            session: McpSession::start(command),
            launch,
            target,
            rebuilds,
            _tools: tools,
        };
        fixture.answer_from_launch();
        corrupt_index(fixture.target.path());
        fixture
    }

    fn answer_from_launch(&mut self) {
        let arguments = json!({"query": "launch_marker", "project_root": self.launch.path()});
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let result = self.session.call("lookup_symbol", arguments.clone());
            if !result_text(&result).starts_with("Indexing ") {
                assert_ne!(result["isError"], true, "{result}");
                assert!(result_text(&result).contains("launch_marker"), "{result}");
                return;
            }
            assert!(Instant::now() < deadline, "{result}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn call_target(&mut self) -> Value {
        self.session.call(
            "lookup_symbol",
            json!({"query": "behind_a_failed_rebuild", "project_root": self.target.path()}),
        )
    }

    fn start_target_rebuild(&mut self) {
        let started = self.call_target();
        assert!(result_text(&started).starts_with("Indexing "), "{started}");
    }

    fn rebuild_attempts(&self) -> usize {
        std::fs::read_to_string(&self.rebuilds)
            .map(|attempts| attempts.lines().count())
            .unwrap_or(0)
    }

    fn wait_until_the_rebuild_failed(&self) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.rebuild_attempts() == 0 {
            assert!(Instant::now() < deadline, "the rebuild never ran");
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(500));
    }

    fn assert_the_target_reports_the_failed_rebuild(&mut self) {
        for _ in 0..2 {
            let result = self.call_target();
            let text = result_text(&result);
            assert_eq!(result["isError"], true, "{result}");
            assert!(
                text.contains(&scan_remedy_tail(self.target.path())),
                "{text}"
            );
            assert!(text.contains("simulated rebuild failure"), "{text}");
        }
        assert_eq!(self.rebuild_attempts(), 1);
    }
}

#[cfg(unix)]
#[test]
fn test_mcp_keeps_a_rebuild_failure_that_finishes_while_its_root_is_inactive() {
    let mut server = SlowFailingRebuild::start();
    server.start_target_rebuild();

    server.answer_from_launch();
    server.wait_until_the_rebuild_failed();
    server.answer_from_launch();

    server.assert_the_target_reports_the_failed_rebuild();
}

#[cfg(unix)]
#[test]
fn test_mcp_keeps_a_rebuild_failure_that_finished_before_a_switch_joined_it() {
    let mut server = SlowFailingRebuild::start();
    server.start_target_rebuild();

    server.wait_until_the_rebuild_failed();
    server.answer_from_launch();

    server.assert_the_target_reports_the_failed_rebuild();
}

#[test]
fn test_mcp_file_skeleton_public_only_matches_the_cli_public_skeleton() {
    let repo = code_kb_core::safe_tempdir();
    let root = repo.path();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"api\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/lib.rs"),
        "pub fn open() {}\n\nfn helper() {}\n",
    )
    .unwrap();
    let cli_public = cli_stdout(root, &["skeleton", "--public-only", "src/lib.rs"]);

    let mut session = McpSession::start(serve_command(root));
    let public = session.call(
        "file_skeleton",
        json!({"project_root": root, "file_path": "src/lib.rs", "public_only": true}),
    );
    let full = session.call(
        "file_skeleton",
        json!({"project_root": root, "file_path": "src/lib.rs"}),
    );
    session.finish();

    assert_eq!(result_text(&public), cli_public);
    assert!(
        cli_public.contains("// Public surface: 1 private row hidden."),
        "{cli_public}"
    );
    assert!(!cli_public.contains("helper"), "{cli_public}");
    assert!(
        result_text(&full).contains("helper"),
        "{}",
        result_text(&full)
    );
}

#[test]
fn updated_together_is_the_same_in_cli_mcp_paging_and_never_blocks_stop() {
    let repo = code_kb_core::safe_tempdir();
    let root = repo.path();
    let api = "class Item:\n    @property\n    def price(self):\n        return 5173\n";
    let test = "from shop import Item\n\ndef test_price():\n    item = Item()\n    assert item.price == 5173\n";
    git_in(root, &["init", "-q", "-b", "main"]);
    std::fs::write(root.join("shop.py"), api).unwrap();
    std::fs::write(root.join("test_shop.py"), test).unwrap();
    std::fs::write(root.join("pytest.ini"), "[pytest]\n").unwrap();
    git_in(root, &["add", "."]);
    git_in(root, &["commit", "-q", "-m", "base"]);
    std::fs::write(root.join("shop.py"), api.replace("    @property\n", "")).unwrap();
    std::fs::write(
        root.join("test_shop.py"),
        test.replace("item.price", "item.price()"),
    )
    .unwrap();
    let output = verification::run_cli(root, &["--json", "check", "--fail-on-proven"]);
    assert_eq!(output.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report["findings"][0]["disposition"], "updated_together",
        "{report:#}"
    );
    assert!(!report.to_string().contains("5173"));
    let cli = cli_stdout(root, &["check"]);
    let paged = cli_stdout(root, &["check", "--limit", "1"]);
    let mut session = McpSession::start(serve_command(root));
    let answer = session.call("check_edit", json!({"project_root":root}));
    let page = session.call("check_edit", json!({"project_root":root,"limit":1}));
    assert_eq!(result_text(&answer), cli);
    assert_eq!(result_text(&page), paged);
    assert!(cli.contains("updated_together") && cli.contains("test_shop.py:5"));
    assert!(!cli.contains("Tests to run") && !cli.contains("5173"));
    assert!(paged.contains("Indexed test candidates"));
    session.finish();
    assert_eq!(verification::stop_output(root), "");
}
