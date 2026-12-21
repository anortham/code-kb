use code_kb_core::{Workspace, open_read_only, safe_tempdir, scan_workspace, verify_edit_op};
use std::{fs, path::Path, process::Command};

pub struct Repo(tempfile::TempDir);

impl Repo {
    pub fn new(files: &[(&str, &str)]) -> Self {
        let repo = Self(safe_tempdir());
        repo.git(&["init", "-q", "-b", "main"]);
        for (path, content) in files {
            repo.write(path, content);
        }
        if !files.is_empty() {
            repo.git(&["add", "."]);
            repo.git(&["commit", "-q", "-m", "base"]);
        }
        scan_workspace(
            &Workspace::new(repo.root().to_owned()),
            &repo.root().join(".code-kb/artifact.db"),
            true,
        )
        .unwrap();
        repo
    }

    pub fn root(&self) -> &Path {
        self.0.path()
    }

    pub fn git(&self, args: &[&str]) {
        let result = Command::new("git")
            .args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"])
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .current_dir(self.root())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }

    pub fn write(&self, path: &str, content: &str) {
        let dest = self.root().join(path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, content).unwrap();
    }

    pub fn report(&self) -> code_kb_core::VerificationReport {
        let workspace = Workspace::new(self.root().to_owned());
        let db = self.root().join(".code-kb/artifact.db");
        let conn = open_read_only(&db).unwrap();
        verify_edit_op(&workspace, &db, &conn, None).unwrap()
    }
}
