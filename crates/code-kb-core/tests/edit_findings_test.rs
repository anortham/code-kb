mod verification;
use code_kb_core::{
    BaseRequest, EditLimits, FindingKind, RevisionSide, Workspace, edit_check_op, open_read_only,
    verify_edit_with,
};
use verification::Repo;

const COMPONENT: &str =
    "public class Rating {\n    [Parameter]\n    public int Stars { get; set; } = 5;\n}\n";
const PATH: &str = "UI/Rating.razor.cs";
const TEST_PATH: &str = "UI Tests/RatingTests.cs";
const TEST: &str = "using Xunit;\npublic class RatingTests {\n    [Fact]\n    public void CustomStarCount() {\n        var widget = new Rating();\n        widget.Stars = 10;\n        Assert.Equal(10, widget.Stars);\n    }\n}\n";
const PROJECT: &str = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><IsTestProject>true</IsTestProject></PropertyGroup><ItemGroup><PackageReference Include="xunit" Version="2.9.0" /></ItemGroup></Project>"#;

#[test]
fn parameter_loss_identifies_the_base_attribute_and_the_test_setting_the_property() {
    let repo = Repo::new(&[
        (PATH, COMPONENT),
        (TEST_PATH, TEST),
        ("UI Tests/UI Tests.csproj", PROJECT),
    ]);
    repo.write(PATH, &COMPONENT.replace("    [Parameter]\n", ""));
    let report = repo.report();
    assert!(report.check.changes.is_empty());
    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let loss = &report.findings[0];
    assert_eq!(loss.kind, FindingKind::MarkerRemoved);
    assert_eq!(loss.subject, "Rating.Stars");
    assert_eq!(loss.before.as_deref(), Some("[Parameter]"));
    assert!(loss.after.is_none());
    assert_eq!(
        (&*loss.path, loss.line, loss.side),
        (PATH, 2, RevisionSide::Base)
    );
    assert!(
        loss.evidence
            .iter()
            .any(|row| row.side == RevisionSide::Current && row.path == PATH && row.line == 2)
    );
    assert!(
        loss.evidence
            .iter()
            .any(|row| row.side == RevisionSide::Current && row.path == TEST_PATH && row.line == 6),
        "{loss:#?}"
    );
    let test = &loss.tests[0];
    assert_eq!(test.path, TEST_PATH);
    assert!(test.reason.is_some());
    assert!(test.name.contains("CustomStarCount"));
    assert!(
        test.command
            .as_deref()
            .unwrap()
            .contains("RatingTests.CustomStarCount")
    );
    assert_eq!(report.check.tests, [test.command.clone().unwrap()]);
    let json = serde_json::to_value(&report).unwrap();
    assert!(json.get("check").is_none());
    assert_eq!(json["findings"][0]["kind"], "marker_removed");
    assert_eq!(json["findings"][0]["side"], "base");
    repo.write(PATH, COMPONENT);
    assert!(repo.report().findings.is_empty());
}

#[test]
fn marker_identity_survives_whitespace_qualified_spelling_arguments_and_a_file_move() {
    let repo = Repo::new(&[(PATH, COMPONENT)]);
    repo.git(&["mv", PATH, "UI/Other.cs"]);
    repo.write(
        "UI/Other.cs",
        &COMPONENT.replace(
            "[Parameter]",
            "\n[Microsoft.AspNetCore.Components.Parameter(CaptureUnmatchedValues = true)]",
        ),
    );
    let report = repo.report();
    assert!(report.findings.is_empty(), "{report:#?}");
}

#[test]
fn an_unrelated_annotation_is_ignored_and_its_arguments_stay_private() {
    let code =
        "class Item { [Display(Name = \"private string\")] public string Name {get; set;} }\n";
    let repo = Repo::new(&[("Item.cs", code)]);
    repo.write("Item.cs", "class Item { public string Name {get; set;} }\n");
    let report = repo.report();
    assert!(report.findings.is_empty(), "{report:#?}");
    assert!(
        !serde_json::to_string(&report)
            .unwrap()
            .contains("private string")
    );
}

#[test]
fn corroborated_custom_decorators_are_compared_without_copying_arguments() {
    let code = "class Ledger:\n    @audit('private')\n    def debit(self): pass\n    @audit('saved')\n    def credit(self): pass\n    @audit('saved')\n    def transfer(self): pass\n";
    let repo = Repo::new(&[("ledger.py", code)]);
    repo.write("ledger.py", &code.replace("    @audit('private')\n", ""));
    let report = repo.report();
    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let loss = &report.findings[0];
    assert_eq!(loss.subject, "Ledger.debit");
    assert!(loss.before.as_deref().unwrap().contains("audit"));
    assert!(!serde_json::to_string(loss).unwrap().contains("private"));
}

#[test]
fn an_overload_reorder_does_not_pair_by_position() {
    let before = "class Store { [Pure] public int Read(int item) => item; public string Read(string item) => item; }\n";
    let repo = Repo::new(&[("Store.cs", before)]);
    repo.write("Store.cs", "class Store { public string Read(string item) => item; [Pure] public int Read(int item) => item; }\n");
    assert!(repo.report().findings.is_empty());
}

#[test]
fn a_parse_error_on_either_side_limits_coverage_instead_of_losing_a_marker() {
    let malformed = COMPONENT.replace("[Parameter]", "[Parameter(");
    for (before, after) in [(COMPONENT, &*malformed), (&*malformed, COMPONENT)] {
        let repo = Repo::new(&[(PATH, before)]);
        repo.write(PATH, after);
        let report = repo.report();
        assert!(report.findings.is_empty(), "{report:#?}");
        assert!(
            report
                .check
                .cuts
                .iter()
                .any(|cut| cut.contains(PATH) && cut.contains("parse")),
            "{report:#?}"
        );
    }
}

#[test]
fn shape_changes_keep_the_budget_and_legacy_check_when_evidence_is_cut() {
    let repo = Repo::new(&[
        (PATH, COMPONENT),
        ("call.py", "def store(value): pass\n"),
        ("use.py", "from call import store\nstore(1)\n"),
    ]);
    repo.write(PATH, &COMPONENT.replace("[Parameter]", ""));
    repo.write("call.py", "def store(value, key): pass\n");
    let workspace = Workspace::new(repo.root().to_owned());
    let db = repo.root().join(".code-kb/artifact.db");
    let conn = open_read_only(&db).unwrap();
    let legacy = edit_check_op(&workspace, &db, &conn, None).unwrap();
    assert_eq!(legacy.changes.len(), 1);
    let report = verify_edit_with(
        &workspace,
        &db,
        &conn,
        BaseRequest::Head,
        EditLimits {
            symbols: 1,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(report.check.changes, legacy.changes);
    assert!(report.findings.is_empty());
    assert!(
        report.check.cuts.iter().any(|cut| cut.contains("advisory")),
        "{report:#?}"
    );
}

#[test]
fn a_failed_refresh_cannot_turn_an_outdated_row_into_a_removal() {
    let repo = Repo::new(&[(PATH, COMPONENT)]);
    repo.write(PATH, &COMPONENT.replace("[Parameter]", ""));
    let workspace = Workspace::new(repo.root().to_owned());
    let db = repo.root().join(".code-kb/artifact.db");
    let conn = open_read_only(&db).unwrap();
    code_kb_core::ensure_fresh_file(&workspace, &db, &conn, PATH).unwrap();
    repo.write(PATH, &format!("\n{COMPONENT}"));
    let report = code_kb_core::verify_edit_op(&workspace, repo.root(), &conn, None).unwrap();
    assert!(report.findings.is_empty(), "{report:#?}");
    assert!(
        report
            .check
            .cuts
            .iter()
            .any(|cut| cut.contains("refresh") && cut.contains(PATH)),
        "{report:#?}"
    );
}

#[test]
fn an_unavailable_annotation_table_keeps_the_existing_proven_shape_report() {
    let repo = Repo::new(&[
        (PATH, COMPONENT),
        ("api.py", "def store(value): pass\ndef update(): store(1)\n"),
    ]);
    repo.write(PATH, &COMPONENT.replace("[Parameter]", ""));
    repo.write(
        "api.py",
        "def store(value, key): pass\ndef update(): store(1)\n",
    );
    let workspace = Workspace::new(repo.root().to_owned());
    let db = repo.root().join(".code-kb/artifact.db");
    let conn = open_read_only(&db).unwrap();
    let legacy = edit_check_op(&workspace, &db, &conn, None).unwrap();
    assert_eq!(legacy.changes[0].proven.len(), 1);
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute("DROP TABLE symbol_annotations", [])
        .unwrap();
    let report = code_kb_core::verify_edit_op(&workspace, &db, &conn, None).unwrap();
    assert_eq!(report.check.changes, legacy.changes);
    assert!(report.findings.is_empty());
    assert!(
        report
            .check
            .cuts
            .iter()
            .any(|cut| cut.contains("annotation")),
        "{report:#?}"
    );
}

#[test]
fn many_consumers_keep_bounded_evidence_and_disclose_the_broader_test_scope() {
    let tests = (0..55).map(|n| format!("    [Fact] public void Custom{n}() {{ var widget = new Rating(); widget.Stars = {n}; }}\n")).collect::<String>();
    let suite = format!("using Xunit;\npublic class RatingTests {{\n{tests}}}\n");
    let repo = Repo::new(&[
        (PATH, COMPONENT),
        (TEST_PATH, &suite),
        ("UI Tests/UI Tests.csproj", PROJECT),
    ]);
    repo.write(PATH, &COMPONENT.replace("[Parameter]", ""));
    let report = repo.report();
    let loss = &report.findings[0];
    assert!(loss.evidence.len() <= 8);
    assert_eq!(loss.tests.len(), 3);
    assert_eq!(report.check.tests_found, 55);
    assert_eq!(report.check.tests.len(), 50);
    assert!(
        report
            .check
            .tests_incomplete
            .iter()
            .any(|reason| reason.contains("50 of 55"))
    );
    assert!(loss.coverage.iter().any(|reason| reason.contains("55")));
}

#[test]
fn a_test_invoking_a_direct_caller_follows_the_test_touching_the_property() {
    let tests = "using Xunit;\npublic class RatingTests {\n    private void Configure(Rating item) { item.Stars = 9; }\n    [Fact] public void ThroughHelper() { Configure(new Rating()); }\n    [Fact] public void Direct() { var widget = new Rating(); widget.Stars = 5; }\n}\n";
    let repo = Repo::new(&[
        (PATH, COMPONENT),
        (TEST_PATH, tests),
        ("UI Tests/UI Tests.csproj", PROJECT),
    ]);
    repo.write(PATH, &COMPONENT.replace("[Parameter]", ""));
    let report = repo.report();
    let loss = &report.findings[0];
    let selected = loss
        .tests
        .iter()
        .map(|test| test.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(selected, ["Direct", "ThroughHelper"], "{loss:#?}");
    assert_ne!(loss.tests[0].reason, loss.tests[1].reason);
}

#[test]
fn a_contract_observed_in_an_inline_razor_component_includes_the_correct_source_side() {
    let code = "<p>@Stars</p>\n@code {\n    [Parameter] public int Stars { get; set; }\n}\n";
    let repo = Repo::new(&[("Rating.razor", code)]);
    repo.write("Rating.razor", &code.replace("[Parameter] ", ""));
    let report = repo.report();
    let loss = &report.findings[0];
    assert_eq!(loss.kind, FindingKind::MarkerRemoved);
    assert!(loss.subject.ends_with("Stars"));
    assert_eq!((loss.line, loss.side), (3, RevisionSide::Base));
}

#[test]
fn two_same_named_owners_do_not_transfer_a_marker_between_scopes() {
    let before = "namespace One { class Card { [Parameter] public int Width { get; set; } } }\nnamespace Two { class Card { public int Width { get; set; } } }\n";
    let repo = Repo::new(&[("Card.cs", before)]);
    repo.write("Card.cs", &before.replace("[Parameter] ", ""));
    let report = repo.report();
    assert_eq!(report.findings.len(), 1, "{report:#?}");
    assert_eq!(report.findings[0].line, 1);
    assert!(
        report.findings[0].subject.contains("One.Card.Width"),
        "{report:#?}"
    );
}

#[test]
fn decorator_evidence_points_to_the_start_of_the_base_decorated_declaration() {
    let before = "class Account:\n    @staticmethod\n    def balance(): return 0\n";
    let repo = Repo::new(&[("account.py", before)]);
    repo.write("account.py", &before.replace("    @staticmethod\n", ""));
    let report = repo.report();
    assert_eq!(report.findings[0].line, 2, "{report:#?}");
}

#[test]
fn a_nested_production_project_does_not_borrow_the_parent_test_runner() {
    let repo = Repo::new(&[
        (PATH, COMPONENT),
        (TEST_PATH, TEST),
        ("Other.sln", ""),
        ("UI Tests/Library.csproj", "<Project />"),
    ]);
    repo.write(PATH, &COMPONENT.replace("[Parameter]", ""));
    let report = repo.report();
    let test = &report.findings[0].tests[0];
    assert_eq!(test.path, TEST_PATH);
    assert!(test.command.is_none(), "{test:#?}");
    assert_eq!(report.check.tests_without_command_found, 1);
    assert!(report.check.broader_test_command.is_none());
}

#[test]
fn a_direct_test_site_survives_the_consumer_evidence_cap() {
    let reads = (0..12)
        .map(|n| format!("    public void Set{n}(Rating item) {{ item.Stars = {n}; }}\n"))
        .collect::<String>();
    let consumers = format!("class Clients {{\n{reads}}}\n");
    let repo = Repo::new(&[
        (PATH, COMPONENT),
        ("Clients.cs", &consumers),
        (TEST_PATH, TEST),
        ("UI Tests/UI Tests.csproj", PROJECT),
    ]);
    repo.write(PATH, &COMPONENT.replace("[Parameter]", ""));
    let report = repo.report();
    let evidence = &report.findings[0].evidence;
    assert!(
        evidence
            .iter()
            .take(4)
            .any(|e| e.path == TEST_PATH && e.line == 6),
        "{evidence:#?}"
    );
}

#[test]
fn a_lone_marker_or_route_delta_does_not_request_tests_even_with_a_runner() {
    let routes = "from flask import Flask\napp = Flask('shop')\ndef ship(): return 'ok'\napp.add_url_rule('/ship', view_func=ship, methods=['GET', 'POST'])\n";
    let repo = Repo::new(&[
        (PATH, COMPONENT),
        ("app.py", routes),
        ("pytest.ini", "[pytest]\n"),
        ("UI.csproj", PROJECT),
    ]);
    repo.write(PATH, &COMPONENT.replace("[Parameter]", ""));
    repo.write("app.py", &routes.replace(", 'POST'", ""));
    let report = repo.report();
    assert_eq!(report.findings.len(), 2, "{report:#?}");
    assert!(
        report.check.changes.is_empty(),
        "{:?}",
        report.check.changes
    );
    assert!(report.check.tests.is_empty());
    assert!(report.check.tests_incomplete.is_empty(), "{report:#?}");
    assert!(report.check.broader_test_command.is_none());
    for finding in report.findings {
        let mut json = serde_json::to_value(&finding).unwrap();
        assert_eq!(json["disposition"], "observed");
        json.as_object_mut().unwrap().remove("disposition");
        let historical: code_kb_core::Finding = serde_json::from_value(json).unwrap();
        assert_eq!(
            serde_json::to_value(historical).unwrap()["disposition"],
            "review"
        );
    }
}

#[test]
fn a_review_precedes_observations_and_retains_the_existing_shape_block() {
    let mut page = String::from("from flask import Flask\napp = Flask('demo')\n");
    for n in 0..4 {
        page += &format!("@app.post('/t{n}')\ndef send{n}(): return 'ok'\n");
    }
    let repo = Repo::new(&[
        ("routes.py", &page),
        (PATH, COMPONENT),
        (TEST_PATH, TEST),
        ("UI Tests/UI Tests.csproj", PROJECT),
        ("api.py", "def store(value): pass\ndef update(): store(1)\n"),
    ]);
    repo.write("routes.py", &page.replace("@app.post", "@app.get"));
    repo.write(PATH, &COMPONENT.replace("[Parameter]", ""));
    repo.write(
        "api.py",
        "def store(value, key): pass\ndef update(): store(1)\n",
    );
    let report = repo.report();
    assert_eq!(report.findings.len(), 5, "{report:#?}");
    assert_eq!(report.findings[0].kind, FindingKind::MarkerRemoved);
    assert_eq!(
        serde_json::to_value(&report.findings[0]).unwrap()["disposition"],
        "review"
    );
    assert_eq!(report.check.changes[0].proven.len(), 1);
    assert_eq!(report.check.tests.len(), 1);
    assert!(report.check.tests[0].contains("RatingTests.CustomStarCount"));
    assert!(
        !report
            .check
            .tests_incomplete
            .iter()
            .any(|reason| reason.contains("HTTP"))
    );
}

#[test]
fn python_marker_contracts_match_the_annotation_as_spelled() {
    let code = "def Audit(fn):\n    fn.Audit = True\n    return fn\n\nclass Ledger:\n    @Audit\n    def debit(self):\n        return 1\n";
    for (name, expected) in [("audit", 0), ("Audit", 1)] {
        let test = format!(
            "from ledger import Ledger\n\ndef test_audit():\n    assert Ledger.debit.{name} is True\n"
        );
        let repo = Repo::new(&[("ledger.py", code), ("tests/test_ledger.py", &test)]);
        repo.write("ledger.py", &code.replace("    @Audit\n", ""));
        let report = repo.report();
        assert_eq!(report.findings.len(), expected, "{name}: {report:#?}");
    }
}
