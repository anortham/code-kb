use code_kb_core::{
    ContextSlice, blast_radius_op,
    db::open_read_only,
    find_references_for_symbol,
    formatters::format_context_slices,
    ops::{SymbolSelector, get_context_slice_selected_op},
    queries::get_symbol_by_name,
    safe_tempdir,
    sync::{find_julie_extract_binary, scan_workspace},
    workspace::Workspace,
};
use std::{fs, path::PathBuf};

fn scanned_repo(files: &[(&str, &str)]) -> (tempfile::TempDir, Workspace, PathBuf) {
    find_julie_extract_binary().expect("julie-extract binary must be present for tests");
    let temp_dir = safe_tempdir();
    let root = temp_dir.path().to_path_buf();
    for (path, content) in files {
        let full_path = root.join(path);
        fs::create_dir_all(full_path.parent().unwrap()).unwrap();
        fs::write(full_path, content).unwrap();
    }
    let workspace = Workspace::new(root.clone());
    let db_path = root.join(".code-kb").join("artifact.db");
    scan_workspace(&workspace, &db_path, true).expect("scan failed");
    (temp_dir, workspace, db_path)
}

fn context_of(files: &[(&str, &str)], path: &str, name: &str) -> ContextSlice {
    let (_temp, workspace, db_path) = scanned_repo(files);
    let conn = open_read_only(&db_path).unwrap();
    let target = get_symbol_by_name(&conn, name, Some(path))
        .unwrap()
        .unwrap();
    get_context_slice_selected_op(
        &workspace,
        &db_path,
        &conn,
        &SymbolSelector::Id(target.symbol_id),
        Some(path),
        false,
    )
    .unwrap()
}

const PYTHON_PACKAGE: &[(&str, &str)] = &[
    ("pyproject.toml", "[project]\nname = \"app\"\n"),
    ("src/app/__init__.py", ""),
    (
        "src/app/util.py",
        "def normalize(value: str) -> str:\n    return value.strip()\n\n\ndef lonely(value):\n    return value\n",
    ),
    (
        "src/app/service.py",
        "from app.util import normalize\n\n\ndef handle(raw):\n    return normalize(raw)\n",
    ),
    (
        "tests/test_util.py",
        "from app.util import normalize\n\n\ndef test_normalize():\n    assert normalize(\" a \") == \"a\"\n",
    ),
];

#[test]
fn a_context_with_cross_file_callers_lists_the_summary_and_run_commands() {
    let slice = context_of(PYTHON_PACKAGE, "src/app/util.py", "normalize");

    let callers = slice.callers.as_ref().expect("the callers report ran");
    assert!(
        callers.counts.proven + callers.counts.likely >= 2,
        "{callers:#?}"
    );
    assert!(
        callers
            .sites
            .iter()
            .any(|site| site.site.from_symbol_name == "handle"
                && site.site.path == "src/app/service.py"),
        "{callers:#?}"
    );
    let test = slice
        .tests
        .iter()
        .find(|test| test.name == "test_normalize")
        .unwrap_or_else(|| panic!("{:#?}", slice.tests));
    assert!(
        test.command
            .as_deref()
            .is_some_and(|command| command.contains("pytest")),
        "{test:#?}"
    );
    assert!(
        slice.open_ends.iter().any(|end| end.name == "handle"),
        "{:#?}",
        slice.open_ends
    );

    let text = format_context_slices(std::slice::from_ref(&slice));
    let order = [
        "### Target: `normalize`",
        "```python",
        "### Callers\nSites: ",
        "### Tests to run",
        "### Open Ends",
    ];
    let positions: Vec<usize> = order
        .iter()
        .map(|heading| {
            text.find(heading)
                .unwrap_or_else(|| panic!("{heading} missing:\n{text}"))
        })
        .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "{text}");
    assert!(text.contains("- `handle` [src/app/service.py:5]"), "{text}");
    assert!(
        text.contains("- `test_normalize` [tests/test_util.py:4] run: pytest"),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "find_references(symbol_id=\"{id}\")",
            id = slice.target_symbol.symbol_id
        )) && text.contains(&format!(
            "blast_radius(symbol_id=\"{id}\")",
            id = slice.target_symbol.symbol_id
        )),
        "{text}"
    );
    assert!(!text.contains("### Related Tests"), "{text}");
}

#[test]
fn a_context_with_no_caller_says_so_in_one_line() {
    let slice = context_of(PYTHON_PACKAGE, "src/app/util.py", "lonely");

    let text = format_context_slices(std::slice::from_ref(&slice));

    assert!(
        text.contains("### Callers\nNo indexed code calls or uses `lonely`.\nNot visible to this index: calls through getattr() or names built at runtime.\n\n"),
        "{text}"
    );
    assert!(!text.contains("Sites: "), "{text}");
    assert!(!text.contains("### Open Ends"), "{text}");
}

const RUST_BUILDER: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        "[package]\nname = \"builder\"\nversion = \"0.1.0\"\n",
    ),
    (
        "src/lib.rs",
        "pub struct Builder {\n    size: usize,\n}\n\nimpl Builder {\n    pub fn new() -> Self {\n        Builder { size: 1 }\n    }\n}\n\npub fn make() -> Builder {\n    Builder::new()\n}\n",
    ),
];

#[test]
fn a_context_prints_the_return_type_that_its_signature_does_not_spell() {
    let slice = context_of(RUST_BUILDER, "src/lib.rs", "new");

    assert_eq!(slice.return_type.as_deref(), Some("Builder"), "{slice:#?}");
    let text = format_context_slices(std::slice::from_ref(&slice));
    assert!(text.contains("Returns: `Builder`\n"), "{text}");
}

#[test]
fn a_context_leaves_out_a_return_type_that_its_signature_spells_and_types_each_callee() {
    let slice = context_of(RUST_BUILDER, "src/lib.rs", "make");

    assert_eq!(slice.return_type, None, "{slice:#?}");
    assert!(
        slice
            .callee_signatures
            .iter()
            .any(|callee| callee.contains("fn new() -> Self; Returns: `Builder` (src/lib.rs:6)")),
        "{:#?}",
        slice.callee_signatures
    );
}

#[test]
fn context_supplements_direct_tests_with_the_existing_two_step_walk() {
    let mut files = PYTHON_PACKAGE.to_vec();
    files.push((
        "tests/test_service.py",
        "from app.service import handle\n\ndef test_service():\n    assert handle(' a ') == 'a'\n",
    ));
    let slice = context_of(&files, "src/app/util.py", "normalize");
    assert_eq!(slice.tests[0].name, "test_normalize");
    assert_eq!(slice.tests.len(), 2, "{:?}", slice.tests);
    let indirect = &slice.tests[1];
    assert_eq!(indirect.name, "test_service");
    assert_eq!(
        indirect.reason.as_deref(),
        Some("indirect caller [depth 2]")
    );
    assert!(indirect.command.as_deref().unwrap().contains("pytest"));
    assert!(format_context_slices(&[slice]).contains("(indirect caller [depth 2])"));
}

#[test]
fn context_reuses_indirect_tests_across_rust_go_and_javascript() {
    for (source, code, tests, suite, name) in [
        (
            "src/lib.rs",
            "pub fn target() {}\npub fn invoke() { target(); }\n",
            "tests/api.rs",
            "use sample::invoke;\n#[test]\nfn test_api() { invoke(); }\n",
            "target",
        ),
        (
            "api.go",
            "package sample\nfunc Target() {}\nfunc Invoke() { Target() }\n",
            "api_test.go",
            "package sample\nimport \"testing\"\nfunc TestApi(t *testing.T) { Invoke() }\n",
            "Target",
        ),
        (
            "api.js",
            "export function target() {}\nexport function invoke() { target(); }\n",
            "api.test.js",
            "import { invoke } from './api.js';\ntest('api', () => { invoke(); });\n",
            "target",
        ),
    ] {
        let slice = context_of(&[(source, code), (tests, suite)], source, name);
        assert!(
            slice.tests.iter().any(|test| test.path == tests
                && test
                    .reason
                    .as_deref()
                    .is_some_and(|s| s.contains("depth 2"))),
            "{source}: {:?}",
            slice.tests
        );
    }
}

#[test]
fn indirect_test_suggestions_never_displace_direct_context_tests() {
    let mut files = PYTHON_PACKAGE.to_vec();
    let suite = format!(
        "from app.service import handle\n{}",
        (0..18)
            .map(|i| format!("\ndef test_case_{i}():\n    handle(' a ')\n"))
            .collect::<String>()
    );
    files.push(("tests/test_service.py", &suite));
    let slice = context_of(&files, "src/app/util.py", "normalize");
    assert_eq!(
        slice.tests.len(),
        code_kb_core::formatters::CONTEXT_TESTS_SHOWN
    );
    assert_eq!(slice.tests[0].name, "test_normalize");
    assert!(slice.tests[1..].iter().all(|test| test.reason.is_some()));
}

#[test]
fn wsgi_error_handlers_get_labeled_test_client_suggestions_without_fake_call_edges() {
    let (_temp, workspace, db) = scanned_repo(&[
        (
            "src/application.py",
            r#"class WsgiApplication:
    def errorhandler(self, error_type):
        def register(handler):
            return handler
        return register

    def test_client(self):
        return self

    def get(self, path):
        return self({"PATH_INFO": path}, lambda status, headers: None)

    def handle_user_exception(self, error):
        return str(error)

    def __call__(self, environ, start_response):
        response = self.handle_user_exception(ValueError("request failed"))
        start_response("500 Internal Server Error", [])
        return [response.encode()]


class NonWsgiApplication:
    def errorhandler(self, error_type):
        def register(handler):
            return handler
        return register

    def test_client(self):
        return self

    def get(self, path):
        return self(path)

    def handle_user_exception(self, error):
        return str(error)

    def __call__(self, *args, **kwargs):
        return self.handle_user_exception(ValueError("request failed"))
"#,
        ),
        (
            "tests/test_error_handler.py",
            r#"from application import WsgiApplication

class TestErrors:
    def test_user_error_handler(self):
        app = WsgiApplication()

        @app.errorhandler(ValueError)
        def handle_value_error(error):
            return str(error)

        app.test_client().get("/")
"#,
        ),
        (
            "tests/test_plain_request.py",
            r#"from application import WsgiApplication

def test_wsgi_request_without_error_registration():
    app = WsgiApplication()
    client = app.test_client()
    client.get("/")
"#,
        ),
        (
            "tests/test_non_wsgi_error_handler.py",
            r#"from application import NonWsgiApplication

def test_non_wsgi_error_handler():
    app = NonWsgiApplication()

    @app.errorhandler(ValueError)
    def handle_value_error(error):
        return str(error)

    client = app.test_client()
    client.get("/")
"#,
        ),
    ]);

    let conn = open_read_only(&db).unwrap();
    let positive = blast_radius_op(
        &workspace,
        &conn,
        Some("WsgiApplication.handle_user_exception"),
        Some("src/application.py"),
        2,
        20,
    )
    .unwrap();
    assert_eq!(positive.likely_tests.len(), 1, "{positive:#?}");
    assert_eq!(
        positive.likely_tests[0].name,
        "TestErrors::test_user_error_handler"
    );
    assert_eq!(positive.likely_tests[0].path, "tests/test_error_handler.py");
    assert!(
        positive.likely_tests[0]
            .reason
            .starts_with("heuristic: WSGI")
    );
    assert!(
        positive
            .impacted_symbols
            .iter()
            .any(|symbol| symbol.name == "__call__" && symbol.path == "src/application.py"),
        "{positive:#?}"
    );
    assert!(
        positive
            .impacted_symbols
            .iter()
            .all(|symbol| !symbol.name.starts_with("test_")),
        "{positive:#?}"
    );

    let target = get_symbol_by_name(
        &conn,
        "WsgiApplication.handle_user_exception",
        Some("src/application.py"),
    )
    .unwrap()
    .unwrap();
    let context = get_context_slice_selected_op(
        &workspace,
        &db,
        &conn,
        &SymbolSelector::Id(target.symbol_id.clone()),
        Some("src/application.py"),
        false,
    )
    .unwrap();
    assert!(context.tests.iter().any(|test| {
        test.path == "tests/test_error_handler.py"
            && test
                .reason
                .as_deref()
                .is_some_and(|r| r.starts_with("heuristic: WSGI"))
    }));
    for answer in [
        format_context_slices(&[context]),
        code_kb_core::format_blast_radius(&positive),
    ] {
        assert!(answer.contains("Run the full test suite."), "{answer}");
    }

    let callers =
        find_references_for_symbol(&conn, &target.name, "callers", 20, &target.symbol_id).unwrap();
    assert!(
        callers
            .iter()
            .any(|site| site.from_symbol_name == "__call__" && site.path == "src/application.py"),
        "{callers:#?}"
    );
    assert!(
        callers.iter().all(|site| !site.path.starts_with("tests/")),
        "{callers:#?}"
    );

    let other = blast_radius_op(
        &workspace,
        &conn,
        Some("NonWsgiApplication.handle_user_exception"),
        Some("src/application.py"),
        2,
        20,
    )
    .unwrap();
    assert!(
        other
            .likely_tests
            .iter()
            .all(|test| !test.reason.starts_with("heuristic: WSGI")
                && test.path != "tests/test_non_wsgi_error_handler.py"),
        "{other:#?}"
    );
}

#[test]
fn a_test_that_only_shares_the_name_follows_the_tests_that_reach_the_target_and_says_so() {
    let slice = context_of(
        &[
            ("pyproject.toml", "[project]\nname = \"app\"\n"),
            (
                "tests/conftest.py",
                "class Actions:\n    def __init__(self, client):\n        self._client = client\n\n    def login(self):\n        return self._client.post()\n",
            ),
            (
                "tests/test_login.py",
                "from conftest import Actions\n\n\ndef test_login(raw):\n    actions = Actions(raw)\n    assert actions.login()\n",
            ),
            (
                "tests/test_other.py",
                "def test_client_opens(thing):\n    assert thing\n",
            ),
        ],
        "tests/conftest.py",
        "_client",
    );

    let tests: Vec<(&str, Option<&str>)> = slice
        .tests
        .iter()
        .map(|test| (test.name.as_str(), test.reason.as_deref()))
        .collect();
    assert_eq!(
        tests,
        [
            ("test_login", Some("indirect caller [depth 2]")),
            ("test_client_opens", Some("name or text match only")),
        ]
    );
}

#[test]
fn a_context_counts_the_indirect_tests_that_it_leaves_out() {
    let tests: String = (0..14)
        .map(|index| format!("def test_case_{index}():\n    assert outer() is None\n\n\n"))
        .collect();
    let test_file = format!("from app.core import outer\n\n\n{tests}");
    let slice = context_of(
        &[
            ("pyproject.toml", "[project]\nname = \"app\"\n"),
            (
                "src/app/core.py",
                "def inner():\n    return None\n\n\ndef outer():\n    return inner()\n",
            ),
            ("tests/test_core.py", &test_file),
        ],
        "src/app/core.py",
        "inner",
    );

    assert_eq!(slice.tests.len(), 10);
    assert_eq!(slice.tests_left_out, 4);
    let text = format_context_slices(&[slice]);
    assert!(
        text.contains("… 4 more indirect test rows; blast_radius lists them.\n"),
        "{text}"
    );
}

fn context_of_a_function_that_tests_reach(test_file: &str) -> ContextSlice {
    context_of(
        &[
            ("pyproject.toml", "[project]\nname = \"app\"\n"),
            (
                "src/app/core.py",
                "def inner():\n    return None\n\n\ndef outer():\n    return inner()\n",
            ),
            ("tests/test_core.py", test_file),
        ],
        "src/app/core.py",
        "inner",
    )
}

#[test]
fn a_context_counts_every_indirect_test_past_the_largest_page() {
    let tests: String = (0..230)
        .map(|index| format!("def test_case_{index}(ready):\n    assert ready is None\n\n\n"))
        .collect();
    let slice = context_of_a_function_that_tests_reach(&format!(
        "import pytest\n\nfrom app.core import outer\n\n\n@pytest.fixture\ndef ready():\n    return outer()\n\n\n{tests}"
    ));

    assert_eq!(slice.tests.len(), 10);
    assert_eq!(slice.tests_left_out, 220);
    assert!(!slice.tests_left_out_cut);
}

#[test]
fn a_context_says_at_least_when_the_walk_stops_at_the_ceiling() {
    let tests: String = (0..230)
        .map(|index| format!("def test_case_{index}():\n    assert outer() is None\n\n\n"))
        .collect();
    let slice =
        context_of_a_function_that_tests_reach(&format!("from app.core import outer\n\n\n{tests}"));

    assert!(slice.tests_left_out_cut);
    let text = format_context_slices(&[slice]);
    assert!(
        text.contains("… at least 189 more indirect test rows;"),
        "{text}"
    );
}

#[test]
fn a_test_that_reads_another_definition_of_the_name_is_no_test_of_the_target() {
    let slice = context_of(
        &[
            ("pyproject.toml", "[project]\nname = \"app\"\n"),
            ("src/app/auth.py", "def register():\n    return None\n"),
            (
                "src/app/tags.py",
                "class Serializer:\n    def register(self, tag):\n        return tag\n",
            ),
            (
                "tests/test_tags.py",
                "from app.tags import Serializer\n\n\ndef test_duplicate_tag():\n    s = Serializer()\n    check = s.register\n    assert check(1)\n",
            ),
        ],
        "src/app/auth.py",
        "register",
    );

    assert!(slice.tests.is_empty(), "{:?}", slice.tests);
}
