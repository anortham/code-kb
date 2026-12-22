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
