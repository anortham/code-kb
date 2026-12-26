use code_kb_core::{
    Connection, Workspace, formatters::format_test_selection, open_read_only, ops::blast_radius_op,
    safe_tempdir, sync::scan_workspace, test_selection::select_diff_tests,
};
use std::{fs, path::Path, process::Command};

fn git(root: &Path, args: &[&str]) {
    let result = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "core.autocrlf=false",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Replay",
            "-c",
            "user.email=replay@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn changed(
    files: &[(&str, &str)],
    edits: &[(&str, &str)],
) -> (tempfile::TempDir, Workspace, Connection) {
    let temp = safe_tempdir();
    let root = temp.path();
    git(root, &["init", "-q"]);
    write_files(root, files);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    write_files(root, edits);
    let workspace = Workspace::new(root.to_path_buf());
    let db = root.join(".code-kb/artifact.db");
    scan_workspace(&workspace, &db, true).unwrap();
    let conn = open_read_only(&db).unwrap();
    (temp, workspace, conn)
}

const BASE: &str = "def convert(value):\n    return value\n";
const EDIT: &str = "def convert(value):\n    return value + 1\n";
const TESTS: &str = "from unit import convert\n\ndef test_first():\n    assert convert(1)\n\ndef test_second():\n    assert convert(2)\n";
const FILES: &[(&str, &str)] = &[
    ("unit.py", BASE),
    ("tests/test_unit.py", TESTS),
    ("pytest.ini", "[pytest]\n"),
];

#[test]
fn direct_commands_keep_impact_identities_and_credit_only_the_edited_line() {
    let (_temp, workspace, conn) = changed(FILES, &[("unit.py", EDIT)]);
    let before = blast_radius_op(&workspace, &conn, None, None, 2, 200).unwrap();
    let page = select_diff_tests(&workspace, &conn, 2, 0, 200).unwrap();
    assert_eq!(page.tests.len(), 2, "{page:#?}");
    assert_eq!(
        page.tests
            .iter()
            .map(|t| (&t.path, t.line))
            .collect::<Vec<_>>(),
        before
            .likely_tests
            .iter()
            .map(|t| (&t.path, t.line))
            .collect::<Vec<_>>()
    );
    for t in &page.tests {
        assert_eq!(t.changes.len(), 1);
        let c = &t.changes[0];
        assert_eq!(
            (c.path.as_str(), c.line, c.side),
            ("unit.py", 2, "worktree")
        );
        assert_eq!(t.evidence[0].change_index, 0);
        assert_eq!(t.evidence[0].relation, "direct");
        assert_eq!(t.evidence[0].hops, Some(1));
        assert!(t.command.as_ref().unwrap().contains(&t.name));
    }
    assert_eq!(
        blast_radius_op(&workspace, &conn, None, None, 2, 200).unwrap(),
        before
    );
    let text = format_test_selection(&page);
    assert!(
        text.contains("unit.py:2") && text.contains(page.tests[0].command.as_ref().unwrap()),
        "{text}"
    );
}

#[test]
fn a_test_through_a_helper_preserves_its_depth() {
    let tests = "from unit import convert\n\ndef prepare():\n    return convert(2)\n\ndef test_through_setup():\n    assert prepare()\n";
    let (_temp, ws, conn) = changed(
        &[("unit.py", BASE), ("tests/test_unit.py", tests)],
        &[("unit.py", EDIT)],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert_eq!(page.tests.len(), 1, "{page:#?}");
    assert_eq!(page.tests[0].name, "test_through_setup");
    assert_eq!(page.tests[0].evidence[0].hops, Some(2));
    assert_eq!(page.tests[0].evidence[0].relation, "caller");
    assert!(
        select_diff_tests(&ws, &conn, 1, 0, 3)
            .unwrap()
            .tests
            .is_empty()
    );
}

#[test]
fn clean_unsupported_and_stale_worktrees_are_distinct() {
    let (_temp, ws, conn) = changed(FILES, &[]);
    let clean = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(
        clean.clean && clean.broader_commands.is_empty(),
        "{clean:#?}"
    );
    fs::write(ws.root.join("payload.zzz"), "not indexed").unwrap();
    let unknown = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(!unknown.clean && !unknown.limits.is_empty() && unknown.tests.is_empty());
    let (_temp, ws, conn) = changed(FILES, &[("unit.py", EDIT)]);
    fs::write(ws.root.join("tests/test_unit.py"), "def test_other(): pass").unwrap();
    let stale = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(
        stale.tests.is_empty() && !stale.limits.is_empty(),
        "{stale:#?}"
    );
}

#[test]
fn paging_preserves_counts_and_rejects_overflow() {
    let (_temp, ws, conn) = changed(FILES, &[("unit.py", EDIT)]);
    for (offset, limit) in [(0, 0), (1, 1), (200, 5)] {
        let page = select_diff_tests(&ws, &conn, 2, offset, limit).unwrap();
        assert_eq!(page.tests_found, 2, "{page:#?}");
        assert_eq!(page.tests.len(), usize::from(offset == 1));
    }
    assert!(select_diff_tests(&ws, &conn, 2, usize::MAX, 1).is_err());
    assert!(select_diff_tests(&ws, &conn, 2, 0, 201).is_err());
}

#[test]
fn an_unknown_receiver_is_a_lead_and_never_a_specific_command() {
    let code = "class Handler:\n    def convert(self):\n        return 1\n";
    let tests = "def test_external(service):\n    assert service.convert()\n";
    let (_temp, ws, conn) = changed(
        &[("unit.py", code), ("test_external.py", tests)],
        &[("unit.py", &code.replace('1', "2"))],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(page.tests.is_empty(), "{page:#?}");
    assert_eq!(page.without_command_found, 1, "{page:#?}");
    assert_eq!(page.without_command[0].evidence[0].binding, "name_only");
}

#[test]
fn edited_tests_keep_their_own_identity() {
    let (_temp, ws, conn) = changed(
        FILES,
        &[(
            "tests/test_unit.py",
            &TESTS.replace("convert(2)", "convert(3)"),
        )],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert_eq!(page.tests_found, 1, "{page:#?}");
    let row = &page.tests[0];
    assert_eq!(row.name, "test_second");
    assert_eq!(row.evidence[0].relation, "edited_test");
    assert_eq!(row.evidence[0].hops, Some(0));
}

#[test]
fn nested_checkouts_are_ineligible_even_when_the_index_matches() {
    let (_temp, ws, conn) = changed(FILES, &[("unit.py", EDIT)]);
    git(&ws.root.join("tests"), &["init", "-q"]);
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert_eq!(page.tests_found, 0, "{page:#?}");
    assert!(!page.limits.is_empty());
}

#[cfg(unix)]
#[test]
fn an_external_test_symlink_with_matching_bytes_is_ineligible() {
    let (_temp, ws, conn) = changed(FILES, &[("unit.py", EDIT)]);
    let other = safe_tempdir();
    let old = ws.root.join("tests/test_unit.py");
    let new = other.path().join("test_unit.py");
    fs::rename(&old, &new).unwrap();
    std::os::unix::fs::symlink(&new, &old).unwrap();
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(page.tests.is_empty(), "{page:#?}");
}

#[test]
fn an_untyped_method_read_cannot_authorize_a_node_command() {
    let code = "export class View {\n  render() { return 1; }\n}\n";
    let tests =
        "import test from 'node:test';\ntest('external', () => {\n    return app.render;\n});\n";
    let (_temp, ws, conn) = changed(
        &[
            ("src/view.js", code),
            ("test/view.test.js", tests),
            ("package.json", r#"{"scripts":{"test":"node --test"}}"#),
        ],
        &[("src/view.js", &code.replace('1', "2"))],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(page.tests.is_empty(), "{page:#?}");
    assert_eq!(page.without_command_found, 1, "{page:#?}");
    assert_eq!(page.without_command[0].evidence[0].binding, "unknown");
}

#[test]
fn duplicate_and_commandless_locations_do_not_use_up_a_specific_slot() {
    let shadowed = "from unit import convert\n\ndef test_same():\n    assert convert(1)\n\ndef test_same():\n    assert convert(2)\n\ndef test_valid():\n    assert convert(3)\n";
    let (_temp, ws, conn) = changed(
        &[("unit.py", BASE), ("tests/test_unit.py", shadowed)],
        &[("unit.py", EDIT)],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 1).unwrap();
    assert_eq!(page.tests_found, 1, "{page:#?}");
    assert_eq!(page.tests[0].name, "test_valid");
    assert_eq!(page.without_command_found, 2, "{page:#?}");
    assert_eq!(page.without_command.len(), 1);
    let next = select_diff_tests(&ws, &conn, 2, 1, 1).unwrap();
    assert!(next.tests.is_empty());
    assert_eq!(next.without_command.len(), 1);
    assert_ne!(page.without_command[0].line, next.without_command[0].line);
    assert_eq!(page.limits, next.limits);
}

#[test]
fn commands_for_tests_within_a_nested_package_never_borrow_an_outer_runner() {
    let code = "export function convert(x) {return x;}\n";
    let tests = "import {convert} from './unit';\ntest('it works', () => { convert(1); });\n";
    let (_temp, ws, conn) = changed(
        &[
            ("package.json", r#"{"scripts":{"test":"jest"}}"#),
            ("nested/package.json", "{}"),
            ("nested/unit.js", code),
            ("nested/unit.test.js", tests),
        ],
        &[("nested/unit.js", &code.replace("return x", "return x+1"))],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(
        page.tests.is_empty() && page.broader_commands.is_empty(),
        "{page:#?}"
    );
    assert_eq!(page.without_command_found, 1, "{page:#?}");
    assert!(!page.without_command[0].reason.is_empty());
}

#[cfg(unix)]
#[test]
fn option_paths_and_terminal_escape_sequences_never_become_commands() {
    let odd_path = "--override/test_unit.py";
    let escape = "tests/test_\u{1b}[2J.py";
    let (_temp, ws, conn) = changed(
        &[("unit.py", BASE), (odd_path, TESTS), (escape, TESTS)],
        &[("unit.py", EDIT)],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 200).unwrap();
    let text = format_test_selection(&page);
    assert!(!text.contains('\u{1b}'), "{text:?}");
    assert!(page.tests.is_empty(), "{page:#?}");
}

#[test]
fn one_answer_covers_the_staged_unstaged_and_untracked_edits() {
    let (_temp, ws, _) = changed(FILES, &[("unit.py", EDIT)]);
    git(&ws.root, &["add", "unit.py"]);
    write_files(
        &ws.root,
        &[
            (
                "tests/test_unit.py",
                &TESTS.replace("convert(1)", "convert(3)"),
            ),
            (
                "tests/test_extra.py",
                "def test_added():\n    assert True\n",
            ),
        ],
    );
    let db = ws.root.join(".code-kb/artifact.db");
    scan_workspace(&ws, &db, true).unwrap();
    let conn = open_read_only(&db).unwrap();
    let page = select_diff_tests(&ws, &conn, 2, 0, 200).unwrap();
    let paths: std::collections::BTreeSet<_> = page
        .tests
        .iter()
        .flat_map(|t| t.changes.iter().map(|c| c.path.as_str()))
        .collect();
    assert_eq!(
        paths,
        std::collections::BTreeSet::from(["unit.py", "tests/test_unit.py", "tests/test_extra.py"]),
        "{page:#?}"
    );
}

#[test]
fn a_large_unknown_diff_reports_its_cut_without_echoing_every_path() {
    let (_temp, ws, conn) = changed(FILES, &[]);
    for i in 0..210 {
        fs::write(ws.root.join(format!("generated{i}.unindexed")), "data").unwrap();
    }
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(page.limits.len() <= 6, "{} limits", page.limits.len());
    assert!(page.limits.iter().any(|s| s.contains("200")));
    assert!(page.tests.is_empty());
}

#[test]
fn comparable_direct_tests_cover_another_edit_before_repeating_the_first() {
    let unit = "def alpha():\n    return 1\n\ndef beta():\n    return 2\n";
    let tests = "from unit import alpha, beta\n\ndef test_a():\n    assert alpha()\n\ndef test_b():\n    assert alpha()\n\ndef test_c():\n    assert alpha()\n\ndef test_z():\n    assert beta()\n";
    let (_temp, ws, conn) = changed(
        &[("unit.py", unit), ("test_pair.py", tests)],
        &[("unit.py", &unit.replace("return ", "return 3 + "))],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 2).unwrap();
    assert_eq!(page.tests_found, 4, "{page:#?}");
    assert_eq!(
        page.tests
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["test_a", "test_z"]
    );
    let next = select_diff_tests(&ws, &conn, 2, 2, 2).unwrap();
    assert_eq!(
        next.tests
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["test_b", "test_c"]
    );
    let all = select_diff_tests(&ws, &conn, 2, 0, 200).unwrap();
    assert_eq!(
        all.tests,
        page.tests.into_iter().chain(next.tests).collect::<Vec<_>>()
    );
}

#[test]
fn changed_tests_and_longer_paths_follow_a_direct_consumer() {
    let unit = "def convert(value):\n    return value\n\ndef caller():\n    return convert(3)\n";
    let tests = "from unit import convert, caller\n\ndef test_self():\n    assert True\n\ndef test_indirect():\n    assert caller()\n\ndef test_direct():\n    assert convert(4)\n";
    let (_temp, ws, conn) = changed(
        &[("unit.py", unit), ("test_scope.py", tests)],
        &[
            ("unit.py", &unit.replace("return value", "return value + 1")),
            ("test_scope.py", &tests.replace("True", "1")),
        ],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert_eq!(
        page.tests
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["test_direct", "test_indirect", "test_self"],
        "{page:#?}"
    );
    assert_eq!(page, select_diff_tests(&ws, &conn, 2, 0, 3).unwrap());
}

#[test]
fn one_test_credits_multiple_subjects_with_a_bounded_origin_list() {
    let unit = "def alpha(): return 1\ndef beta(): return 1\ndef gamma(): return 1\ndef delta(): return 1\n";
    let tests = "from unit import alpha,beta,gamma,delta\n\ndef test_everything():\n    assert alpha() + beta() + gamma() + delta()\n";
    let (_temp, ws, conn) = changed(
        &[("unit.py", unit), ("test_all.py", tests)],
        &[("unit.py", &unit.replace('1', "2"))],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert_eq!(page.tests_found, 1, "{page:#?}");
    assert_eq!(page.tests[0].changes.len(), 3, "{page:#?}");
    assert_eq!(page.tests[0].changes_omitted, 1);
    assert_eq!(
        page.tests[0]
            .evidence
            .iter()
            .map(|e| e.change_index)
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
}

#[test]
fn six_changed_functions_retain_five_verified_subjects_and_disclose_the_cut() {
    let mut unit = String::new();
    let mut tests = String::new();
    for i in 1..=6 {
        unit.push_str(&format!("def adjust_{i}():\n    return 0\n\n"));
        tests.push_str(&format!(
            "from unit import adjust_{i}\n\ndef test_adjust_{i}():\n    assert adjust_{i}()\n\n"
        ));
    }
    let (_temp, ws, conn) = changed(
        &[("unit.py", &unit), ("test_six.py", &tests)],
        &[("unit.py", &unit.replace('0', "1"))],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 200).unwrap();
    assert_eq!(page.tests_found, 5, "{page:#?}");
    assert_eq!(page.without_command_found, 1);
    assert!(page.limits.iter().any(|l| l.contains("five")));
}

#[test]
fn a_fixture_credits_only_tests_taking_it_in_scope() {
    let fixture = "import pytest\n\n@pytest.fixture\ndef seed():\n    return 2\n";
    let (_temp, ws, conn) = changed(
        &[
            ("a/conftest.py", fixture),
            (
                "a/test_a.py",
                "def test_yes(seed):\n    assert seed\n\ndef test_no():\n    assert True\n",
            ),
            ("b/test_b.py", "def test_other(seed):\n    assert seed\n"),
        ],
        &[("a/conftest.py", &fixture.replace('2', "3"))],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert_eq!(page.tests.len(), 1, "{page:#?}");
    assert_eq!(page.tests[0].name, "test_yes");
    assert_eq!(page.tests[0].evidence[0].relation, "fixture");
}

const CSPROJ: &str =
    "<Project><PropertyGroup><IsTestProject>true</IsTestProject></PropertyGroup></Project>";
#[test]
fn removing_a_component_annotation_keeps_only_tests_on_the_right_owner() {
    let code = "namespace Demo;\npublic partial class Gauge {\n    [Parameter]\n    public int Count { get; set; }\n}\n";
    let tests = "using Bunit;\nusing Xunit;\nnamespace Demo.Tests;\npublic class SampleTests {\n    [Fact]\n    public void Another() {\n        var context = new TestContext();\n        var view = context.RenderComponent<Other>();\n        view.SetParametersAndRender(args => args.Add(p => p.Count, 4));\n    }\n    [Fact]\n    public void ChangesCount() {\n        var context = new TestContext();\n        var view = context.RenderComponent<Gauge>();\n        view.SetParametersAndRender(args => args.Add(p => p.Count, 4));\n    }\n}\n";
    let (_temp, ws, conn) = changed(
        &[
            ("src/Gauge.razor.cs", code),
            ("src/Gauge.razor", "<span>@Count</span>\n"),
            (
                "src/Other.cs",
                "namespace Demo;\npublic class Other { public int Count { get; set; } }\n",
            ),
            ("tests/SampleTests.cs", tests),
            ("tests/Unit.csproj", CSPROJ),
        ],
        &[("src/Gauge.razor.cs", &code.replace("    [Parameter]\n", ""))],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert_eq!(page.tests.len(), 1, "{page:#?}");
    assert_eq!(page.tests[0].name, "ChangesCount");
    assert_eq!(page.tests[0].changes[0].side, "head");
    assert_eq!(page.tests[0].changes[0].line, 3);
    assert_eq!(page.tests[0].evidence[0].relation, "owner");
}

#[test]
fn a_nearer_fixture_shadows_the_changed_parameter_even_with_an_alias() {
    let fixture = "import pytest\n\n@pytest.fixture\ndef seed():\n    return 2\n";
    let child = "import pytest\n\n@pytest.fixture(name='seed')\ndef local_seed():\n    return 7\n";
    let (_temp, ws, conn) = changed(
        &[
            ("conftest.py", fixture),
            ("sub/conftest.py", child),
            (
                "sub/test_child.py",
                "def test_local(seed):\n    assert seed\n",
            ),
        ],
        &[("conftest.py", &fixture.replace('2', "4"))],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(page.tests.is_empty(), "{page:#?}");
    assert!(page.limits.iter().any(|l| l.contains("fixture")));
}

#[test]
fn a_deleted_declaration_and_changed_import_do_not_credit_an_adjacent_function() {
    let code = "import os\n\ndef kept():\n    return 1\n\ndef removed():\n    return 2\n";
    let (_temp, ws, conn) = changed(
        &[
            ("unit.py", code),
            (
                "test_unit.py",
                "from unit import kept\n\ndef test_kept():\n    assert kept()\n",
            ),
        ],
        &[("unit.py", "import sys\n\ndef kept():\n    return 1\n")],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(page.tests.is_empty(), "{page:#?}");
    assert!(!page.limits.is_empty());
}

#[test]
fn a_new_member_reaches_metadata_enumeration_but_not_other_member_calls() {
    let code = "namespace Api;\npublic class Shape {\n    public int First() => 1;\n}\n";
    let tests = "using Xunit;\nusing Api;\nnamespace Tests;\npublic class ShapeTests {\n    [Fact]\n    public void Enumerate() {\n        Assert.NotEmpty(typeof(Shape).GetMethods());\n    }\n    [Fact]\n    public void UseFirst() {\n        Assert.Equal(1, new Shape().First());\n    }\n    [Fact]\n    public void OtherType() {\n        var first = typeof(Shape); var list = typeof(string).GetMethods();\n    }\n}\n";
    let (_temp, ws, conn) = changed(
        &[
            ("Shape.cs", code),
            ("tests/ShapeTests.cs", tests),
            ("tests/Test.csproj", CSPROJ),
        ],
        &[(
            "Shape.cs",
            &code.replace("}\n", "    public int Second() => 2;\n}\n"),
        )],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert_eq!(
        page.tests
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["Enumerate"],
        "{page:#?}"
    );
    assert_eq!(page.tests[0].evidence[0].relation, "owner");
    assert_eq!(page.tests[0].evidence[0].binding, "likely");
}

#[test]
fn sharing_a_factory_does_not_prove_method_path_or_dynamic_dispatch() {
    let app = "from flask import Flask\n\ndef build_one():\n    app = Flask(__name__)\n    app.add_url_rule('/items', view_func=list_items, methods=['GET', 'POST'])\n    return app\n\ndef list_items():\n    return 'ok'\n";
    let tests = "from one import build_one\nfrom two import build_two\n\ndef test_get():\n    assert build_one().test_client().get('/items')\n\ndef test_other_app():\n    assert build_two().test_client().post('/items')\n\ndef test_dynamic():\n    path = '/items'\n    assert build_one().test_client().post(path)\n";
    let (_temp, ws, conn) = changed(
        &[
            ("one.py", app),
            ("two.py", &app.replace("build_one", "build_two")),
            ("test_web.py", tests),
        ],
        &[("one.py", &app.replace(", 'POST'", ""))],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert_eq!(
        page.tests
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["test_get", "test_dynamic"],
        "{page:#?}"
    );
    assert!(
        page.tests
            .iter()
            .all(|t| t.evidence[0].relation == "factory" && t.reason.contains("unverified")),
        "{page:#?}"
    );
}

#[test]
fn cutting_a_large_fanout_preserves_direct_tests_and_reports_incomplete_discovery() {
    let mut uses = String::from("from unit import convert\n");
    for n in 0..202 {
        uses.push_str(&format!(
            "\ndef test_call_{n}():\n    assert convert({n})\n"
        ));
    }
    let (_temp, ws, conn) = changed(
        &[("unit.py", BASE), ("test_calls.py", &uses)],
        &[("unit.py", EDIT)],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 200).unwrap();
    assert!(!page.tests.is_empty(), "{:#?}", page.limits);
    assert_eq!(page.tests_found + page.without_command_found, 200);
    assert!(page.limits.iter().any(|l| l.contains("200")));
}

#[test]
fn missing_registration_facts_leave_direct_tests_and_disclose_the_gap() {
    let (_temp, ws, conn) = changed(FILES, &[("unit.py", EDIT)]);
    drop(conn);
    let db = ws.root.join(".code-kb/artifact.db");
    let writable = Connection::open(&db).unwrap();
    writable
        .execute_batch("DROP TABLE structural_facts")
        .unwrap();
    drop(writable);
    let conn = open_read_only(&db).unwrap();
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert_eq!(page.tests_found, 2, "{page:#?}");
    assert!(
        page.limits
            .iter()
            .any(|l| l.contains("facts were unavailable")),
        "{page:#?}"
    );
}

#[test]
fn sibling_stub_keeps_runtime_calls() {
    let (_temp, workspace, conn) = changed(
        &[
            ("pkg/__init__.py", "from .unit import *\n"),
            (
                "pkg/unit.py",
                "__all__ = ['convert']\ndef convert(value):\n    return value\n",
            ),
            (
                "pkg/unit.pyi",
                "from typing import overload\n@overload\ndef convert(value: int) -> int: ...\n@overload\ndef convert(value: str) -> str: ...\n",
            ),
            (
                "test_use.py",
                "from pkg.unit import convert\nimport pkg as p\ndef test_direct():\n    assert convert(1)\ndef test_alias():\n    assert p.convert(2)\n",
            ),
            ("pytest.ini", "[pytest]\n"),
        ],
        &[(
            "pkg/unit.py",
            "__all__ = ['convert']\ndef convert(value):\n    return value + 1\n",
        )],
    );
    let page = select_diff_tests(&workspace, &conn, 2, 0, 3).unwrap();
    assert_eq!(page.tests.len(), 2, "{page:#?}");
}

#[test]
fn stub_does_not_prove_dynamic_exports_or_shadowed_imports() {
    let (_temp, workspace, conn) = changed(
        &[
            ("pkg/__init__.py", "from .unit import *\n"),
            (
                "pkg/unit.py",
                "__all__ = names()\ndef convert(value):\n    return value\n",
            ),
            ("pkg/unit.pyi", "def convert(value: int) -> int: ...\n"),
            (
                "test_use.py",
                "import pkg as p\nfrom pkg.unit import convert\ndef test_alias():\n    assert p.convert(2)\ndef test_shadow(convert):\n    assert convert(2)\n",
            ),
            ("pytest.ini", "[pytest]\n"),
        ],
        &[(
            "pkg/unit.py",
            "__all__ = names()\ndef convert(value):\n    return value + 1\n",
        )],
    );
    let page = select_diff_tests(&workspace, &conn, 2, 0, 3).unwrap();
    assert!(page.tests.is_empty(), "{page:#?}");
}

#[test]
fn inline_construction_requires_the_imported_owner() {
    let (_temp, workspace, conn) = changed(
        &[
            (
                "unit.py",
                "class Unit:\n    def count(self):\n        return 1\n",
            ),
            (
                "other.py",
                "class Other:\n    def count(self):\n        return 2\n",
            ),
            (
                "test_use.py",
                "from unit import Unit\nfrom other import Other\ndef test_right():\n    assert Unit().count()\ndef test_wrong():\n    assert Other().count()\ndef test_factory(create):\n    assert create().count()\ndef test_shadow(Unit):\n    assert Unit().count()\ndef test_local():\n    obj = Unit()\n    assert obj.count()\ndef test_rebind():\n    obj = Unit()\n    obj = Other()\n    assert obj.count()\n",
            ),
            ("pytest.ini", "[pytest]\n"),
        ],
        &[(
            "unit.py",
            "class Unit:\n    def count(self):\n        return 2\n",
        )],
    );
    let page = select_diff_tests(&workspace, &conn, 2, 0, 3).unwrap();
    assert_eq!(
        page.tests
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["test_right", "test_local"],
        "{page:#?}"
    );
}

#[test]
fn go_inline_literal_requires_the_imported_owner() {
    let (_temp, workspace, conn) = changed(
        &[
            ("go.mod", "module example.org/shop\n\ngo 1.21\n"),
            (
                "unit/item.go",
                "package unit\ntype Unit struct{}\nfunc (Unit) Count() int { return 1 }\n",
            ),
            (
                "other/item.go",
                "package other\ntype Unit struct{}\nfunc (Unit) Count() int { return 1 }\n",
            ),
            (
                "use_test.go",
                "package shop\nimport \"testing\"\nimport u \"example.org/shop/unit\"\nimport o \"example.org/shop/other\"\nfunc TestRight(t *testing.T) {\n if (u.Unit{}).Count()!=1 { t.Fail() }\n}\nfunc TestLocal(t *testing.T) {\n obj := u.Unit{}\n if obj.Count()!=1 { t.Fail() }\n}\nfunc TestWrong(t *testing.T) {\n if (o.Unit{}).Count()!=1 { t.Fail() }\n}\n",
            ),
        ],
        &[(
            "unit/item.go",
            "package unit\ntype Unit struct{}\nfunc (Unit) Count() int { return 2 }\n",
        )],
    );
    let page = select_diff_tests(&workspace, &conn, 2, 0, 3).unwrap();
    assert_eq!(
        page.tests
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["TestRight", "TestLocal"],
        "{page:#?}"
    );
}

#[test]
fn go_wrapper_uses_the_imported_package_only() {
    for (path, expected) in [("rates/charge.go", 1), ("other/charge.go", 0)] {
        let (_temp, workspace, conn) = changed(
            &[
                ("go.mod", "module example.org/cart\n\ngo 1.22\n"),
                (
                    "rates/charge.go",
                    "package rates\nfunc Charge() int { return 1 }\n",
                ),
                (
                    "other/charge.go",
                    "package other\nfunc Charge() int { return 1 }\n",
                ),
                (
                    "cart.go",
                    "package cart\nimport r \"example.org/cart/rates\"\nfunc Quote() int { return r.Charge() }\n",
                ),
                (
                    "cart_test.go",
                    "package cart\nimport \"testing\"\nfunc TestQuote(t *testing.T) { if Quote()!=1 { t.Fail() } }\n",
                ),
            ],
            &[(
                path,
                &format!(
                    "package {}\nfunc Charge() int {{ return 2 }}\n",
                    path.split('/').next().unwrap()
                ),
            )],
        );
        let page = select_diff_tests(&workspace, &conn, 2, 0, 3).unwrap();
        assert_eq!(page.tests.len(), expected, "{page:#?}");
    }
}

#[test]
fn python_field_requires_matching_factory_and_no_override() {
    for (subclass, expected) in [("pass", 1), ("rate = Other()", 0)] {
        let src = format!(
            "class Price:\n    def total(self):\n        return 1\nclass Other:\n    def total(self):\n        return 3\ndef create() -> Price:\n    return Price()\nclass Base:\n    rate: Price = create()\nclass Cart(Base):\n    {subclass}\n"
        );
        let (_temp, workspace, conn) = changed(
            &[
                ("price.py", &src),
                (
                    "test_cart.py",
                    "from price import Cart\ndef test_rate():\n    cart = Cart()\n    assert cart.rate.total()\ndef test_shadow(Cart):\n    cart = Cart()\n    assert cart.rate.total()\ndef test_write():\n    cart = Cart()\n    cart.rate = None\n    assert cart.rate.total()\n",
                ),
                ("pytest.ini", "[pytest]\n"),
            ],
            &[("price.py", &src.replace("return 1", "return 2"))],
        );
        let page = select_diff_tests(&workspace, &conn, 2, 0, 3).unwrap();
        assert_eq!(page.tests.len(), expected, "{page:#?}");
        assert!(page.tests.iter().all(|t| t.name == "test_rate"));
    }
}

#[test]
fn removed_python_value_requires_a_getter_read_on_the_old_owner() {
    for (replacement, expected) in [
        ("    cost = 3\n", 1),
        ("", 1),
        ("    amount = 2\n    cost = 3\n", 0),
    ] {
        let src = "class Bill:\n    amount = 2\n    @property\n    def total(self):\n        return self.amount\n";
        let (_temp, workspace, conn) = changed(
            &[
                ("bill.py", src),
                (
                    "test_bill.py",
                    "from bill import Bill\ndef test_total():\n    bill = Bill()\n    assert bill.total\n",
                ),
                ("pytest.ini", "[pytest]\n"),
            ],
            &[("bill.py", &src.replace("    amount = 2\n", replacement))],
        );
        let page = select_diff_tests(&workspace, &conn, 2, 0, 3).unwrap();
        assert_eq!(page.tests.len(), expected, "{page:#?}");
    }
}

#[test]
fn dispatch_keys_require_matching_literal_and_runner() {
    let src = "const up = x => x;\nconst down = x => -x;\nconst table = { yes: up, no: up };\nfunction route(key) { return table[key](); }\nconst separate = {yes: up, no: up};\nfunction proxy(k) { return separate[k](); }\nmodule.exports = {route,proxy};\n";
    for configured in [false, true] {
        let (_temp, workspace, conn) = changed(
            &[
                (
                    "package.json",
                    if configured {
                        r#"{"scripts":{"test":"node --test"}}"#
                    } else {
                        "{}"
                    },
                ),
                ("api.js", src),
                (
                    "api.test.js",
                    "const test = require('node:test');\nconst {route,proxy} = require('./api');\ntest('one', () => route('yes'));\ntest('two', () => route('no'));\ntest('three', () => route(process.env.MODE));\ntest('separate', () => proxy('yes'));\n",
                ),
            ],
            &[("api.js", &src.replacen("yes: up", "yes: down", 1))],
        );
        let page = select_diff_tests(&workspace, &conn, 2, 0, 3).unwrap();
        assert_eq!(
            page.tests
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            ["one"],
            "{page:#?}"
        );
        assert!(
            page.tests[0]
                .command
                .as_deref()
                .unwrap()
                .starts_with("node --test-name-pattern ")
        );
    }
}

#[test]
fn direct_node_tests_need_an_unambiguous_import_or_runner() {
    for (package, binding, expected) in [
        ("{}", "const test = require('node:test');", true),
        ("{}", "import {test} from 'node:test';", true),
        ("{}", "import test from 'node:test';", true),
        ("{}", "// const test = require('node:test');", false),
        ("{}", "const test = require('./runner');", false),
        (
            "{}",
            "const require = () => () => {}; const test = require('node:test');",
            false,
        ),
        ("{}", "let test = require('node:test'); test = fake;", false),
        ("{", "const test = require('node:test');", false),
        ("{}", "import {mock as test} from 'node:test';", false),
        ("{}", "import {test as other} from 'node:test';", false),
        (
            r#"{"scripts":{"test":"custom"}}"#,
            "const test = require('node:test');",
            false,
        ),
        (
            r#"{"scripts":{"test":"jest"}}"#,
            "const test = require('node:test');",
            false,
        ),
    ] {
        let src = "function route() {return 1;}\nmodule.exports = {route};\n";
        let test = format!(
            "{binding}\nconst {{route}} = require('./api');\ntest('one', () => route());\n"
        );
        let (_temp, workspace, conn) = changed(
            &[
                ("package.json", r#"{"scripts":{"test":"vitest"}}"#),
                ("pkg/package.json", package),
                ("pkg/api.js", src),
                ("pkg/api.test.js", &test),
            ],
            &[("pkg/api.js", &src.replace("return 1", "return 2"))],
        );
        let page = select_diff_tests(&workspace, &conn, 2, 0, 3).unwrap();
        assert_eq!(
            page.tests.len(),
            usize::from(expected),
            "{binding} {package} {page:#?}"
        );
        if expected {
            let command = page.tests[0].command.as_deref().unwrap();
            assert!(command.contains("node --test-name-pattern "), "{page:#?}");
            assert!(command.ends_with(" api.test.js"), "{page:#?}");
        }
    }
}

#[test]
fn go_wrapper_checks_module_boundaries_replacements_and_build_variants() {
    for (extra_path, extra, expected) in [
        ("notes.md", "No other package.", 1),
        (
            "go.mod",
            "module example.org/cart\n\ngo 1.22\nreplace example.org/cart/rates => ../external\n",
            0,
        ),
        ("rates/go.mod", "module example.org/cart/rates\n", 0),
        (
            "rates/alt.go",
            "//go:build alternate\n\npackage rates\nfunc Charge() int { return 5 }\n",
            0,
        ),
    ] {
        let (_temp, workspace, conn) = changed(
            &[
                ("go.mod", "module example.org/cart\n\ngo 1.22\n"),
                (
                    "rates/price.go",
                    "//go:build !alternate\n\npackage rates\nfunc Charge() int { return 1 }\n",
                ),
                (
                    "quote.go",
                    "package cart\nimport r \"example.org/cart/rates\"\nfunc Quote() int { return r.Charge() }\n",
                ),
                (
                    "quote_test.go",
                    "package cart_test\nimport \"testing\"\nimport c \"example.org/cart\"\nfunc TestQuote(t *testing.T) { if c.Quote()!=1 { t.Fail() } }\n",
                ),
                (extra_path, extra),
            ],
            &[(
                "rates/price.go",
                "//go:build !alternate\n\npackage rates\nfunc Charge() int { return 2 }\n",
            )],
        );
        let page = select_diff_tests(&workspace, &conn, 2, 0, 3).unwrap();
        assert_eq!(page.tests.len(), expected, "{extra_path} {page:#?}");
    }
}

#[test]
fn previous_index_tracks_head_and_expires_with_the_session() {
    use code_kb_core::test_selection::select_with_previous;
    let source =
        "class Card:\n    fee = 5\n    @property\n    def cost(self):\n        return self.fee\n";
    let edit = source.replace("fee = 5", "fee = 2 + 3");
    let (temp, ws, conn) = changed(
        &[
            ("card.py", source),
            (
                "test_card.py",
                "from card import Card\n\ndef test_cost():\n    card = Card()\n    assert card.cost == 5\n",
            ),
        ],
        &[("card.py", &edit)],
    );
    let mut cache = Default::default();
    let check = temp.path().join(".code-kb/check");
    let selected = |cache: &mut _| {
        select_with_previous(&ws, &conn, 2, 0, 3, cache)
            .unwrap()
            .tests
    };
    assert_eq!(selected(&mut cache)[0].name, "test_cost");
    let index = fs::read_dir(&check)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
        .join("base.db");
    assert!(index.exists());
    assert_eq!(selected(&mut cache)[0].name, "test_cost");
    assert!(index.exists());
    git(temp.path(), &["commit", "-qam", "new base"]);
    assert!(selected(&mut cache).is_empty());
    assert!(!index.exists());
    write_files(temp.path(), &[("card.py", source)]);
    drop(conn);
    let db = temp.path().join(".code-kb/artifact.db");
    scan_workspace(&ws, &db, true).unwrap();
    let conn = open_read_only(&db).unwrap();
    assert_eq!(
        select_with_previous(&ws, &conn, 2, 0, 3, &mut cache)
            .unwrap()
            .tests
            .len(),
        1
    );
    drop(cache);
    assert!(!check.exists());
}

#[test]
fn custom_allocation_requires_every_return_to_keep_the_allocated_instance() {
    for (statement, safe) in [
        ("item.count = 1", true),
        ("item = Other()", false),
        ("if flag: return Other()", false),
    ] {
        let src = format!(
            "class Box:\n    def __new__(cls, flag):\n        item = object.__new__(cls)\n        {statement}\n        return item\n    def size(self):\n        return 2\n\nclass Other:\n    def size(self):\n        return 4\n"
        );
        let (_temp, ws, conn) = changed(
            &[
                ("box.py", &src),
                (
                    "test_box.py",
                    "from box import Box\n\ndef test_size():\n    assert Box(True).size() == 2\n",
                ),
            ],
            &[("box.py", &src.replace("return 2", "return 3"))],
        );
        let result = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
        let marked:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM symbols WHERE json_extract(metadata_json,'$.returns_allocation')=1)",[],|r|r.get(0)).unwrap();
        assert_eq!(
            result.tests.len(),
            usize::from(safe && marked),
            "{statement} {result:#?}"
        );
    }
}

#[test]
fn dispatch_entries_belong_only_to_the_referenced_value() {
    for ext in ["js", "jsx", "ts", "tsx"] {
        let path = format!("dispatch.{ext}");
        let types = if matches!(ext, "ts" | "tsx") {
            "interface active { hot: () => number }"
        } else {
            ""
        };
        let source = format!(
            "{types}\nfunction format() {{ return 1; }}\n\
             const hidden = {{ hot: format }};\n\
             function shadow(hidden, key) {{ return hidden[key](); }}\n\
             const active = {{ hot: format }};\n\
             function route(key) {{ return active[key](); }}\n"
        );
        let (_temp, _ws, conn) = changed(&[(&path, &source)], &[]);
        let mut statement = conn.prepare(
            "SELECT name, kind FROM symbols WHERE json_type(metadata_json, '$.dispatch_entries') = 'object'"
        ).unwrap();
        let owners = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            owners,
            [("active".to_owned(), "variable".to_owned())],
            "{ext}"
        );
    }
}

#[test]
fn static_dispatch_matches_one_literal_across_script_languages() {
    for ext in ["js", "jsx", "ts", "tsx"] {
        let path = format!("format.{ext}");
        let test = format!("format.test.{ext}");
        let src = "const copy = x => x;\nconst table = { red: copy, blue: copy };\nexport function paint(key) { return table[key](1); }\n";
        let suite = format!(
            "import {{ test }} from 'vitest';\nimport {{paint}} from './format.{ext}';\ntest('warm', () => paint('red'));\ntest('cold', () => paint('blue'));\ntest('unknown', () => paint(process.env.KEY));\n"
        );
        let (_temp, ws, conn) = changed(
            &[
                ("package.json", r#"{"scripts":{"test":"vitest run"}}"#),
                (&path, src),
                (&test, &suite),
            ],
            &[(&path, &src.replace("red: copy", "red: x => x + 1"))],
        );
        let result = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
        let marked:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM symbols WHERE json_type(metadata_json,'$.dispatch_entries')='object')",[],|r|r.get(0)).unwrap();
        if marked {
            assert_eq!(
                result
                    .tests
                    .iter()
                    .map(|t| t.name.as_str())
                    .collect::<Vec<_>>(),
                ["warm"],
                "{ext} {result:#?}"
            );
        } else {
            assert!(result.tests.is_empty(), "{ext} {result:#?}");
        }
    }
}

#[test]
fn go_local_reassignment_drops_construction_proof() {
    let src = "package box\ntype Item struct{}\nfunc (Item) Size() int { return 1 }\n";
    let (_temp, ws, conn) = changed(
        &[
            ("go.mod", "module example.org/box\n\ngo 1.21\n"),
            ("item.go", src),
            (
                "item_test.go",
                "package box\nimport \"testing\"\nfunc TestLocal(t *testing.T) {\n item := Item{}\n if item.Size()!=1 { t.Fail() }\n}\nfunc TestInline(t *testing.T) { if (Item{}).Size()!=1 { t.Fail() } }\nfunc TestRebind(t *testing.T) {\n var item interface{ Size() int } = Item{}\n item = other{}\n if item.Size()!=2 { t.Fail() }\n}\ntype other struct{}\nfunc (other) Size() int { return 2 }\n",
            ),
        ],
        &[("item.go", &src.replace("return 1", "return 3"))],
    );
    let result = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    let mut names = result
        .tests
        .iter()
        .map(|t| t.name.as_str())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["TestInline", "TestLocal"], "{result:#?}");
}

#[test]
fn python_stubs_cannot_supply_a_body_or_hide_a_direct_module_binding() {
    let stub = "def cost() -> int: ...\n";
    let source = "__all__ = ['cost']\ndef cost():\n    return 1\n";
    let tests = "import pkg as p\nfrom pkg.item import cost\ndef test_direct():\n    assert cost()==1\ndef test_alias():\n    assert p.cost()==1\n";
    for (extra, init, expected) in [
        ("rival.py", "from .item import *\n", true),
        (
            "pkg/other.py",
            "from .item import *\nfrom .other import *\n",
            true,
        ),
        ("pkg/item/__init__.py", "from .item import *\n", false),
    ] {
        let (_temp, ws, conn) = changed(
            &[
                ("pkg/__init__.py", init),
                ("pkg/item.py", source),
                ("pkg/item.pyi", stub),
                ("test_use.py", tests),
                (extra, "def cost():\n    return 3\n"),
            ],
            &[("pkg/item.py", &source.replace("return 1", "return 2"))],
        );
        let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
        assert_eq!(
            page.tests.iter().any(|t| t.name == "test_direct"),
            expected,
            "{extra} {page:#?}"
        );
        if extra != "rival.py" {
            assert!(
                !page.tests.iter().any(|t| t.name == "test_alias"),
                "{extra} {page:#?}"
            );
        }
    }
    let (_temp, ws, conn) = changed(
        &[
            ("pkg/item.pyi", stub),
            (
                "test_use.py",
                "from pkg.item import cost\ndef test_direct():\n    assert cost() == 1\n",
            ),
        ],
        &[("pkg/item.pyi", "def cost() -> float: ...\n")],
    );
    let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
    assert!(page.tests.is_empty(), "{page:#?}");
}
#[test]
fn python_package_alias_uses_only_the_named_wildcard_export() {
    let tests = "import pkg as p\ndef test_alias():\n    assert p.cost()==1\n";
    let source = "__all__ = ['cost']\ndef cost():\n    return 1\n";
    for (stub, init, list, caller, expected) in [
        (false, "from .item import *\n", source, tests, true),
        (true, "from .item import *\n", source, tests, true),
        (
            false,
            "from .item import *\n",
            "__all__ = ['cost']\n__all__.clear()\ndef cost():\n    return 1\n",
            tests,
            false,
        ),
        (false, "from .other import *\n", source, tests, false),
        (
            false,
            "from .item import *\nfrom .other import *\n",
            source,
            tests,
            false,
        ),
        (
            false,
            "from .item import *\n",
            "__all__ = []\ndef cost():\n    return 1\n",
            tests,
            false,
        ),
        (
            false,
            "from .item import *\n",
            "__all__ = names()\ndef cost():\n    return 1\n",
            tests,
            false,
        ),
        (
            false,
            "from .item import *\n",
            source,
            "from pkg import other as p\ndef test_alias():\n    assert p.cost()==3\n",
            false,
        ),
    ] {
        let mut files = vec![
            ("pkg/__init__.py", init),
            ("pkg/item.py", list),
            ("pkg/other.py", "def cost():\n    return 3\n"),
            ("test_use.py", caller),
        ];
        if stub {
            files.push(("pkg/item.pyi", "def cost() -> int: ...\n"));
        }
        let (_temp, ws, conn) = changed(
            &files,
            &[("pkg/item.py", &list.replace("return 1", "return 2"))],
        );
        let page = select_diff_tests(&ws, &conn, 2, 0, 3).unwrap();
        assert_eq!(
            page.tests.iter().any(|t| t.name == "test_alias"),
            expected,
            "{files:?} {page:#?}"
        );
    }
}
