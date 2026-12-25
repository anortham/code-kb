//! The git subprocess calls of the edit check. Every call names the repository with `-C`, takes no
//! user git configuration that changes the output format, and never writes to the repository.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use super::{Base, BaseSource, EditCheckError, short};

/// New-side line ranges of each changed file, as inclusive `(first, last)` pairs.
pub(super) type Hunks = HashMap<String, Vec<(usize, usize)>>;

const MAX_DIFF_BYTES: usize = 16 * 1024 * 1024;
const MAX_SELECTION_HUNKS: usize = 200;

/// A file the diff touches. `base_path` is where the file lived at the base revision, `None` for
/// a file the base does not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ChangedFile {
    pub path: String,
    pub base_path: Option<String>,
    pub untracked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DeletionHunk {
    pub path: String,
    pub head_line: usize,
    pub removed_lines: usize,
    pub before: usize,
}

#[derive(Default)]
pub(super) struct SelectionHunks {
    pub touched: Hunks,
    pub added: Hunks,
    pub old: Hunks,
    pub deletions: Vec<DeletionHunk>,
    pub paths_with_hunks: HashSet<String>,
    pub incomplete: bool,
}

pub(super) struct Git {
    root: PathBuf,
}

pub(super) struct SelectionInputs {
    pub git: Git,
    pub base: String,
    pub files: Vec<ChangedFile>,
    pub spans: Option<SelectionHunks>,
}

pub(super) struct CheckInputs {
    pub git: Git,
    pub base: Base,
    pub files: Vec<ChangedFile>,
    pub hunks: Option<Hunks>,
}

impl CheckInputs {
    /// The changed files and hunks of `patch`, the answer of [`Git::selection_patch`]. A patch
    /// that git cut or refused gives the files from a separate call and no hunks.
    fn read(
        git: Git,
        base: Base,
        patch: Result<(Vec<u8>, bool), EditCheckError>,
        untracked: &[u8],
    ) -> Result<Self, EditCheckError> {
        let (mut files, hunks) = match &patch {
            Ok((bytes, false)) if bytes.is_empty() => (Vec::new(), Some(Hunks::new())),
            Ok((bytes, false))
                if let Some((raw, patch)) = String::from_utf8_lossy(bytes).split_once("\0\0") =>
            {
                (parse_name_status(raw), Some(parse_hunks(patch, new_range)))
            }
            _ => (git.tracked(&base.diff_base)?, None),
        };
        merge_untracked(&mut files, untracked);
        Ok(Self {
            git,
            base,
            files,
            hunks,
        })
    }
}

// A loose ref is only a hint. Git must confirm the exact revision before we use its patch.
pub(super) fn loose_head_hint(root: &Path) -> Option<String> {
    fn read_ref(path: &Path) -> Option<String> {
        if !fs::symlink_metadata(path).ok()?.is_file() {
            return None;
        }
        let mut text = String::new();
        fs::File::open(path)
            .ok()?
            .take(1025)
            .read_to_string(&mut text)
            .ok()?;
        (text.len() <= 1024).then(|| text.trim_end_matches(['\r', '\n']).to_owned())
    }

    let mut path = root.join(".git");
    if !fs::symlink_metadata(&path).ok()?.is_dir() {
        return None;
    }
    let head = read_ref(&path.join("HEAD"))?;
    let oid = if let Some(reference) = head.strip_prefix("ref: ") {
        let branch = reference.strip_prefix("refs/heads/")?;
        for part in ["refs", "heads"].into_iter().chain(branch.split('/')) {
            if part.is_empty()
                || part.starts_with('.')
                || part.ends_with('.')
                || !part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
            {
                return None;
            }
            path.push(part);
            if fs::symlink_metadata(&path).ok()?.is_symlink() {
                return None;
            }
        }
        read_ref(&path)?
    } else {
        head
    };
    (matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b.is_ascii_hexdigit())).then_some(oid)
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows_git {
    use super::*;
    use std::env;
    use std::ffi::OsStr;
    use std::os::windows::fs::MetadataExt;

    const INSTALL: &str = r"C:\Program Files\Git";

    fn plain(path: &Path) -> bool {
        // Junctions also have FILE_ATTRIBUTE_REPARSE_POINT.
        fs::symlink_metadata(path).is_ok_and(|m| m.file_attributes() & 0x400 == 0)
    }

    fn standard_launcher(path: &OsStr) -> Option<()> {
        let install = Path::new(INSTALL);
        if PathBuf::from(env::var_os("ProgramFiles")?).join("Git") != install {
            return None;
        }
        let windows = PathBuf::from(env::var_os("SystemRoot")?);
        let executable = env::current_exe().ok()?;
        let first = [
            executable.parent()?.to_owned(),
            windows.join("System32"),
            windows,
        ];
        for dir in first.into_iter().chain(env::split_paths(path)) {
            if !dir.is_absolute() {
                return None;
            }
            let git = dir.join("git.exe");
            if git.try_exists().ok()? {
                return (dir == install.join("cmd") && plain(&dir) && plain(&git)).then_some(());
            }
        }
        None
    }

    // The Git for Windows cmd launcher adds its tools and HOME/bin for filters and hooks.
    // Leave nonstandard layouts and environment setup to the launcher.
    pub(super) fn command() -> Option<Command> {
        let path = env::var_os("PATH")?;
        standard_launcher(&path)?;
        let install = Path::new(INSTALL);
        let bin = install.join(r"mingw64\bin");
        let git = bin.join("git.exe");
        let usr = install.join(r"usr\bin");
        if !git.ancestors().take(5).all(plain)
            || !usr.ancestors().take(2).all(plain)
            || install.join(r"etc\git-bash.config").try_exists().ok()?
        {
            return None;
        }
        let home = match env::var_os("HOME") {
            Some(home) => home,
            None => {
                let mut home = env::var_os("HOMEDRIVE")?;
                home.push(env::var_os("HOMEPATH")?);
                if home != env::var_os("USERPROFILE")? || !Path::new(&home).is_dir() {
                    return None;
                }
                home
            }
        };
        let home = Path::new(&home);
        if !home.is_absolute()
            || home.to_str()?.contains(';')
            || home.to_str()?.encode_utf16().count() >= 253
        {
            return None;
        }
        let mut search = env::join_paths([bin, usr, home.join("bin")]).ok()?;
        search.push(";");
        search.push(path);
        let mut command = Command::new(git);
        command
            .env("PATH", search)
            .env("MSYSTEM", "MINGW64")
            .env("HOME", home);
        if env::var_os("PLINK_PROTOCOL").is_none_or(|v| v.is_empty()) {
            command.env("PLINK_PROTOCOL", "ssh");
        }
        Some(command)
    }

    #[test]
    fn leave_shadowed_git_and_relative_paths_to_normal_resolution() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("git.exe"), b"").unwrap();
        for dir in [temp.path(), Path::new("custom")] {
            let path = env::join_paths([dir, &Path::new(INSTALL).join("cmd")]).unwrap();
            assert!(standard_launcher(&path).is_none());
        }
    }

    #[test]
    fn direct_git_preserves_config_and_helper_search_paths() {
        if command().is_none() {
            return;
        }
        for args in [
            &["config", "--show-origin", "--list", "-z"][..],
            &[
                "-c",
                r#"alias.kb-env=!printf '%s\n' "$HOME" "$PATH" "$MSYSTEM" "$PLINK_PROTOCOL" "$GIT_EXEC_PATH""#,
                "kb-env",
            ][..],
        ] {
            let run = |mut cmd: Command| {
                let out = cmd.args(args).output().unwrap();
                assert!(out.status.success());
                out.stdout
            };
            let wrapper = run(Command::new("git"));
            let actual = run(command().unwrap());
            assert!(wrapper == actual);
        }
    }
}

/// The blobs in the answers of `git cat-file --batch` for `paths`, in request order.
fn read_batch(
    mut answers: impl BufRead,
    paths: &[&str],
) -> std::io::Result<HashMap<String, Vec<u8>>> {
    let mut blobs = HashMap::with_capacity(paths.len());
    let mut header = String::new();
    for path in paths {
        header.clear();
        answers.read_line(&mut header)?;
        let line = header.trim_end_matches(['\r', '\n']);
        if line.ends_with(" missing") {
            continue;
        }
        let mut parts = line.split_ascii_whitespace().skip(1);
        let (kind, size) = (parts.next(), parts.next());
        let size: usize = size
            .and_then(|size| size.parse().ok())
            .ok_or_else(|| std::io::Error::other("unexpected git cat-file answer"))?;
        let mut content = vec![0; size + 1];
        answers.read_exact(&mut content)?;
        content.truncate(size);
        if kind == Some("blob") {
            blobs.insert((*path).to_string(), content);
        }
    }
    Ok(blobs)
}

impl Git {
    fn selection_patch(&self, base: &str) -> Result<(Vec<u8>, bool), EditCheckError> {
        self.stdout_capped(
            &[
                "diff",
                "--raw",
                "-p",
                "-z",
                "-U0",
                "-M",
                "--relative",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                base,
                "--",
            ],
            MAX_DIFF_BYTES,
        )
    }

    pub(super) fn selection_inputs(root: &Path) -> Result<SelectionInputs, EditCheckError> {
        Self::selection_inputs_with_hint(root, loose_head_hint(root))
    }

    pub(super) fn selection_inputs_with_hint(
        root: &Path,
        hint: Option<String>,
    ) -> Result<SelectionInputs, EditCheckError> {
        std::thread::scope(|scope| {
            let others = scope.spawn(|| Self { root: root.into() }.untracked());
            let revision = scope.spawn(|| Self::selection_base(root));
            let early = hint
                .as_deref()
                .map(|sha| Self { root: root.into() }.selection_patch(sha));
            let (git, base) = revision
                .join()
                .map_err(|_| EditCheckError::Git("could not resolve HEAD".into()))??;
            let combined = early
                .filter(|_| hint.as_ref() == Some(&base))
                .unwrap_or_else(|| git.selection_patch(&base));
            let untracked = others
                .join()
                .map_err(|_| EditCheckError::Git("could not list untracked files".into()))??;
            // Git separates the NUL-delimited raw records from the patch with an extra NUL.
            // A cut record must never hide a file. Fall back to the path-limited diff.
            let (mut files, spans) = match &combined {
                Ok((bytes, false)) if bytes.is_empty() => {
                    (Vec::new(), Some(SelectionHunks::default()))
                }
                Ok((bytes, false))
                    if let Some((raw, patch)) =
                        String::from_utf8_lossy(bytes).split_once("\0\0") =>
                {
                    (parse_name_status(raw), Some(parse_selection_hunks(patch)))
                }
                _ => (git.tracked(&base)?, None),
            };
            merge_untracked(&mut files, &untracked);
            Ok(SelectionInputs {
                git,
                base,
                files,
                spans,
            })
        })
    }

    pub(super) fn check_inputs_for_head(root: &Path) -> Result<CheckInputs, EditCheckError> {
        let hint = loose_head_hint(root);
        std::thread::scope(|scope| {
            let others = scope.spawn(|| Self { root: root.into() }.untracked());
            let revision = scope.spawn(|| -> Result<(Self, Base), EditCheckError> {
                let git = Self { root: root.into() };
                let out = git.output(&[
                    "rev-parse",
                    "--is-inside-work-tree",
                    "--verify",
                    "--quiet",
                    "--end-of-options",
                    "HEAD^{commit}",
                ])?;
                let answer = String::from_utf8_lossy(&out.stdout);
                let mut lines = answer.lines();
                if lines.next() != Some("true") {
                    return Err(EditCheckError::NotARepository(root.display().to_string()));
                }
                let base = match lines.next() {
                    Some(sha) if out.status.success() && !sha.is_empty() => Base {
                        rev: short(sha),
                        diff_base: sha.to_owned(),
                        commit: Some(sha.to_owned()),
                        source: BaseSource::Head,
                    },
                    _ => Base {
                        diff_base: git.empty_tree()?,
                        commit: None,
                        rev: "no commits".to_string(),
                        source: BaseSource::Head,
                    },
                };
                Ok((git, base))
            });
            let early = hint
                .as_deref()
                .map(|sha| Self { root: root.into() }.selection_patch(sha));
            let (git, base) = revision
                .join()
                .map_err(|_| EditCheckError::Git("could not resolve HEAD".into()))??;
            let combined = early
                .filter(|_| hint.as_deref().is_some() && hint.as_deref() == base.commit.as_deref())
                .unwrap_or_else(|| git.selection_patch(&base.diff_base));
            let untracked = others
                .join()
                .map_err(|_| EditCheckError::Git("could not list untracked files".into()))??;
            CheckInputs::read(git, base, combined, &untracked)
        })
    }

    pub(super) fn check_inputs_for_rev(
        root: &Path,
        rev: &str,
        source: BaseSource,
        shown: String,
    ) -> Result<CheckInputs, EditCheckError> {
        if rev.is_empty() || rev.starts_with('-') {
            let _git = Self::open(root)?;
            return Err(EditCheckError::UnknownRevision(rev.to_string()));
        }
        std::thread::scope(|scope| {
            let others = scope.spawn(|| Self { root: root.into() }.untracked());
            let git = Self { root: root.into() };
            let spec = format!("{rev}^{{commit}}");
            let out = git.output(&[
                "rev-parse",
                "--is-inside-work-tree",
                "--verify",
                "--quiet",
                "--end-of-options",
                &spec,
            ])?;
            let answer = String::from_utf8_lossy(&out.stdout);
            let mut lines = answer.lines();
            if lines.next() != Some("true") {
                return Err(EditCheckError::NotARepository(root.display().to_string()));
            }
            let sha = lines
                .next()
                .filter(|s| out.status.success() && !s.is_empty())
                .ok_or_else(|| EditCheckError::UnknownRevision(rev.to_string()))?
                .to_owned();
            let base = Base {
                diff_base: sha.clone(),
                commit: Some(sha),
                rev: shown,
                source,
            };
            let combined = git.selection_patch(&base.diff_base);
            let untracked = others
                .join()
                .map_err(|_| EditCheckError::Git("could not list untracked files".into()))??;
            CheckInputs::read(git, base, combined, &untracked)
        })
    }

    pub(super) fn fill_untracked_hunks(&self, files: &[ChangedFile], hunks: &mut Hunks) {
        for file in files.iter().filter(|file| file.untracked) {
            if let Ok(text) = std::fs::read(self.root.join(&file.path)) {
                let lines = text.iter().filter(|&&byte| byte == b'\n').count()
                    + usize::from(text.last().is_some_and(|&byte| byte != b'\n'));
                hunks.insert(file.path.clone(), vec![(1, lines.max(1))]);
            }
        }
    }

    fn untracked(&self) -> Result<Vec<u8>, EditCheckError> {
        self.stdout(&["ls-files", "--others", "--exclude-standard", "-z"])
    }

    pub(super) fn selection_base(root: &Path) -> Result<(Self, String), EditCheckError> {
        let git = Self { root: root.into() };
        let out = git.output(&[
            "rev-parse",
            "--is-inside-work-tree",
            "--verify",
            "--quiet",
            "--end-of-options",
            "HEAD^{commit}",
        ])?;
        let answer = String::from_utf8_lossy(&out.stdout);
        let mut lines = answer.lines();
        if lines.next() != Some("true") {
            return Err(EditCheckError::NotARepository(root.display().to_string()));
        }
        let base = match lines.next() {
            Some(sha) if out.status.success() => sha.to_owned(),
            _ => git.empty_tree()?,
        };
        Ok((git, base))
    }

    pub(super) fn open(root: &Path) -> Result<Self, EditCheckError> {
        let git = Git {
            root: root.to_path_buf(),
        };
        let inside = git
            .output(&["rev-parse", "--is-inside-work-tree"])
            .ok()
            .filter(|out| out.status.success())
            .is_some_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "true");
        if inside {
            Ok(git)
        } else {
            Err(EditCheckError::NotARepository(root.display().to_string()))
        }
    }

    fn command(&self) -> Command {
        #[cfg(all(windows, target_arch = "x86_64"))]
        let mut command = windows_git::command().unwrap_or_else(|| Command::new("git"));
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        let mut command = Command::new("git");
        command
            .args(["--literal-pathspecs", "-c", "core.quotepath=false", "-C"])
            .arg(&self.root)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_PREFIX")
            .stdin(Stdio::null());
        command
    }

    fn output(&self, args: &[&str]) -> Result<Output, EditCheckError> {
        self.command()
            .args(args)
            .output()
            .map_err(|error| EditCheckError::Git(format!("could not run git: {error}")))
    }

    fn stdout(&self, args: &[&str]) -> Result<Vec<u8>, EditCheckError> {
        let out = self.output(args)?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(EditCheckError::Git(format!(
                "git {} failed: {}",
                args.first().copied().unwrap_or_default(),
                String::from_utf8_lossy(&out.stderr).trim()
            )))
        }
    }

    fn stdout_capped(
        &self,
        args: &[&str],
        max_bytes: usize,
    ) -> Result<(Vec<u8>, bool), EditCheckError> {
        let mut child = self
            .command()
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| EditCheckError::Git(format!("could not run git: {error}")))?;
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(EditCheckError::Git(
                "git diff had no output stream".to_string(),
            ));
        };
        let mut bytes = Vec::with_capacity(max_bytes.min(64 * 1024));
        if let Err(error) = stdout.take(max_bytes as u64 + 1).read_to_end(&mut bytes) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(EditCheckError::Git(format!(
                "could not read git diff output: {error}"
            )));
        }
        if bytes.len() > max_bytes {
            let _ = child.kill();
            let _ = child.wait();
            bytes.truncate(max_bytes);
            return Ok((bytes, true));
        }
        let status = child.wait()?;
        if status.success() {
            Ok((bytes, false))
        } else {
            Err(EditCheckError::Git(format!(
                "git {} failed with status {status}",
                args.first().copied().unwrap_or_default()
            )))
        }
    }

    /// The commit `rev` names, `None` when the repository has no such commit.
    pub(super) fn resolve(&self, rev: &str) -> Result<Option<String>, EditCheckError> {
        let spec = format!("{rev}^{{commit}}");
        let out = self.output(&[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &spec,
        ])?;
        Ok(out
            .status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
            .filter(|sha| !sha.is_empty()))
    }

    pub(super) fn empty_tree(&self) -> Result<String, EditCheckError> {
        let out = self.stdout(&["hash-object", "-t", "tree", "--stdin"])?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }

    /// The tracked files that differ from `base` in the working tree, with renames paired, then
    /// the untracked files that git does not ignore. Paths are relative to the root.
    pub(super) fn changed_files(&self, base: &str) -> Result<Vec<ChangedFile>, EditCheckError> {
        let mut files = self.tracked(base)?;
        merge_untracked(&mut files, &self.untracked()?);
        Ok(files)
    }

    fn tracked(&self, base: &str) -> Result<Vec<ChangedFile>, EditCheckError> {
        let status = self.stdout(&[
            "diff",
            "--name-status",
            "-z",
            "-M",
            "--relative",
            "--no-ext-diff",
            "--no-textconv",
            base,
            "--",
        ])?;
        Ok(parse_name_status(&String::from_utf8_lossy(&status)))
    }

    /// The new-side line ranges of `files`: from `git diff -U0` for a tracked file, the whole file
    /// for an untracked one.
    pub(super) fn new_side_hunks(
        &self,
        base: &str,
        files: &[ChangedFile],
    ) -> Result<Hunks, EditCheckError> {
        self.hunks(base, files, new_range)
    }

    /// [`Git::new_side_hunks`], where a hunk that only removes lines touches the line before them.
    pub(super) fn touched_lines(
        &self,
        base: &str,
        files: &[ChangedFile],
    ) -> Result<Hunks, EditCheckError> {
        self.hunks(base, files, touched_range)
    }

    pub(super) fn selection_hunks(
        &self,
        base: &str,
        files: &[ChangedFile],
    ) -> Result<SelectionHunks, EditCheckError> {
        let mut tracked: Vec<&str> = Vec::new();
        for file in files.iter().filter(|file| !file.untracked) {
            tracked.push(&file.path);
            if let Some(old) = file.base_path.as_deref().filter(|old| *old != file.path) {
                tracked.push(old);
            }
        }
        if tracked.is_empty() {
            return Ok(SelectionHunks::default());
        }
        let mut args = vec![
            "diff",
            "-U0",
            "-M",
            "--relative",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            base,
            "--",
        ];
        args.extend(tracked);
        let (patch, cut) = self.stdout_capped(&args, MAX_DIFF_BYTES)?;
        let mut spans = parse_selection_hunks(&String::from_utf8_lossy(&patch));
        spans.incomplete |= cut;
        Ok(spans)
    }

    fn hunks(
        &self,
        base: &str,
        files: &[ChangedFile],
        range: fn(&str) -> Option<(usize, usize)>,
    ) -> Result<Hunks, EditCheckError> {
        let mut hunks = Hunks::new();
        let mut tracked: Vec<&str> = Vec::new();
        for file in files {
            if file.untracked {
                if let Ok(text) = std::fs::read(self.root.join(&file.path)) {
                    let lines = text.iter().filter(|&&byte| byte == b'\n').count()
                        + usize::from(text.last().is_some_and(|&byte| byte != b'\n'));
                    hunks.insert(file.path.clone(), vec![(1, lines.max(1))]);
                }
            } else {
                tracked.push(&file.path);
                if let Some(old) = file.base_path.as_deref().filter(|old| *old != file.path) {
                    tracked.push(old);
                }
            }
        }
        if tracked.is_empty() {
            return Ok(hunks);
        }
        let mut args = vec![
            "diff",
            "-U0",
            "-M",
            "--relative",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            base,
            "--",
        ];
        args.extend(tracked);
        let patch = self.stdout(&args)?;
        hunks.extend(parse_hunks(&String::from_utf8_lossy(&patch), range));
        Ok(hunks)
    }

    /// The content of `path` at the commit `base`, `None` when the commit has no such file.
    pub(super) fn base_blob(&self, base: &str, path: &str) -> Option<Vec<u8>> {
        let object = format!("{base}:./{path}");
        self.stdout(&["cat-file", "blob", &object]).ok()
    }

    /// Reads the base blobs of `paths` at `base`, using a single `git cat-file --batch` process
    /// when more than one path is requested.
    pub(super) fn base_blobs(&self, base: &str, paths: &[&str]) -> HashMap<String, Vec<u8>> {
        // The batch protocol ends a request at a line break, so such a path needs its own process.
        let batch = (paths.len() > 1 && !paths.iter().any(|path| path.contains('\n')))
            .then(|| self.batched_base_blobs(base, paths).ok())
            .flatten();
        batch.unwrap_or_else(|| {
            paths
                .iter()
                .filter_map(|path| Some((path.to_string(), self.base_blob(base, path)?)))
                .collect()
        })
    }

    fn batched_base_blobs(
        &self,
        base: &str,
        paths: &[&str],
    ) -> std::io::Result<HashMap<String, Vec<u8>>> {
        let mut child = self
            .command()
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut requests = child.stdin.take().expect("piped stdin");
        let answers = BufReader::new(child.stdout.take().expect("piped stdout"));
        let blobs = std::thread::scope(|scope| {
            scope.spawn(move || {
                for path in paths {
                    if writeln!(requests, "{base}:./{path}").is_err() {
                        break;
                    }
                }
            });
            // It takes `answers` by value: a reader that stops early must close the pipe, or git
            // and the writer wait for each other.
            read_batch(answers, paths)
        });
        let status = child.wait()?;
        blobs.and_then(|blobs| {
            status
                .success()
                .then_some(blobs)
                .ok_or_else(|| std::io::Error::other("git cat-file failed"))
        })
    }

    pub(super) fn regular_base_blob(
        &self,
        base: &str,
        path: &str,
        max_bytes: usize,
    ) -> Result<Option<Vec<u8>>, EditCheckError> {
        let entries = self.stdout(&["ls-tree", "-z", base, "--", path])?;
        let Some(entry) = entries
            .split(|&byte| byte == 0)
            .find(|entry| !entry.is_empty())
        else {
            return Ok(None);
        };
        let Some(tab) = entry.iter().position(|&byte| byte == b'\t') else {
            return Ok(None);
        };
        if &entry[tab + 1..] != path.as_bytes() {
            return Ok(None);
        }
        let Ok(metadata) = std::str::from_utf8(&entry[..tab]) else {
            return Ok(None);
        };
        let mut fields = metadata.split_ascii_whitespace();
        let Some(mode) = fields.next() else {
            return Ok(None);
        };
        if !matches!(mode, "100644" | "100755") || fields.next() != Some("blob") {
            return Ok(None);
        }
        let Some(object) = fields.next() else {
            return Ok(None);
        };
        let (blob, cut) = self.stdout_capped(&["cat-file", "blob", object], max_bytes)?;
        Ok((!cut).then_some(blob))
    }
}

fn merge_untracked(files: &mut Vec<ChangedFile>, untracked: &[u8]) {
    for path in String::from_utf8_lossy(untracked).split('\0') {
        if !path.is_empty() && !path.ends_with('/') {
            files.push(ChangedFile {
                path: path.to_string(),
                base_path: None,
                untracked: true,
            });
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files.dedup_by(|a, b| a.path == b.path);
}

fn parse_name_status(text: &str) -> Vec<ChangedFile> {
    let mut tokens = text.split('\0').filter(|token| !token.is_empty());
    let mut files = Vec::new();
    while let Some(status) = tokens.next() {
        let status = status.rsplit(' ').next().unwrap_or(status);
        let renamed = status.starts_with('R') || status.starts_with('C');
        let Some(first) = tokens.next() else { break };
        let (path, base_path) = if renamed {
            let Some(second) = tokens.next() else { break };
            (second, status.starts_with('R').then_some(first))
        } else if status.starts_with('A') {
            (first, None)
        } else {
            (first, Some(first))
        };
        files.push(ChangedFile {
            path: path.to_string(),
            base_path: base_path.map(str::to_string),
            untracked: false,
        });
    }
    files
}

fn parse_hunks(patch: &str, range: fn(&str) -> Option<(usize, usize)>) -> Hunks {
    let mut hunks = Hunks::new();
    let mut current: Option<String> = None;
    let mut in_header = false;
    for line in patch.lines() {
        if line.starts_with("diff --git ") {
            in_header = true;
            current = None;
        } else if in_header && let Some(header) = line.strip_prefix("+++ ") {
            current = new_path(header);
        } else if line.starts_with("@@ ") {
            in_header = false;
            if let (Some(path), Some(range)) = (&current, range(line)) {
                hunks.entry(path.clone()).or_default().push(range);
            }
        }
    }
    hunks
}

fn new_path(header: &str) -> Option<String> {
    parse_diff_path(header, "b/")
}

fn parse_old_path(header: &str) -> Option<String> {
    parse_diff_path(header, "a/")
}

fn parse_diff_path(header: &str, prefix: &str) -> Option<String> {
    let header = header.trim_end_matches('\t');
    if header == "/dev/null" {
        return None;
    }
    let path = if header.starts_with('"') {
        unquote(header)?
    } else {
        header.to_string()
    };
    path.strip_prefix(prefix).map(str::to_string)
}

fn parse_selection_hunks(patch: &str) -> SelectionHunks {
    let mut spans = SelectionHunks::default();
    let mut old_path: Option<String> = None;
    let mut new_path: Option<String> = None;
    let mut new_path_is_deleted = false;
    let mut in_header = false;
    for line in patch.lines() {
        if line.starts_with("diff --git ") {
            in_header = true;
            old_path = None;
            new_path = None;
            new_path_is_deleted = false;
        } else if in_header && let Some(header) = line.strip_prefix("--- ") {
            old_path = parse_old_path(header);
        } else if in_header && let Some(header) = line.strip_prefix("+++ ") {
            new_path = parse_diff_path(header, "b/");
            new_path_is_deleted = new_path.is_none();
        } else if line.starts_with("@@ ") {
            in_header = false;
            let Some(path) = new_path.clone().or_else(|| old_path.clone()) else {
                spans.incomplete = true;
                continue;
            };
            let Some((old_start, old_count, new_start, new_count)) = hunk_ranges(line) else {
                spans.incomplete = true;
                continue;
            };
            spans.paths_with_hunks.insert(path.clone());
            if old_count > 0
                && !new_path_is_deleted
                && old_path.as_ref() == Some(&path)
                && let Some(range) = side_range(old_start, old_count)
            {
                spans.old.entry(path.clone()).or_default().push(range);
            }
            if !new_path_is_deleted {
                if new_count > 0 {
                    if let Some(range) = side_range(new_start, new_count) {
                        spans.added.entry(path.clone()).or_default().push(range);
                        spans.touched.entry(path.clone()).or_default().push(range);
                    } else {
                        spans.incomplete = true;
                    }
                } else if old_count > 0 {
                    let line = new_start.max(1);
                    spans
                        .touched
                        .entry(path.clone())
                        .or_default()
                        .push((line, line));
                }
            }
            if old_count > 0 && new_count == 0 {
                if spans.deletions.len() < MAX_SELECTION_HUNKS {
                    spans.deletions.push(DeletionHunk {
                        path,
                        head_line: old_start.max(1),
                        removed_lines: old_count,
                        before: new_start,
                    });
                } else {
                    spans.incomplete = true;
                }
            }
        }
    }
    spans
}

fn hunk_ranges(header: &str) -> Option<(usize, usize, usize, usize)> {
    let old_side = parse_side(header.split_whitespace().nth(1)?, '-')?;
    let new_side = parse_side(header.split_whitespace().nth(2)?, '+')?;
    Some((old_side.0, old_side.1, new_side.0, new_side.1))
}

fn parse_side(side: &str, prefix: char) -> Option<(usize, usize)> {
    let side = side.strip_prefix(prefix)?;
    match side.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((side.parse().ok()?, 1)),
    }
}

fn side_range(start: usize, count: usize) -> Option<(usize, usize)> {
    if count == 0 {
        return None;
    }
    Some((start, start.checked_add(count - 1)?))
}

/// The text of a path that git quoted with C escapes (`"a\"b"`, `"caf\303\251"`).
fn unquote(quoted: &str) -> Option<String> {
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
    let bytes = inner.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'\\' {
            out.push(bytes[index]);
            index += 1;
            continue;
        }
        index += 1;
        let escaped = *bytes.get(index)?;
        match escaped {
            b'0'..=b'7' => {
                let digits = &inner[index..(index + 3).min(inner.len())];
                out.push(u8::from_str_radix(digits, 8).ok()?);
                index += 3;
                continue;
            }
            b't' => out.push(b'\t'),
            b'n' => out.push(b'\n'),
            other => out.push(other),
        }
        index += 1;
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

/// The new-side range of a hunk header `@@ -a,b +c,d @@`, `None` for a hunk that adds no line.
fn new_range(header: &str) -> Option<(usize, usize)> {
    let new_side = header.split_whitespace().nth(2)?.strip_prefix('+')?;
    let (start, count) = match new_side.split_once(',') {
        Some((start, count)) => (start.parse::<usize>().ok()?, count.parse::<usize>().ok()?),
        None => (new_side.parse::<usize>().ok()?, 1),
    };
    (count > 0).then(|| (start, start + count - 1))
}

/// [`new_range`], or for a hunk that adds no line, the line before the removed ones (`+4,0` removes
/// lines after line 4), and line 1 when the removal starts the file.
fn touched_range(header: &str) -> Option<(usize, usize)> {
    new_range(header).or_else(|| {
        let new_side = header.split_whitespace().nth(2)?.strip_prefix('+')?;
        let start = new_side
            .split_once(',')
            .map_or(new_side, |(start, _)| start)
            .parse::<usize>()
            .ok()?
            .max(1);
        Some((start, start))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hunk_header_gives_the_new_side_range() {
        assert_eq!(new_range("@@ -3,2 +5,4 @@ fn x()"), Some((5, 8)));
        assert_eq!(new_range("@@ -3 +5 @@"), Some((5, 5)));
        assert_eq!(new_range("@@ -3,2 +2,0 @@"), None);
    }

    #[test]
    fn a_hunk_that_only_removes_lines_touches_the_line_before_them() {
        assert_eq!(touched_range("@@ -3,2 +5,4 @@ fn x()"), Some((5, 8)));
        assert_eq!(touched_range("@@ -3,2 +2,0 @@"), Some((2, 2)));
        assert_eq!(touched_range("@@ -1,2 +0,0 @@"), Some((1, 1)));
    }

    #[test]
    fn name_status_pairs_renames_and_marks_additions() {
        let files = parse_name_status("M\0a.rs\0A\0b.rs\0R100\0old.rs\0new.rs\0D\0gone.rs\0");
        let summary: Vec<(&str, Option<&str>)> = files
            .iter()
            .map(|f| (f.path.as_str(), f.base_path.as_deref()))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("a.rs", Some("a.rs")),
                ("b.rs", None),
                ("new.rs", Some("old.rs")),
                ("gone.rs", Some("gone.rs")),
            ]
        );
    }

    #[test]
    fn hunks_are_keyed_by_the_new_path_and_content_lines_are_not_headers() {
        let patch = "diff --git a/x.sql b/x.sql\n--- a/x.sql\n+++ b/x.sql\t\n@@ -1,2 +1,2 @@\n--- old comment\n+++ new comment\n@@ -9,0 +10,3 @@\n+a\n+b\n+c\ndiff --git a/gone.rs b/gone.rs\n--- a/gone.rs\n+++ /dev/null\n@@ -1,3 +0,0 @@\n-x\n";
        let hunks = parse_hunks(patch, new_range);
        assert_eq!(hunks.get("x.sql"), Some(&vec![(1, 2), (10, 12)]));
        assert!(!hunks.contains_key("gone.rs"));
    }

    #[test]
    fn a_quoted_path_is_unescaped() {
        assert_eq!(unquote(r#""a\"b""#).as_deref(), Some("a\"b"));
        assert_eq!(unquote(r#""caf\303\251""#).as_deref(), Some("café"));
        assert_eq!(
            new_path(r#""b/with \"quote\".rs""#).as_deref(),
            Some("with \"quote\".rs")
        );
    }

    #[test]
    fn a_path_with_spaces_keeps_its_name_without_the_trailing_tab() {
        assert_eq!(
            new_path("b/my pkg/a b.py\t").as_deref(),
            Some("my pkg/a b.py")
        );
    }

    fn committed(files: &[(&str, &[u8])]) -> (tempfile::TempDir, Git) {
        let temp = crate::safe_tempdir();
        let git = Git {
            root: temp.path().into(),
        };
        for (path, content) in files {
            fs::write(temp.path().join(path), content).unwrap();
        }
        for arguments in [
            &["init", "-q"][..],
            &["add", "-A"],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "base",
            ],
        ] {
            let status = git.command().args(arguments).status().unwrap();
            assert!(status.success(), "{arguments:?}");
        }
        (temp, git)
    }

    #[test]
    fn one_batch_reads_many_base_files_and_leaves_out_a_missing_one() {
        let (_temp, git) = committed(&[
            ("a.txt", b"one\ntwo"),
            ("b c.bin", b"\0\n\xff\n"),
            ("empty.txt", b""),
        ]);

        let blobs = git
            .batched_base_blobs("HEAD", &["a.txt", "gone.txt", "b c.bin", "empty.txt"])
            .unwrap();

        assert_eq!(blobs.len(), 3);
        assert_eq!(blobs["a.txt"], b"one\ntwo");
        assert_eq!(blobs["b c.bin"], b"\0\n\xff\n");
        assert_eq!(blobs["empty.txt"], b"");
    }

    #[cfg(unix)]
    #[test]
    fn a_base_file_with_a_line_break_in_its_name_is_read() {
        let (_temp, git) = committed(&[("a\nb.txt", b"odd"), ("c.txt", b"plain")]);

        let blobs = git.base_blobs("HEAD", &["a\nb.txt", "c.txt"]);

        assert_eq!(blobs["a\nb.txt"], b"odd");
        assert_eq!(blobs["c.txt"], b"plain");
    }

    #[test]
    fn an_unexpected_batch_answer_is_an_error() {
        for answer in ["", "123 submodule\n", "123 blob 9\nshort"] {
            assert!(
                read_batch(answer.as_bytes(), &["a.txt"]).is_err(),
                "{answer}"
            );
        }
    }
}
