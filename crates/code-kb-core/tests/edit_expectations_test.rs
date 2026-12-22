mod verification;

use code_kb_core::{
    FindingDisposition, FindingKind, RevisionSide, VerificationReport, format_verification_report,
    format_verification_report_page,
};
use verification::Repo;

const CODE: &str = "class Account:\n    @property\n    def balance(self):\n        return 12345\n\n    def close(self):\n        pass\n";
const TEST: &str = "from ledger import Account\n\ndef test_amount():\n    account = Account()\n    assert account.balance == 12345\n";
const FILE: &str = "tests/test_amount.py";

fn project(extra: &[(&str, &str)]) -> Repo {
    let mut files = vec![
        ("ledger.py", CODE),
        (FILE, TEST),
        ("pytest.ini", "[pytest]\n"),
    ];
    files.extend_from_slice(extra);
    let repo = Repo::new(&files);
    repo.write("ledger.py", &CODE.replace("    @property\n", ""));
    repo
}

fn migrated() -> String {
    TEST.replace("account.balance", "account.balance()")
}

fn loss(report: &VerificationReport) -> &code_kb_core::Finding {
    report
        .findings
        .iter()
        .find(|item| item.kind == FindingKind::MarkerRemoved && item.subject == "Account.balance")
        .unwrap_or_else(|| panic!("{report:#?}"))
}

#[test]
fn a_paired_property_read_becoming_a_call_keeps_both_locations_without_claiming_success() {
    let repo = project(&[]);
    let fault = repo.report();
    let before = loss(&fault);
    assert_eq!(before.disposition, FindingDisposition::Review);
    assert!(before.tests.iter().any(|t| t.name == "test_amount"));
    repo.write(FILE, &migrated());
    let report = repo.report();
    let finding = loss(&report);
    assert_eq!(
        finding.disposition,
        FindingDisposition::UpdatedTogether,
        "{report:#?}"
    );
    assert_eq!(finding.evidence[0].side, RevisionSide::Base);
    assert_eq!(finding.evidence[1].side, RevisionSide::Current);
    for item in &finding.evidence[..2] {
        assert_eq!(item.path, FILE);
        assert_eq!(item.line, 5);
    }
    assert!(!serde_json::to_string(finding).unwrap().contains("12345"));
    for text in [
        format_verification_report(&report),
        format_verification_report_page(&report, 0, 1),
    ] {
        assert!(text.contains("updated_together"), "{text}");
        assert!(!text.contains("Tests to run"), "{text}");
        assert!(
            text.contains("assertion") && text.contains("call"),
            "{text}"
        );
        assert!(!text.contains("12345") && !text.contains("tests passed"));
    }
}

#[test]
fn unchanged_consumer_takes_priority_over_a_migrated_test() {
    let other = TEST.replace("test_amount", "test_still_reads");
    let repo = project(&[("tests/test_z.py", &other)]);
    repo.write(FILE, &migrated());
    let report = repo.report();
    let delta = loss(&report);
    assert_eq!(delta.disposition, FindingDisposition::Review, "{delta:#?}");
    assert_eq!(delta.tests[0].name, "test_still_reads", "{delta:#?}");
    assert!(
        delta
            .evidence
            .iter()
            .any(|e| e.path == "tests/test_z.py" && e.side == RevisionSide::Current)
    );
}

#[test]
fn matching_a_line_or_receiver_name_cannot_prove_a_migration() {
    let repo = project(&[]);
    for replacement in [
        TEST.replace("12345", "42"),
        TEST.replace("account.balance == 12345", "True"),
        TEST.replace("account.balance == 12345", "account.balance() != None"),
        migrated().replace("12345", "0"),
        migrated().replace("Account()", "Other()"),
        migrated().replace("test_amount", "test_renamed"),
        migrated()
            .replace("assert ", "print(")
            .replace("12345", "12345)"),
        migrated().replace("account.balance()", "getattr(account,'balance')()"),
        String::new(),
    ] {
        repo.write(FILE, &replacement);
        let report = repo.report();
        assert_ne!(
            loss(&report).disposition,
            FindingDisposition::UpdatedTogether,
            "{replacement}\n{report:#?}"
        );
    }
}

#[test]
fn rename_uses_the_base_path_and_an_untracked_copy_cannot_replace_it() {
    let repo = project(&[]);
    let moved = "tests/test_renamed.py";
    repo.git(&["mv", FILE, moved]);
    repo.write(moved, &migrated());
    let report = repo.report();
    let delta = loss(&report);
    assert_eq!(
        delta.disposition,
        FindingDisposition::UpdatedTogether,
        "{report:#?}"
    );
    assert_eq!(delta.evidence[0].path, FILE);
    assert_eq!(delta.evidence[1].path, moved);

    let fresh = project(&[]);
    std::fs::remove_file(fresh.root().join(FILE)).unwrap();
    fresh.write(moved, &migrated());
    let report = fresh.report();
    assert_ne!(
        loss(&report).disposition,
        FindingDisposition::UpdatedTogether
    );
}

#[test]
fn a_method_becoming_a_property_does_not_report_a_lost_descriptor() {
    let repo = Repo::new(&[("ledger.py", &CODE.replace("    @property\n", ""))]);
    repo.write("ledger.py", CODE);
    let report = repo.report();
    assert!(
        !report
            .findings
            .iter()
            .any(|item| item.kind == FindingKind::MarkerRemoved)
    );
}

#[test]
fn duplicate_owners_and_overloads_do_not_pair_by_declaration_order() {
    let ambiguous = format!("{CODE}\n{CODE}");
    let repo = Repo::new(&[("ledger.py", &ambiguous), (FILE, TEST)]);
    repo.write("ledger.py", &ambiguous.replacen("    @property\n", "", 1));
    repo.write(FILE, &migrated());
    let report = repo.report();
    assert!(report.findings.is_empty(), "{report:#?}");
    assert!(!report.check.cuts.is_empty());
}

#[test]
fn a_changed_http_status_is_not_a_matched_request_migration() {
    let api = "from flask import Flask\napp = Flask(__name__)\n@app.route('/submit', methods=['GET','POST'])\ndef submit(): return 'ok'\n";
    let test = "from api import app\n\ndef test_create():\n    assert app.test_client().post('/submit').status_code == 201\n";
    let repo = Repo::new(&[("api.py", api), ("tests/test_api.py", test)]);
    repo.write("api.py", &api.replace(",'POST'", ""));
    repo.write("tests/test_api.py", &test.replace("201", "404"));
    let report = repo.report();
    assert_eq!(report.findings[0].kind, FindingKind::RegistrationRemoved);
    assert_eq!(report.findings[0].disposition, FindingDisposition::Observed);
    assert!(
        report.findings[0]
            .coverage
            .iter()
            .any(|row| row.contains("reachability"))
    );
}

#[test]
fn an_independent_proven_break_keeps_its_tests_beside_a_paired_assertion() {
    let repo = project(&[
        (
            "pay.py",
            "def send(amount): pass\n\ndef checkout(): send(3)\n",
        ),
        (
            "tests/test_checkout.py",
            "from pay import checkout\n\ndef test_checkout():\n    checkout()\n",
        ),
    ]);
    repo.write(FILE, &migrated());
    repo.write(
        "pay.py",
        "def send(amount, merchant): pass\n\ndef checkout(): send(3)\n",
    );
    let report = repo.report();
    assert_eq!(
        loss(&report).disposition,
        FindingDisposition::UpdatedTogether,
        "{report:#?}"
    );
    assert!(report.check.changes.iter().any(|c| !c.proven.is_empty()));
    assert!(
        report
            .check
            .tests
            .iter()
            .any(|cmd| cmd.contains("test_checkout")),
        "{report:#?}"
    );
}

#[test]
fn a_reassigned_receiver_even_beside_a_real_construction_is_not_a_match() {
    let old = TEST.replace(
        "account = Account()",
        "other = Account()\n    account = Other()",
    );
    let source = format!("{CODE}\nclass Other:\n    balance = 12345\n");
    let repo = Repo::new(&[("ledger.py", &source), (FILE, &old)]);
    repo.write("ledger.py", &source.replace("    @property\n", ""));
    repo.write(FILE, &old.replace("account.balance", "account.balance()"));
    let report = repo.report();
    assert_ne!(
        loss(&report).disposition,
        FindingDisposition::UpdatedTogether,
        "{report:#?}"
    );
}

#[test]
fn missing_parse_evidence_prevents_discounting_an_apparent_migration() {
    let repo = project(&[("other.py", "def valid(): return False\n")]);
    repo.write(FILE, &migrated());
    repo.write("other.py", "def broken(\n");
    let report = repo.report();
    assert!(!report.check.cuts.is_empty(), "{report:#?}");
    assert_ne!(
        loss(&report).disposition,
        FindingDisposition::UpdatedTogether
    );
}

#[test]
fn a_deleted_assertion_keeps_its_original_test_location_as_a_review_concern() {
    let repo = project(&[]);
    repo.write(
        FILE,
        &TEST.replace(
            "assert account.balance == 12345",
            "assert account is not None",
        ),
    );
    let report = repo.report();
    let delta = loss(&report);
    assert_eq!(delta.disposition, FindingDisposition::Review, "{report:#?}");
    assert!(
        delta
            .evidence
            .iter()
            .any(|e| e.path == FILE && e.side == RevisionSide::Base && e.line == 5),
        "{delta:#?}"
    );
}
