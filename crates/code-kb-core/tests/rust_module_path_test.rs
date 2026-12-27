use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use code_kb_core::{
    LabeledSite, ReferenceReport, SiteLabel, Workspace, blast_radius_op, edit_check_op,
    find_julie_extract_binary, open_read_only, reference_report, safe_tempdir, scan_workspace,
    select_reference_target,
};

struct Repo {
    root: PathBuf,
    db: PathBuf,
    _temp: tempfile::TempDir,
}

fn scanned_repo(files: &[(&str, &str)]) -> Repo {
    find_julie_extract_binary().expect("julie-extract binary must be present for tests");
    let temp = safe_tempdir();
    let root = temp.path().to_path_buf();
    for (path, content) in files {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, content).unwrap();
    }
    let db = root.join(".code-kb").join("artifact.db");
    scan_workspace(&Workspace::new(root.clone()), &db, true).expect("scan failed");
    Repo {
        root,
        db,
        _temp: temp,
    }
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"])
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
}

fn report(repo: &Repo, name: &str, path: &str) -> ReferenceReport {
    let conn = open_read_only(&repo.db).unwrap();
    let target = select_reference_target(&conn, name, Some(path)).unwrap();
    reference_report(&conn, &repo.root, &target, false).unwrap()
}

fn site<'a>(report: &'a ReferenceReport, path: &str) -> &'a LabeledSite {
    let sites: Vec<_> = report
        .sites
        .iter()
        .filter(|site| site.site.path == path)
        .collect();
    assert_eq!(sites.len(), 1, "{path}: {sites:#?}");
    sites[0]
}

fn labels(repo: &Repo, name: &str, targets: &[&str], caller: &str) -> Vec<SiteLabel> {
    targets
        .iter()
        .map(|target| site(&report(repo, name, target), caller).label)
        .collect()
}

const CARGO: (&str, &str) = (
    "Cargo.toml",
    "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
);

fn sibling_modules() -> Repo {
    scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod css;\nmod rust;\n"),
        (
            "src/css/mod.rs",
            "mod relationships;\n\npub fn run_css() -> u32 {\n    relationships::extract(1)\n}\n",
        ),
        (
            "src/css/relationships.rs",
            "pub fn extract(x: u32) -> u32 {\n    x\n}\n",
        ),
        (
            "src/rust/mod.rs",
            "mod relationships;\n\npub fn run_rust() -> u32 {\n    relationships::extract(2)\n}\n",
        ),
        (
            "src/rust/relationships.rs",
            "pub fn extract(x: u32) -> u32 {\n    x + 1\n}\n",
        ),
    ])
}

#[test]
fn a_child_module_path_proves_only_the_function_of_that_child() {
    let repo = sibling_modules();
    let targets = ["src/css/relationships.rs", "src/rust/relationships.rs"];

    assert_eq!(
        labels(&repo, "extract", &targets, "src/css/mod.rs"),
        [SiteLabel::Proven, SiteLabel::Excluded]
    );
    assert_eq!(
        labels(&repo, "extract", &targets, "src/rust/mod.rs"),
        [SiteLabel::Excluded, SiteLabel::Proven]
    );
}

#[test]
fn an_excluded_module_path_names_the_file_it_reaches() {
    let repo = sibling_modules();
    let report = report(&repo, "extract", "src/css/relationships.rs");

    assert_eq!(
        site(&report, "src/rust/mod.rs").basis,
        "`relationships::extract` is in `src/rust/relationships.rs`"
    );
}

#[test]
fn blast_radius_follows_only_the_module_that_the_path_names() {
    let repo = sibling_modules();
    let conn = open_read_only(&repo.db).unwrap();
    let result = blast_radius_op(
        &Workspace::new(repo.root.clone()),
        &conn,
        Some("extract"),
        Some("src/css/relationships.rs"),
        2,
        20,
    )
    .unwrap();
    let names: Vec<_> = result
        .impacted_symbols
        .iter()
        .map(|symbol| symbol.name.as_str())
        .collect();

    assert_eq!(names, ["run_css"]);
}

#[test]
fn a_module_bound_by_use_super_is_the_sibling_of_the_caller() {
    let caller = "use super::helpers;\n\npub fn go() -> u32 {\n    helpers::text()\n}\n";
    let helpers = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod c;\nmod lua;\n"),
        ("src/c/mod.rs", "mod helpers;\nmod walk;\n"),
        ("src/c/helpers.rs", helpers),
        ("src/c/walk.rs", caller),
        ("src/lua/mod.rs", "mod helpers;\nmod walk;\n"),
        ("src/lua/helpers.rs", helpers),
        ("src/lua/walk.rs", caller),
    ]);

    assert_eq!(
        labels(
            &repo,
            "text",
            &["src/c/helpers.rs", "src/lua/helpers.rs"],
            "src/c/walk.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Excluded]
    );
}

#[test]
fn crate_super_and_renamed_module_paths_reach_the_module_they_spell() {
    let helpers = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod c;\nmod lua;\nmod helpers;\n"),
        ("src/helpers.rs", helpers),
        (
            "src/c/mod.rs",
            "mod helpers;\nmod by_crate;\nmod by_super;\nmod by_super_twice;\nmod by_rename;\n",
        ),
        ("src/c/helpers.rs", helpers),
        (
            "src/c/by_crate.rs",
            "pub fn a() -> u32 {\n    crate::helpers::text()\n}\n",
        ),
        (
            "src/c/by_super.rs",
            "pub fn b() -> u32 {\n    super::helpers::text()\n}\n",
        ),
        (
            "src/c/by_super_twice.rs",
            "pub fn c() -> u32 {\n    super::super::helpers::text()\n}\n",
        ),
        (
            "src/c/by_rename.rs",
            "use crate::lua::helpers as lua_text;\n\npub fn d() -> u32 {\n    lua_text::text()\n}\n",
        ),
        ("src/lua/mod.rs", "pub mod helpers;\n"),
        ("src/lua/helpers.rs", helpers),
    ]);
    let targets = ["src/helpers.rs", "src/c/helpers.rs", "src/lua/helpers.rs"];
    let (proven, excluded) = (SiteLabel::Proven, SiteLabel::Excluded);

    for (caller, expected) in [
        ("src/c/by_crate.rs", [proven, excluded, excluded]),
        ("src/c/by_super.rs", [excluded, proven, excluded]),
        ("src/c/by_super_twice.rs", [proven, excluded, excluded]),
        ("src/c/by_rename.rs", [excluded, excluded, proven]),
    ] {
        assert_eq!(
            labels(&repo, "text", &targets, caller),
            expected,
            "{caller}"
        );
    }
}

#[test]
fn an_inline_test_module_reads_paths_from_its_own_depth() {
    let helpers = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod c;\nmod helpers;\n"),
        ("src/helpers.rs", helpers),
        (
            "src/c/mod.rs",
            "mod helpers;\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn by_glob() {\n        assert_eq!(helpers::text(), 1);\n    }\n}\n",
        ),
        ("src/c/helpers.rs", helpers),
        (
            "src/c/walk.rs",
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn by_super() {\n        assert_eq!(super::super::helpers::text(), 1);\n    }\n}\n",
        ),
    ]);
    let targets = ["src/helpers.rs", "src/c/helpers.rs"];

    for caller in ["src/c/mod.rs", "src/c/walk.rs"] {
        assert_eq!(
            labels(&repo, "text", &targets, caller),
            [SiteLabel::Excluded, SiteLabel::Proven],
            "{caller}"
        );
    }
}

#[test]
fn a_reexport_leads_to_the_file_that_defines_the_function() {
    let repo = scanned_repo(&[
        CARGO,
        (
            "src/lib.rs",
            "mod named;\nmod starred;\n\npub fn a() -> u32 {\n    named::text()\n}\n",
        ),
        ("src/main.rs", "fn main() {\n    app::starred::text();\n}\n"),
        ("src/named/mod.rs", "mod inner;\npub use inner::text;\n"),
        ("src/named/inner.rs", "pub fn text() -> u32 {\n    1\n}\n"),
        (
            "src/starred/mod.rs",
            "mod inner;\npub use self::inner::*;\n",
        ),
        ("src/starred/inner.rs", "pub fn text() -> u32 {\n    2\n}\n"),
    ]);
    let targets = ["src/named/inner.rs", "src/starred/inner.rs"];

    assert_eq!(
        labels(&repo, "text", &targets, "src/lib.rs"),
        [SiteLabel::Proven, SiteLabel::Excluded]
    );
    assert_eq!(
        labels(&repo, "text", &targets, "src/main.rs"),
        [SiteLabel::Excluded, SiteLabel::Proven]
    );
}

#[test]
fn a_path_to_a_module_file_never_proves_a_function_of_a_deeper_file() {
    let repo = scanned_repo(&[
        CARGO,
        (
            "src/lib.rs",
            "mod util;\n\npub fn a() -> u32 {\n    util::text()\n}\n",
        ),
        (
            "src/util/mod.rs",
            "mod inner;\n\npub fn text() -> u32 {\n    1\n}\n",
        ),
        ("src/util/inner.rs", "pub fn text() -> u32 {\n    2\n}\n"),
    ]);

    assert_eq!(
        labels(
            &repo,
            "text",
            &["src/util/mod.rs", "src/util/inner.rs"],
            "src/lib.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Excluded]
    );
}

#[test]
fn a_library_crate_with_the_name_of_a_distant_module_is_not_proof() {
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod regex;\nmod deep;\n"),
        ("src/regex/mod.rs", "pub fn escape() -> u32 {\n    1\n}\n"),
        ("src/deep/mod.rs", "mod walk;\n"),
        (
            "src/deep/walk.rs",
            "pub fn a() -> u32 {\n    regex::escape()\n}\n",
        ),
    ]);

    assert_ne!(
        site(
            &report(&repo, "escape", "src/regex/mod.rs"),
            "src/deep/walk.rs"
        )
        .label,
        SiteLabel::Proven
    );
}

#[test]
fn a_path_through_a_crate_name_reaches_that_crate() {
    let text = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        (
            "crates/one/Cargo.toml",
            "[package]\nname = \"first-lib\"\nversion = \"0.1.0\"\n",
        ),
        ("crates/one/src/lib.rs", "pub mod helpers;\n"),
        ("crates/one/src/helpers.rs", text),
        (
            "crates/two/Cargo.toml",
            "[package]\nname = \"two\"\nversion = \"0.1.0\"\n",
        ),
        (
            "crates/two/src/lib.rs",
            "mod helpers;\n\npub fn a() -> u32 {\n    first_lib::helpers::text()\n}\n",
        ),
        ("crates/two/src/helpers.rs", text),
        (
            "crates/two/tests/uses.rs",
            "use first_lib::helpers;\n\n#[test]\nfn b() {\n    helpers::text();\n}\n",
        ),
    ]);
    let targets = ["crates/one/src/helpers.rs", "crates/two/src/helpers.rs"];

    for caller in ["crates/two/src/lib.rs", "crates/two/tests/uses.rs"] {
        assert_eq!(
            labels(&repo, "text", &targets, caller),
            [SiteLabel::Proven, SiteLabel::Excluded],
            "{caller}"
        );
    }
}

#[test]
fn a_platform_reexport_never_excludes_the_function_of_either_platform() {
    let repo = scanned_repo(&[
        CARGO,
        (
            "src/lib.rs",
            "mod imp;\n\npub fn a() -> u32 {\n    imp::text()\n}\n",
        ),
        (
            "src/imp/mod.rs",
            "#[cfg(unix)]\nmod unix;\n#[cfg(windows)]\nmod windows;\n#[cfg(unix)]\npub use unix::text;\n#[cfg(windows)]\npub use windows::text;\n",
        ),
        ("src/imp/unix.rs", "pub fn text() -> u32 {\n    1\n}\n"),
        ("src/imp/windows.rs", "pub fn text() -> u32 {\n    2\n}\n"),
    ]);

    assert_eq!(
        labels(
            &repo,
            "text",
            &["src/imp/unix.rs", "src/imp/windows.rs"],
            "src/lib.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Proven]
    );
}

#[test]
fn a_use_inside_a_test_module_does_not_rename_the_child_of_the_file() {
    let text = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod c;\nmod helpers;\n"),
        ("src/helpers.rs", text),
        (
            "src/c/mod.rs",
            "mod helpers;\n\npub fn a() -> u32 {\n    helpers::text()\n}\n\n#[cfg(test)]\nmod tests {\n    use crate::helpers;\n}\n",
        ),
        ("src/c/helpers.rs", text),
    ]);

    assert_eq!(
        labels(
            &repo,
            "text",
            &["src/helpers.rs", "src/c/helpers.rs"],
            "src/c/mod.rs"
        ),
        [SiteLabel::Excluded, SiteLabel::Proven]
    );
}

fn proven_paths_after(repo: &Repo, path: &str, content: &str) -> Vec<String> {
    fs::write(repo.root.join(path), content).unwrap();
    let conn = open_read_only(&repo.db).unwrap();
    let check = edit_check_op(&Workspace::new(repo.root.clone()), &repo.db, &conn, None).unwrap();
    check
        .changes
        .iter()
        .flat_map(|change| &change.proven)
        .map(|site| site.path.clone())
        .collect()
}

#[test]
fn check_edit_blames_only_the_caller_of_the_changed_or_removed_function() {
    for (path, content) in [
        (
            "src/css/relationships.rs",
            "pub fn extract(x: u32, y: u32) -> u32 {\n    x + y\n}\n",
        ),
        ("src/css/relationships.rs", "pub fn other() {}\n"),
    ] {
        let repo = sibling_modules();
        git(&repo.root, &["init", "-q", "-b", "main"]);
        git(&repo.root, &["add", "."]);
        git(&repo.root, &["commit", "-q", "-m", "base"]);

        assert_eq!(
            proven_paths_after(&repo, path, content),
            ["src/css/mod.rs"],
            "{content}"
        );
    }
}

#[test]
fn a_tests_folder_inside_src_belongs_to_the_library_crate() {
    let text = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod c;\nmod helpers;\nmod tests;\n"),
        ("src/helpers.rs", text),
        ("src/c/mod.rs", "mod helpers;\n"),
        ("src/c/helpers.rs", text),
        ("src/tests/mod.rs", "mod deep;\n"),
        ("src/tests/deep/mod.rs", "mod walk;\n"),
        (
            "src/tests/deep/walk.rs",
            "#[test]\nfn a() {\n    crate::helpers::text();\n}\n",
        ),
    ]);

    assert_eq!(
        labels(
            &repo,
            "text",
            &["src/helpers.rs", "src/c/helpers.rs"],
            "src/tests/deep/walk.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Excluded]
    );
}

#[test]
fn a_file_mounted_by_a_path_attribute_reads_super_from_the_file_that_mounts_it() {
    let text = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod a;\nmod helpers;\n"),
        ("src/helpers.rs", text),
        ("src/a/mod.rs", "mod foo;\nmod helpers;\n"),
        ("src/a/helpers.rs", text),
        (
            "src/a/foo.rs",
            "pub fn text() -> u32 {\n    3\n}\n\n#[cfg(test)]\n#[path = \"foo_tests.rs\"]\nmod tests;\n",
        ),
        (
            "src/a/foo_tests.rs",
            "#[test]\nfn by_super() {\n    super::text();\n}\n",
        ),
        ("src/a/other.rs", text),
    ]);

    assert_eq!(
        labels(
            &repo,
            "text",
            &["src/a/foo.rs", "src/a/helpers.rs", "src/helpers.rs"],
            "src/a/foo_tests.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Excluded, SiteLabel::Excluded]
    );
}

#[test]
fn a_module_named_by_a_path_attribute_is_the_file_that_the_attribute_names() {
    let text = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        (
            "src/lib.rs",
            "#[path = \"platform/unix.rs\"]\nmod imp;\nmod other;\n\npub fn a() -> u32 {\n    imp::text()\n}\n",
        ),
        (
            "src/platform/unix.rs",
            "mod imp;\n\npub fn text() -> u32 {\n    crate::other::text()\n}\n",
        ),
        ("src/platform/imp.rs", text),
        ("src/other.rs", text),
    ]);
    let targets = [
        "src/platform/unix.rs",
        "src/platform/imp.rs",
        "src/other.rs",
    ];
    let (proven, excluded) = (SiteLabel::Proven, SiteLabel::Excluded);

    assert_eq!(
        labels(&repo, "text", &targets, "src/lib.rs"),
        [proven, excluded, excluded]
    );
    assert_eq!(
        labels(&repo, "text", &targets, "src/platform/unix.rs"),
        [excluded, excluded, proven]
    );
}

#[test]
fn a_file_that_two_modules_mount_proves_and_excludes_nothing_through_super() {
    let text = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod a;\nmod b;\n"),
        (
            "src/a.rs",
            "#[path = \"shared.rs\"]\nmod shared;\n\npub fn text() -> u32 {\n    1\n}\n",
        ),
        (
            "src/b.rs",
            "#[path = \"shared.rs\"]\nmod shared;\n\npub fn text() -> u32 {\n    2\n}\n",
        ),
        ("src/c.rs", text),
        (
            "src/shared.rs",
            "pub fn go() -> u32 {\n    super::text()\n}\n",
        ),
    ]);

    for label in labels(&repo, "text", &["src/a.rs", "src/b.rs"], "src/shared.rs") {
        assert_eq!(label, SiteLabel::Unresolved);
    }
}

const HIDDEN_REEXPORTS: &[(&str, &str)] = &[
    CARGO,
    (
        "src/lib.rs",
        "pub mod task;\npub mod time;\nmod other;\n\npub fn a() -> u32 {\n    task::pause()\n}\n\npub fn b() -> u32 {\n    time::text()\n}\n",
    ),
    (
        "src/task/mod.rs",
        "cfg_rt! {\n    mod pause;\n    pub use pause::pause;\n}\n",
    ),
    ("src/task/pause.rs", "pub fn pause() -> u32 {\n    1\n}\n"),
    (
        "src/time/mod.rs",
        "cfg_rt! {\n    mod one;\n    mod two;\n    pub use two::text;\n}\n",
    ),
    ("src/time/one.rs", "pub fn text() -> u32 {\n    1\n}\n"),
    ("src/time/two.rs", "pub fn text() -> u32 {\n    2\n}\n"),
    (
        "src/other.rs",
        "pub fn pause() -> u32 {\n    3\n}\n\npub fn text() -> u32 {\n    3\n}\n",
    ),
];

#[test]
fn a_reexport_hidden_in_a_macro_reaches_the_only_definition_below_the_module() {
    let repo = scanned_repo(HIDDEN_REEXPORTS);

    assert_eq!(
        labels(
            &repo,
            "pause",
            &["src/task/pause.rs", "src/other.rs"],
            "src/lib.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Unresolved]
    );
}

#[test]
fn a_hidden_reexport_from_another_module_is_never_ruled_out_by_a_method_below_the_module() {
    let repo = scanned_repo(&[
        CARGO,
        (
            "src/lib.rs",
            "pub mod task;\nmod runtime;\n\npub fn a() -> u32 {\n    task::id()\n}\n",
        ),
        (
            "src/task/mod.rs",
            "mod local;\ncfg_rt! {\n    pub use crate::runtime::id;\n}\n",
        ),
        (
            "src/task/local.rs",
            "impl outside::Set {\n    pub fn id(&self) -> u32 {\n        1\n    }\n}\n",
        ),
        ("src/runtime.rs", "pub fn id() -> u32 {\n    2\n}\n"),
    ]);

    let labels = labels(&repo, "id", &["src/runtime.rs"], "src/lib.rs");

    assert_ne!(labels, [SiteLabel::Excluded]);
}

#[test]
fn a_hidden_reexport_with_two_definitions_below_the_module_decides_nothing() {
    let repo = scanned_repo(HIDDEN_REEXPORTS);

    for label in labels(
        &repo,
        "text",
        &["src/time/one.rs", "src/time/two.rs"],
        "src/lib.rs",
    ) {
        assert_eq!(label, SiteLabel::Unresolved);
    }
}

#[test]
fn a_name_reexported_from_a_dependency_is_never_a_project_function_below_the_module() {
    let repo = scanned_repo(&[
        CARGO,
        (
            "src/lib.rs",
            "mod util;\n\npub fn a() -> u32 {\n    util::text()\n}\n\npub fn b() -> u32 {\n    util::dep::word()\n}\n",
        ),
        (
            "src/util/mod.rs",
            "mod inner;\npub use outside::text;\npub use outside::dep;\n",
        ),
        (
            "src/util/inner.rs",
            "pub fn text() -> u32 {\n    1\n}\n\npub mod dep {}\n",
        ),
        (
            "src/util/inner/dep.rs",
            "pub fn word() -> u32 {\n    1\n}\n",
        ),
    ]);

    for (name, target) in [
        ("text", "src/util/inner.rs"),
        ("word", "src/util/inner/dep.rs"),
    ] {
        assert_ne!(
            site(&report(&repo, name, target), "src/lib.rs").label,
            SiteLabel::Proven,
            "{name}"
        );
    }
}

#[test]
fn a_function_reexported_from_a_module_of_its_own_name_is_found_in_that_module() {
    let text = "pub fn sleep() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        (
            "src/lib.rs",
            "mod time;\nmod other;\n\npub fn a() -> u32 {\n    time::sleep()\n}\n",
        ),
        (
            "src/time/mod.rs",
            "mod alt;\nmod sleep;\npub use sleep::sleep;\n",
        ),
        ("src/time/sleep.rs", text),
        ("src/time/alt.rs", text),
        ("src/other.rs", text),
    ]);

    assert_eq!(
        labels(
            &repo,
            "sleep",
            &["src/time/sleep.rs", "src/time/alt.rs", "src/other.rs"],
            "src/lib.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Excluded, SiteLabel::Excluded]
    );
}

#[test]
fn a_file_module_declared_in_an_inline_module_sits_in_the_folder_of_that_module() {
    let text = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "pub mod mpsc;\n"),
        ("src/mpsc.rs", text),
        (
            "tests/chain.rs",
            "mod support {\n    pub(crate) mod mpsc;\n}\nuse support::mpsc;\n\n#[test]\nfn a() {\n    mpsc::text();\n}\n",
        ),
        ("tests/support/mpsc.rs", text),
    ]);

    assert_eq!(
        labels(
            &repo,
            "text",
            &["tests/support/mpsc.rs", "src/mpsc.rs"],
            "tests/chain.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Excluded]
    );
}

#[test]
fn a_path_that_ends_in_a_type_never_reaches_a_free_function() {
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod html;\nmod erlang;\n"),
        (
            "src/html/mod.rs",
            "mod types;\n\npub fn infer_all() -> u32 {\n    types::HtmlTypes::infer()\n}\n",
        ),
        (
            "src/html/types.rs",
            "pub struct HtmlTypes;\n\nimpl HtmlTypes {\n    pub fn infer() -> u32 {\n        1\n    }\n}\n",
        ),
        (
            "src/erlang/mod.rs",
            "mod types;\n\npub fn all() -> u32 {\n    types::infer()\n}\n",
        ),
        ("src/erlang/types.rs", "pub fn infer() -> u32 {\n    2\n}\n"),
    ]);

    assert_eq!(
        labels(
            &repo,
            "infer",
            &["src/html/types.rs", "src/erlang/types.rs"],
            "src/html/mod.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Excluded]
    );
}

const ALIASED_IN_TWO_SCOPES: &[(&str, &str)] = &[
    CARGO,
    ("src/lib.rs", "mod walk;\nmod slow;\nmod fast;\n"),
    ("src/slow.rs", "pub fn text() -> u32 {\n    1\n}\n"),
    ("src/fast.rs", "pub fn text() -> u32 {\n    2\n}\n"),
    (
        "src/walk.rs",
        "use crate::slow as pace;\n\nmod group {\n    use super::*;\n\n    pub fn by_file() -> u32 {\n        pace::text()\n    }\n\n    pub fn by_function() -> u32 {\n        use crate::fast as pace;\n        pace::text()\n    }\n}\n",
    ),
];

fn labels_by_caller(repo: &Repo, name: &str, target: &str) -> Vec<(String, SiteLabel)> {
    let mut labels: Vec<_> = report(repo, name, target)
        .sites
        .iter()
        .map(|site| (site.site.from_symbol_name.clone(), site.label))
        .collect();
    labels.sort_by(|left, right| left.0.cmp(&right.0));
    labels
}

#[test]
fn a_use_inside_a_function_binds_only_in_that_function() {
    let repo = scanned_repo(ALIASED_IN_TWO_SCOPES);
    let (proven, excluded) = (SiteLabel::Proven, SiteLabel::Excluded);

    for (target, by_file, by_function) in [
        ("src/slow.rs", proven, excluded),
        ("src/fast.rs", excluded, proven),
    ] {
        assert_eq!(
            labels_by_caller(&repo, "text", target),
            [
                ("by_file".to_string(), by_file),
                ("by_function".to_string(), by_function)
            ],
            "{target}"
        );
    }
}

#[test]
fn blast_radius_reads_a_use_inside_a_function_only_in_that_function() {
    let repo = scanned_repo(ALIASED_IN_TWO_SCOPES);
    let conn = open_read_only(&repo.db).unwrap();

    for (target, caller) in [("src/slow.rs", "by_file"), ("src/fast.rs", "by_function")] {
        let result = blast_radius_op(
            &Workspace::new(repo.root.clone()),
            &conn,
            Some("text"),
            Some(target),
            1,
            20,
        )
        .unwrap();
        let names: Vec<_> = result
            .impacted_symbols
            .iter()
            .map(|symbol| symbol.name.as_str())
            .collect();

        assert_eq!(names, [caller], "{target}");
    }
}

#[test]
fn a_use_inside_a_function_is_no_reexport_of_the_module() {
    let text = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        (
            "src/lib.rs",
            "mod api;\nmod inner;\n\npub fn a() -> u32 {\n    api::text()\n}\n",
        ),
        ("src/inner.rs", text),
        (
            "src/api.rs",
            "pub fn b() -> u32 {\n    use crate::inner::text;\n    text()\n}\n\ncfg_rt! {\n    pub use outside::text;\n}\n",
        ),
    ]);

    assert_ne!(
        site(&report(&repo, "text", "src/inner.rs"), "src/lib.rs").label,
        SiteLabel::Proven
    );
}

#[test]
fn a_test_file_named_like_an_imported_module_is_not_that_module() {
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "pub mod fs;\n"),
        (
            "src/fs/mod.rs",
            "mod create_dir;\npub use self::create_dir::create_dir;\n",
        ),
        (
            "src/fs/create_dir.rs",
            "pub fn create_dir() -> u32 {\n    1\n}\n",
        ),
        (
            "tests/fs.rs",
            "pub fn create_dir() -> u32 {\n    2\n}\n\n#[test]\nfn b() {\n    create_dir();\n}\n",
        ),
        (
            "tests/fs_dir.rs",
            "use app::fs;\n\n#[test]\nfn a() {\n    fs::create_dir();\n}\n",
        ),
    ]);

    assert_eq!(
        labels(
            &repo,
            "create_dir",
            &["src/fs/create_dir.rs", "tests/fs.rs"],
            "tests/fs_dir.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Excluded]
    );
}

#[test]
fn an_imported_module_wins_over_an_undeclared_file_of_that_name() {
    let text = "pub fn text() -> u32 {\n    1\n}\n";
    let repo = scanned_repo(&[
        CARGO,
        ("src/lib.rs", "mod c;\nmod helpers;\n"),
        ("src/helpers.rs", text),
        (
            "src/c/mod.rs",
            "use crate::helpers;\n\npub fn a() -> u32 {\n    helpers::text()\n}\n",
        ),
        ("src/c/helpers.rs", text),
    ]);

    assert_eq!(
        labels(
            &repo,
            "text",
            &["src/helpers.rs", "src/c/helpers.rs"],
            "src/c/mod.rs"
        ),
        [SiteLabel::Proven, SiteLabel::Excluded]
    );
}
