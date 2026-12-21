mod verification;
use code_kb_core::{FindingDisposition, FindingKind, RevisionSide, format_verification_report};
use std::fs;
use verification::Repo;

const FLASK_ROUTE: &str = r#"from flask import Flask

app = Flask(__name__)

@app.route("/create", methods=["GET", "POST"])
def create():
    return "ok"
"#;

const OPENAPI: &str = r#"openapi: 3.1.0
paths:
  /create:
    post:
      operationId: create
"#;

const UNRELATED_CLIENT_TEST: &str = r#"def test_other_client_uses_same_path():
    other_client.post("/create")
"#;

#[test]
fn flask_post_removal_is_reported_once_with_get_and_openapi_still_present() {
    let repo = Repo::new(&[
        ("app.py", FLASK_ROUTE),
        ("openapi.yaml", OPENAPI),
        ("tests/test_client.py", UNRELATED_CLIENT_TEST),
    ]);
    repo.write("app.py", &FLASK_ROUTE.replace(", \"POST\"", ""));

    let report = repo.report();

    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let finding = &report.findings[0];
    assert_eq!(finding.kind, FindingKind::RegistrationRemoved);
    assert_eq!(finding.disposition, FindingDisposition::Observed);
    assert_eq!(finding.subject, "create");
    assert!(
        finding
            .before
            .as_deref()
            .is_some_and(|before| before.contains("POST /create"))
    );
    assert!(finding.after.is_none());
    assert_eq!(finding.path, "app.py");
    assert_eq!(finding.line, 5);
    assert_eq!(finding.side, RevisionSide::Base);
    assert!(
        finding.evidence.iter().any(|evidence| {
            evidence.reason.contains("create") || evidence.reason.contains("app")
        })
    );
    assert!(finding.tests.is_empty(), "{finding:#?}");
    let text = format_verification_report(&report);
    assert!(text.contains("scope: local:app.py:app."), "{text}");
    assert_eq!(text.matches("POST /create").count(), 1, "{text}");
    assert!(
        !text.contains("Tests to run (not run by this check)"),
        "{text}"
    );
    assert!(!text.contains("Run the full test suite."), "{text}");

    repo.write("app.py", FLASK_ROUTE);
    assert!(repo.report().findings.is_empty());
}

const DUPLICATE_APPS: &str = r#"from flask import Flask

app_a = Flask("first")
app_b = Flask("second")

@app_a.post("/shared")
def create_first():
    return "first"

@app_b.post("/shared")
def create_second():
    return "second"
"#;

#[test]
fn a_matching_registration_on_a_different_flask_app_does_not_cover_the_removal() {
    let repo = Repo::new(&[("app.py", DUPLICATE_APPS)]);
    repo.write(
        "app.py",
        &DUPLICATE_APPS.replace("@app_a.post(\"/shared\")\n", ""),
    );

    let report = repo.report();

    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let finding = &report.findings[0];
    assert_eq!(finding.kind, FindingKind::RegistrationRemoved);
    assert_eq!(finding.subject, "create_first");
    assert!(
        finding
            .before
            .as_deref()
            .is_some_and(|before| before.contains("POST /shared"))
    );
    assert!(finding.evidence.iter().any(|evidence| {
        evidence.reason.contains("create_first") || evidence.reason.contains("app_a")
    }));
}

#[test]
fn one_factory_links_removed_route_candidates_to_its_own_build_tests() {
    let source = r#"package demo
import "net/http"
func send(http.ResponseWriter, *http.Request) {}
func NewShop() http.Handler {
    mux := http.NewServeMux()
    mux.HandleFunc("GET /cart", send)
    mux.HandleFunc("POST /cart", send)
    return mux
}
func NewOther() http.Handler {
    mux := http.NewServeMux()
    mux.HandleFunc("POST /cart", send)
    return mux
}
"#;
    let tests = r#"package demo
import "testing"
func TestBuilder(t *testing.T) { _ = NewShop() }
func TestOther(t *testing.T) { _ = NewOther() }
"#;
    let repo = Repo::new(&[
        ("go.mod", "module demo\ngo 1.24\n"),
        ("cart.go", source),
        ("cart_test.go", tests),
    ]);
    repo.write(
        "cart.go",
        &source.replace("    mux.HandleFunc(\"POST /cart\", send)\n", ""),
    );

    let report = repo.report();

    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let route = &report.findings[0];
    assert_eq!(route.kind, FindingKind::RegistrationRemoved);
    assert_eq!(route.subject, "NewShop");
    assert_eq!(route.tests.len(), 1, "{route:#?}");
    assert_eq!(route.tests[0].name, "TestBuilder");
    assert!(
        route.tests[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("registration callable")
    );
    assert!(
        route.tests[0]
            .command
            .as_deref()
            .unwrap()
            .contains("TestBuilder")
    );
    assert!(report.check.tests.is_empty());
    assert!(route.tests.iter().all(|test| test.name != "TestOther"));
}

#[test]
fn ambiguous_overloaded_route_callables_do_not_inherit_each_others_tests() {
    let before = r#"import org.springframework.web.bind.annotation.*;
@RestController
@RequestMapping("/items")
class ItemsController {
    @PostMapping("/one")
    String create(String name) { return name; }

    @PostMapping("/two")
    String create(int id) { return Integer.toString(id); }
}
"#;
    let repo = Repo::new(&[("ItemsController.java", before)]);
    repo.write(
        "ItemsController.java",
        &before.replace("    @PostMapping(\"/one\")\n", ""),
    );

    let report = repo.report();

    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let route = &report.findings[0];
    assert_eq!(route.kind, FindingKind::RegistrationRemoved);
    assert!(
        route
            .coverage
            .iter()
            .any(|reason| reason.contains("could not be paired uniquely"))
    );
    assert!(route.tests.is_empty(), "{route:#?}");
}

#[test]
fn a_module_level_route_has_no_callable_owner_to_search() {
    let before = r#"from flask import Flask
app = Flask(__name__)
def submit(): return "ok"
app.add_url_rule("/submit", view_func=submit, methods=["POST"])
"#;
    let tests = r#"def test_submit():
    app.test_client().post("/submit")
"#;
    let repo = Repo::new(&[("app.py", before), ("tests/test_client.py", tests)]);
    repo.write(
        "app.py",
        &before.replace("methods=[\"POST\"]", "methods=[\"GET\"]"),
    );

    let report = repo.report();

    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let route = &report.findings[0];
    assert_eq!(route.kind, FindingKind::RegistrationRemoved);
    assert!(route.tests.is_empty(), "{route:#?}");
    assert!(report.check.tests.is_empty());
    assert!(
        route
            .coverage
            .iter()
            .any(|reason| reason.contains("HTTP client/test reachability is not established"))
    );
}

const APPLICATION: &str = "from flask import Flask\n\napp = Flask(__name__)\n";
const MOVED_ROUTE: &str = "from flask import Flask\nfrom application import app\n\n@app.post(\"/move\")\ndef moved():\n    return \"ok\"\n";
const ROUTE_IMPORTS: &str = "from flask import Flask\nfrom application import app\n";

#[test]
fn a_registration_moved_between_changed_files_is_not_reported_as_removed() {
    let repo = Repo::new(&[("application.py", APPLICATION), ("routes.py", MOVED_ROUTE)]);
    repo.write("routes.py", ROUTE_IMPORTS);
    repo.write("moved.py", MOVED_ROUTE);

    let report = repo.report();

    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.kind != FindingKind::RegistrationRemoved),
        "{report:#?}"
    );
}

const SPRING_CONTROLLER: &str = r#"import org.springframework.web.bind.annotation.*;

@RestController
@RequestMapping("/api")
class ItemsController {
    @PostMapping("/items")
    String create() { return "ok"; }

    @GetMapping("/items")
    String list() { return "ok"; }
}
"#;

#[test]
fn a_spring_post_route_removal_uses_the_effective_controller_prefix() {
    let repo = Repo::new(&[("ItemsController.java", SPRING_CONTROLLER)]);
    repo.write(
        "ItemsController.java",
        &SPRING_CONTROLLER.replace("    @PostMapping(\"/items\")\n", ""),
    );

    let report = repo.report();

    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let finding = &report.findings[0];
    assert_eq!(finding.kind, FindingKind::RegistrationRemoved);
    assert!(finding.subject.contains("create"));
    assert!(
        finding
            .before
            .as_deref()
            .is_some_and(|before| before.contains("POST /api/items"))
    );
    assert_eq!(finding.side, RevisionSide::Base);
    assert!(finding.evidence.iter().any(|evidence| {
        evidence.reason.contains("create") || evidence.reason.contains("ItemsController")
    }));
    assert!(finding.tests.is_empty(), "{finding:#?}");
}

#[test]
fn changing_a_spring_controller_prefix_removes_each_old_effective_path() {
    let repo = Repo::new(&[("ItemsController.java", SPRING_CONTROLLER)]);
    repo.write(
        "ItemsController.java",
        &SPRING_CONTROLLER.replace("/api", "/v2"),
    );

    let report = repo.report();
    let removed: Vec<_> = report
        .findings
        .iter()
        .filter(|finding| finding.kind == FindingKind::RegistrationRemoved)
        .collect();

    assert_eq!(removed.len(), 2, "{report:#?}");
    assert!(removed.iter().any(|finding| {
        finding.subject.contains("create")
            && finding
                .before
                .as_deref()
                .is_some_and(|before| before.contains("POST /api/items"))
    }));
    assert!(removed.iter().any(|finding| {
        finding.subject.contains("list")
            && finding
                .before
                .as_deref()
                .is_some_and(|before| before.contains("GET /api/items"))
    }));
}

#[test]
fn a_dynamic_flask_path_is_preserved_in_removed_registration_evidence() {
    let before = r#"from flask import Flask

app = Flask(__name__)

@app.route("/users/<int:user_id>", methods=["GET", "POST"])
def user(user_id):
    return str(user_id)
"#;
    let repo = Repo::new(&[("app.py", before)]);
    repo.write("app.py", &before.replace(", \"POST\"", ""));

    let report = repo.report();

    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let finding = &report.findings[0];
    assert_eq!(finding.kind, FindingKind::RegistrationRemoved);
    assert_eq!(finding.subject, "user");
    assert!(
        finding
            .before
            .as_deref()
            .is_some_and(|value| { value.contains("POST /users/<int:user_id>") })
    );
}

#[test]
fn replacing_a_literal_flask_path_with_a_computed_path_does_not_prove_removal() {
    let before = r#"from flask import Flask

app = Flask(__name__)

@app.post("/known")
def create():
    return "ok"
"#;
    let repo = Repo::new(&[("app.py", before)]);
    repo.write("app.py", &before.replace("\"/known\"", "build_path()"));

    let report = repo.report();

    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.kind != FindingKind::RegistrationRemoved),
        "{report:#?}"
    );
    assert!(
        report
            .check
            .cuts
            .iter()
            .any(|cut| cut.contains("computed path")),
        "{report:#?}"
    );
}

const SAME_APP_DUPLICATE: &str = r#"from flask import Flask

app = Flask(__name__)

@app.post("/shared")
def create_first():
    return "first"

@app.post("/shared")
def create_second():
    return "second"
"#;

#[test]
fn a_duplicate_registration_on_the_same_flask_app_preserves_the_endpoint() {
    let repo = Repo::new(&[("app.py", SAME_APP_DUPLICATE)]);
    repo.write(
        "app.py",
        &SAME_APP_DUPLICATE.replace(
            "@app.post(\"/shared\")\ndef create_first():\n    return \"first\"\n\n",
            "",
        ),
    );

    let report = repo.report();

    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.kind != FindingKind::RegistrationRemoved),
        "{report:#?}"
    );
}

#[test]
fn reordering_flask_verbs_does_not_remove_a_registration() {
    let repo = Repo::new(&[("app.py", FLASK_ROUTE)]);
    repo.write(
        "app.py",
        &FLASK_ROUTE.replace("[\"GET\", \"POST\"]", "[\"POST\", \"GET\"]"),
    );

    let report = repo.report();

    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.kind != FindingKind::RegistrationRemoved),
        "{report:#?}"
    );
}

#[test]
fn deleting_a_route_file_reports_its_registration() {
    let repo = Repo::new(&[("routes.py", MOVED_ROUTE)]);
    fs::remove_file(repo.root().join("routes.py")).unwrap();

    let report = repo.report();

    assert_eq!(report.findings.len(), 1, "{report:#?}");
    assert_eq!(report.findings[0].kind, FindingKind::RegistrationRemoved);
    assert_eq!(report.findings[0].subject, "moved");
    assert_eq!(report.findings[0].path, "routes.py");
}

#[test]
fn a_malformed_changed_route_file_does_not_prove_a_registration_was_removed() {
    let repo = Repo::new(&[("app.py", FLASK_ROUTE)]);
    repo.write(
        "app.py",
        "from flask import Flask\napp = Flask(__name__)\n\n@app.route(\"/create\", methods=[\"GET\"]\ndef create():\n    return \"ok\"\n",
    );

    let report = repo.report();

    assert!(
        report
            .findings
            .iter()
            .all(|finding| finding.kind != FindingKind::RegistrationRemoved),
        "{report:#?}"
    );
    assert!(
        report
            .check
            .cuts
            .iter()
            .any(|cut| cut.contains("app.py") && cut.contains("parse")),
        "{report:#?}"
    );
}

#[test]
fn a_retained_alias_is_not_a_replacement_for_a_removed_registration() {
    let source = "from flask import Flask\napp = Flask(__name__)\n@app.post('/old')\n@app.post('/live')\ndef save(): return 'ok'\n";
    let repo = Repo::new(&[("app.py", source)]);
    repo.write("app.py", &source.replace("@app.post('/old')\n", ""));
    let report = repo.report();
    assert_eq!(report.findings.len(), 1, "{report:#?}");
    assert_eq!(report.findings[0].before.as_deref(), Some("POST /old"));
    assert_eq!(report.findings[0].after, None, "{report:#?}");
}

#[test]
fn a_lost_method_in_a_renamed_file_points_at_the_original_path() {
    let repo = Repo::new(&[("routes.py", FLASK_ROUTE)]);
    repo.git(&["mv", "routes.py", "app.py"]);
    repo.write("app.py", &FLASK_ROUTE.replace(", \"POST\"", ""));
    let report = repo.report();
    assert_eq!(report.findings.len(), 1, "{report:#?}");
    assert_eq!(report.findings[0].before.as_deref(), Some("POST /create"));
    assert_eq!(report.findings[0].path, "routes.py");
    assert_eq!(report.findings[0].side, RevisionSide::Base);
}
