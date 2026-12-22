mod verification;

use code_kb_core::{FindingDisposition, FindingKind};
use verification::Repo;

const LEDGER: &str = "def audit(function):\n    function.audit = True\n    return function\n\nclass Ledger:\n    @audit\n    def debit(self):\n        return 1\n\n    @audit\n    def credit(self):\n        return 2\n";

fn removed_marker(tests: &str, extra: &[(&str, &str)]) -> code_kb_core::VerificationReport {
    let mut files = vec![("ledger.py", LEDGER), ("tests/test_ledger.py", tests)];
    files.extend_from_slice(extra);
    let repo = Repo::new(&files);
    repo.write(
        "ledger.py",
        &LEDGER.replacen("    @audit\n    def debit", "    def debit", 1),
    );
    repo.report()
}

#[test]
fn an_exact_resolved_member_marker_read_keeps_a_custom_contract_actionable() {
    let tests = "from ledger import Ledger\n\ndef test_debit_keeps_audit():\n    assert Ledger.debit.audit is True\n\ndef test_credit_keeps_audit():\n    assert Ledger.credit.audit is True\n\ndef test_only_uses_owner():\n    assert Ledger() is not None\n";
    let repo = Repo::new(&[("ledger.py", LEDGER), ("tests/test_ledger.py", tests)]);
    repo.write(
        "ledger.py",
        &LEDGER.replacen("    @audit\n    def debit", "    def debit", 1),
    );

    let report = repo.report();

    assert_eq!(report.findings.len(), 1, "{report:#?}");
    let finding = &report.findings[0];
    assert_eq!(finding.kind, FindingKind::MarkerRemoved);
    assert_eq!(finding.disposition, FindingDisposition::Review);
    assert!(
        finding
            .tests
            .iter()
            .any(|test| test.name == "test_debit_keeps_audit"),
        "{report:#?}"
    );
}

#[test]
fn the_same_owner_different_member_does_not_confirm_the_target_marker() {
    let report = removed_marker(
        "from ledger import Ledger\n\ndef test_credit_keeps_audit():\n    assert Ledger.credit.audit is True\n",
        &[],
    );

    assert!(report.findings.is_empty(), "{report:#?}");
    assert!(report.check.tests.is_empty());
}

#[test]
fn a_name_only_reference_does_not_confirm_the_target_marker() {
    let report = removed_marker(
        "from ledger import Ledger\n\ndef test_mentions_audit():\n    marker_name = 'audit'\n    assert marker_name == 'audit'\n",
        &[],
    );

    assert!(report.findings.is_empty(), "{report:#?}");
    assert!(report.check.tests.is_empty());
}

#[test]
fn owner_construction_does_not_confirm_a_member_marker() {
    let report = removed_marker(
        "from ledger import Ledger\n\ndef test_builds_owner():\n    assert Ledger() is not None\n",
        &[],
    );

    assert!(report.findings.is_empty(), "{report:#?}");
    assert!(report.check.tests.is_empty());
}

#[test]
fn writing_the_marker_attribute_does_not_confirm_its_contract() {
    let report = removed_marker(
        "from ledger import Ledger\n\ndef test_rewrites_marker():\n    Ledger.debit.audit = True\n",
        &[],
    );

    assert!(report.findings.is_empty(), "{report:#?}");
    assert!(report.check.tests.is_empty());
}

#[test]
fn a_same_named_member_on_a_different_owner_does_not_confirm_the_target_marker() {
    let tests = "from ledger import Ledger\n\nclass Archive:\n    @staticmethod\n    def debit():\n        return 1\n\ndef test_archive_keeps_audit():\n    assert Archive.debit.audit is True\n";
    let report = removed_marker(tests, &[]);

    assert!(report.findings.is_empty(), "{report:#?}");
    assert!(report.check.tests.is_empty());
}

#[test]
fn a_marker_read_with_different_case_does_not_confirm_the_contract() {
    let report = removed_marker(
        "from ledger import Ledger\n\ndef test_audit_name():\n    assert Ledger.debit.Audit is True\n",
        &[],
    );

    assert!(report.findings.is_empty(), "{report:#?}");
    assert!(report.check.tests.is_empty());
}
