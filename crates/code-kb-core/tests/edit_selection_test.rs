mod verification;
use code_kb_core::{FindingDisposition, FindingKind};
use verification::Repo;

const PRICES: &str = r#"def tracked(f):
    f.tracked = True
    return f

class Prices:
    @tracked
    def net(self): return 1
    @tracked
    def gross(self): return 2
    @tracked
    def margin(self): return 3
"#;

const INSPECT: &str = r#"from prices import Prices

def test_wrong_family():
    assert not hasattr(Prices, 'archived')

def test_pricing_contract():
    assert all(getattr(v, 'tracked', False) for k, v in vars(Prices).items() if not k.startswith('_'))

def test_wrap():
    assert Prices().gross() > 0
"#;

#[test]
fn member_enumeration_survives_constructor_fanout_and_the_wrong_family() {
    let mut suite = String::from("from prices import Prices\n");
    for n in 0..8 {
        suite.push_str(&format!(
            "def test_other_{n}():\n    assert Prices().gross() == 2\n"
        ));
    }
    suite.push_str(INSPECT.trim_start_matches("from prices import Prices"));
    let repo = Repo::new(&[
        ("prices.py", PRICES),
        ("tests/test_contract.py", &suite),
        ("pytest.ini", "[pytest]\n"),
    ]);
    repo.write(
        "prices.py",
        &format!("{PRICES}    def tax(self): return 4\n"),
    );
    let report = repo.report();
    let hint = &report.findings[0];
    assert_eq!(hint.kind, FindingKind::MissingConvention);
    assert_eq!(hint.disposition, FindingDisposition::Review);
    assert_eq!(hint.tests.len(), 3, "{report:#?}");
    let first = &hint.tests[0];
    assert_eq!(first.name, "test_pricing_contract");
    assert!(first.reason.as_deref().unwrap().contains("Prices"));
    assert_eq!(
        first.command.as_deref(),
        Some(report.check.tests[0].as_str())
    );
    assert!(report.check.tests[0].ends_with("::test_pricing_contract"));
    assert!(hint.coverage.iter().any(|row| row.contains("11")));
    assert_eq!(report.check.tests_found, 11);
    repo.write(
        "prices.py",
        &format!("{PRICES}    @tracked\n    def tax(self): return 4\n"),
    );
    assert!(repo.report().findings.is_empty());
}

#[test]
fn an_owner_only_serializer_is_evidence_without_a_repair_request() {
    let code = "using System.Text.Json.Serialization;\npublic class Item {\n    [JsonIgnore]\n    public int Code { get; set; }\n}\n";
    let tests = r#"using Xunit;
using System.Text.Json;
public class WireTests {
    [Fact] public void RoundTrip() {
        var item = new Item();
        var text = JsonSerializer.Serialize(item);
        Assert.DoesNotContain("Code", text);
    }
}
"#;
    let repo = Repo::new(&[("Item.cs", code), ("tests/WireTests.cs", tests)]);
    repo.write("Item.cs", &code.replace("    [JsonIgnore]\n", ""));
    let report = repo.report();
    let delta = &report.findings[0];
    assert_eq!(delta.disposition, FindingDisposition::Observed);
    assert_eq!(delta.tests.len(), 1, "{report:#?}");
    let test = &delta.tests[0];
    assert!(test.reason.as_deref().unwrap().contains("Item"));
    assert!(test.command.is_none());
    assert!(report.check.tests.is_empty());
    assert!(report.check.tests_without_command.is_empty());
    assert!(report.check.broader_test_command.is_none());
}

#[test]
fn specific_member_tests_beat_owner_candidates_and_keep_scoped_commands() {
    let tests =
        format!("{INSPECT}\ndef test_direct():\n    item = Prices()\n    assert item.net() == 1\n");
    let repo = Repo::new(&[
        ("pkg/prices.py", PRICES),
        ("pkg/tests/test_prices.py", &tests),
        ("pkg/pytest.ini", "[pytest]\n"),
        ("package.json", r#"{"scripts":{"test":"jest"}}"#),
    ]);
    repo.write("pkg/prices.py", &PRICES.replacen("    @tracked\n", "", 1));
    let report = repo.report();
    let delta = &report.findings[0];
    assert_eq!(delta.disposition, FindingDisposition::Review);
    assert_eq!(delta.tests[0].name, "test_direct", "{report:#?}");
    assert!(report.check.tests[0].contains("test_direct"));
    assert!(
        report
            .check
            .tests
            .iter()
            .all(|c| c.contains("pytest") && !c.contains("jest"))
    );
    assert_eq!(
        report
            .check
            .tests
            .iter()
            .filter(|c| c.contains("test_direct"))
            .count(),
        1
    );
    assert!(
        report
            .check
            .tests
            .iter()
            .any(|c| c.contains("test_pricing_contract"))
    );
}

#[test]
fn owner_helpers_keep_their_reason_and_same_named_tests_in_other_files_stay_distinct() {
    let one = "from prices import Prices\n\ndef members():\n    return vars(Prices)\n\ndef test_metadata():\n    assert members()\n";
    let two =
        "from prices import Prices\n\ndef test_metadata():\n    assert Prices().gross() > 0\n";
    let repo = Repo::new(&[
        ("prices.py", PRICES),
        ("tests/test_first.py", one),
        ("tests/test_second.py", two),
        ("pytest.ini", "[pytest]\n"),
    ]);
    repo.write(
        "prices.py",
        &format!("{PRICES}    def tax(self): return 4\n"),
    );
    let report = repo.report();
    let tests = &report.findings[0].tests;
    assert_eq!(tests.len(), 2, "{report:#?}");
    let helper = tests
        .iter()
        .find(|t| t.path == "tests/test_first.py")
        .unwrap();
    assert!(
        helper.reason.as_deref().unwrap().contains("caller"),
        "{helper:#?}"
    );
    assert_ne!(tests[0].command, tests[1].command);
    assert_eq!(report.check.tests.len(), 2);
}

#[test]
fn a_helper_in_another_language_cannot_supply_a_same_named_type_use() {
    let repo = Repo::new(&[
        ("prices.py", PRICES),
        (
            "tests/test_other.js",
            "class Prices {}\ntest('unrelated', () => { new Prices(); });\n",
        ),
        ("package.json", r#"{"scripts":{"test":"node --test"}}"#),
    ]);
    repo.write(
        "prices.py",
        &format!("{PRICES}    def tax(self): return 4\n"),
    );
    let report = repo.report();
    assert!(report.findings[0].tests.is_empty(), "{report:#?}");
    assert!(report.check.tests.is_empty());
    assert!(report.check.broader_test_command.is_none());
}

#[test]
fn a_reflection_use_of_a_java_type_does_not_invent_a_runner() {
    let base = "public class Invoice {\n @Audit public void first() {}\n @Audit public void second() {}\n @Audit public void third() {}\n}\n";
    let tests = "import org.junit.jupiter.api.Test;\nclass InvoiceTest {\n @Test void publicMethods() { for (var m : Invoice.class.getDeclaredMethods()) { assert m.isAnnotationPresent(Audit.class); } }\n}\n";
    let repo = Repo::new(&[
        ("src/Invoice.java", base),
        ("tests/InvoiceTest.java", tests),
    ]);
    repo.write(
        "src/Invoice.java",
        &base.replace("\n}", "\n public void added() {}\n}"),
    );
    let report = repo.report();
    let test = report.findings[0]
        .tests
        .first()
        .unwrap_or_else(|| panic!("{report:#?}"));
    assert!(test.name.contains("publicMethods"));
    assert!(test.command.is_none());
    assert_eq!(report.check.tests_without_command.len(), 1);
    assert_eq!(report.check.tests_without_command[0].reason, test.reason);
}
