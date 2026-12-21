mod verification;
use code_kb_core::{FindingKind, RevisionSide};
use verification::Repo;

const PATH: &str = "Period.cs";
const PEERS: &str = "   [Pure] public int Plus() => 1;\n   [Pure] public int Minus() => 2;\n   [Pure] public int Negate() => 3;\n";
const ADD: &str = "   public int Normalize() => 4;\n";

fn period(members: &str) -> String {
    format!("public partial class Period {{\n{members}}}\n")
}

#[test]
fn a_missing_marker_needs_three_unanimous_preexisting_peers_with_the_same_visibility() {
    let members = format!("{PEERS}   private int Local() => 1;\n");
    let repo = Repo::new(&[(PATH, &period(&members))]);
    repo.write(PATH, &period(&format!("{members}{ADD}")));
    let report = repo.report();
    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let hint = &report.findings[0];
    assert_eq!(hint.kind, FindingKind::MissingConvention);
    assert_eq!(hint.subject, "Period.Normalize");
    assert_eq!(
        (&*hint.path, hint.line, hint.side),
        (PATH, 6, RevisionSide::Current)
    );
    assert!(
        hint.evidence.iter().any(|row| row.reason.contains("3 of 3")
            && row.reason.contains("Pure")
            && row.side == RevisionSide::Base),
        "{hint:#?}"
    );
    repo.write(PATH, &period(&format!("{members}[Pure] {ADD}")));
    assert!(repo.report().findings.is_empty());
    repo.write(
        PATH,
        &period(&format!("{members}{}", ADD.replace("public", "private"))),
    );
    assert!(repo.report().findings.is_empty());
}

#[test]
fn the_context_threshold_and_more_members_added_together_do_not_establish_a_new_convention() {
    for members in [
        PEERS.replace("[Pure] public int Plus", "public int Plus"),
        PEERS.lines().take(2).collect::<Vec<_>>().join("\n"),
    ] {
        let repo = Repo::new(&[(PATH, &period(&members))]);
        repo.write(
            PATH,
            &period(&format!(
                "{members}\n   [Pure] public int Divide() => 1;\n{ADD}"
            )),
        );
        assert!(repo.report().findings.is_empty());
    }
}

#[test]
fn a_moved_or_renamed_method_and_added_overloads_are_not_new_convention_targets() {
    let repo = Repo::new(&[(PATH, &period(&format!("{PEERS}{ADD}")))]);
    repo.write(
        PATH,
        &period(&format!("{PEERS}{}", ADD.replace("Normalize", "Simplify"))),
    );
    assert!(repo.report().findings.is_empty());
    let overload_repo = Repo::new(&[(PATH, &period(PEERS))]);
    overload_repo.write(
        PATH,
        &period(&format!("{PEERS}   public int Plus(int value) => value;\n")),
    );
    assert!(overload_repo.report().findings.is_empty());
    let moved = Repo::new(&[(PATH, &period(PEERS)), ("Extra.cs", &period(ADD))]);
    moved.write(PATH, &period(&format!("{PEERS}{ADD}")));
    moved.write("Extra.cs", &period(""));
    assert!(moved.report().findings.is_empty());
}

#[test]
fn a_new_file_and_an_untracked_partial_class_do_not_supply_historical_peers() {
    let fresh = period(&format!("{PEERS}{ADD}"));
    let repo = Repo::new(&[(PATH, &period(PEERS))]);
    repo.write("Other.cs", &fresh.replace("Period", "Other"));
    repo.write("Extra.cs", &period(ADD));
    let report = repo.report();
    assert!(report.findings.is_empty());
    assert!(
        report
            .check
            .cuts
            .iter()
            .any(|cut| cut.contains("pre-existing")),
        "{report:#?}"
    );
    repo.write(PATH, &format!("\n{}", period(PEERS)));
    assert!(repo.report().findings.is_empty());
}

#[test]
fn without_a_commit_the_check_never_infers_a_convention_from_current_files() {
    let repo = Repo::new(&[]);
    repo.write(PATH, &period(&format!("{PEERS}{ADD}")));
    code_kb_core::scan_workspace(
        &code_kb_core::Workspace::new(repo.root().to_owned()),
        &repo.root().join(".code-kb/artifact.db"),
        true,
    )
    .unwrap();
    let report = repo.report();
    assert_eq!(report.check.rev, "no commits");
    assert!(report.findings.is_empty());
}

#[test]
fn an_annotation_key_used_through_a_different_carrier_does_not_satisfy_the_convention() {
    let base = "#[derive(Debug)]\npub struct First;\n#[derive(Debug)]\npub struct Second;\n#[derive(Debug)]\npub struct Third;\n";
    let repo = Repo::new(&[("lib.rs", base)]);
    repo.write("lib.rs", &format!("{base}#[Debug]\npub struct Fourth;\n"));
    let report = repo.report();
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.kind == FindingKind::MissingConvention
                && finding.subject == "Fourth"
                && finding
                    .evidence
                    .iter()
                    .any(|e| e.reason.contains("derive(Debug)"))),
        "{report:#?}"
    );
}

#[test]
fn losing_a_peer_in_the_same_diff_does_not_turn_a_changed_convention_into_a_hint() {
    let repo = Repo::new(&[(PATH, &period(PEERS))]);
    repo.write(
        PATH,
        &period(&format!("{}{ADD}", PEERS.replacen("[Pure] ", "", 1))),
    );
    let report = repo.report();
    assert_eq!(report.findings.len(), 1, "{report:#?}");
    assert_eq!(report.findings[0].kind, FindingKind::MarkerRemoved);
}

#[test]
fn the_same_three_peer_requirement_applies_to_file_level_definitions() {
    let peers = "@checked\ndef begin(): pass\n@checked\ndef commit(): pass\n@checked\ndef rollback(): pass\n";
    let repo = Repo::new(&[("tx.py", peers)]);
    repo.write("tx.py", &format!("{peers}def savepoint(): pass\n"));
    let report = repo.report();
    assert_eq!(report.findings.len(), 1, "{report:#?}");
    assert_eq!(report.findings[0].subject, "savepoint");
    assert_eq!(report.findings[0].kind, FindingKind::MissingConvention);
    repo.write(
        "tx.py",
        &format!("{peers}@checked\ndef savepoint(): pass\n"),
    );
    assert!(repo.report().findings.is_empty());
}

#[test]
fn a_shape_cut_does_not_create_a_new_member_from_a_cross_file_move() {
    let moved = Repo::new(&[(PATH, &period(PEERS)), ("ZExtra.cs", &period(ADD))]);
    moved.write(PATH, &period(&format!("{PEERS}{ADD}")));
    moved.write("ZExtra.cs", &period(""));
    let db = moved.root().join(".code-kb/artifact.db");
    let conn = code_kb_core::open_read_only(&db).unwrap();
    let report = code_kb_core::verify_edit_with(
        &code_kb_core::Workspace::new(moved.root().to_owned()),
        &db,
        &conn,
        code_kb_core::BaseRequest::Head,
        code_kb_core::EditLimits {
            files: 1,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(report.findings.is_empty(), "{report:#?}");
    assert!(
        report.check.cuts.iter().any(|cut| cut.contains("move")),
        "{report:#?}"
    );
}

#[test]
fn a_lost_route_decorator_with_marked_siblings_has_only_one_explanation() {
    let routes = "from flask import Flask\napp = Flask(__name__)\n@app.post('/one')\ndef one(): return 'a'\n@app.post('/two')\ndef two(): return 'b'\n@app.post('/three')\ndef three(): return 'c'\n";
    let repo = Repo::new(&[("app.py", routes)]);
    repo.write("app.py", &routes.replace("@app.post('/one')\n", ""));
    let report = repo.report();
    assert_eq!(report.findings.len(), 1, "{report:#?}");
    assert_eq!(report.findings[0].kind, FindingKind::RegistrationRemoved);
}

#[test]
fn a_superficially_similar_decorator_change_cannot_prove_a_new_route_contract() {
    let routes = "from flask import Flask\napp = Flask(__name__)\n@app.get('/one')\ndef one(): return 'a'\n@app.get('/two')\ndef two(): return 'b'\n@app.get('/three')\ndef three(): return 'c'\n";
    let repo = Repo::new(&[("app.py", routes)]);
    repo.write(
        "app.py",
        &routes.replace("@app.get('/one')", "@app.route('/one', methods=['GET'])"),
    );
    let report = repo.report();
    assert!(report.findings.is_empty(), "{report:#?}");
}

#[test]
fn a_mixed_shape_and_route_report_does_not_claim_that_no_test_reaches_the_change() {
    let before = "from flask import Flask\napp = Flask(__name__)\n@app.route('/register', methods=['GET','POST'])\ndef register(): return 'ok'\n";
    let repo = Repo::new(&[("app.py", before), ("pytest.ini", "[pytest]\n")]);
    repo.write(
        "app.py",
        &before
            .replace(",'POST'", "")
            .replace("register():", "register(name):"),
    );
    let report = repo.report();
    assert!(!report.check.changes.is_empty());
    assert_eq!(report.findings.len(), 1, "{report:#?}");
    for text in [
        code_kb_core::format_verification_report(&report),
        code_kb_core::format_verification_report_page(&report, 0, 1),
    ] {
        assert!(!text.contains("No test reaches"), "{text}");
        assert!(text.contains("Broader test command: `pytest`"), "{text}");
    }
}
