use rusqlite::Connection;
use sha2::Digest;
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;
use tracing::{error, info, warn};

use crate::queries;
use crate::workspace::Workspace;

#[derive(Debug, Error)]
pub enum SyncError {
    #[error(
        "julie-extract not found. Put it on PATH or set JULIE_EXTRACT_BIN. Download: https://github.com/anortham/julie-extractors/releases"
    )]
    BinaryNotFound,
    #[error("Extractor failed with status {0}: {1}")]
    ExtractionFailed(i32, String),
    #[error("IO error during synchronization: {0}")]
    Io(#[from] std::io::Error),
    #[error("Database error during synchronization: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("Database error: {0}")]
    DbInit(#[from] crate::db::DbError),
    #[error("workspace traversal failed: {0}")]
    Walk(#[from] ignore::Error),
    #[error("extractor did not index the requested file: {0}")]
    TargetNotIndexed(String),
    #[error(
        "the index at '{db}' is not a readable database, and its rebuild failed: {cause}. {remedy}"
    )]
    UnreadableIndex {
        db: String,
        cause: String,
        remedy: String,
    },
    #[error(
        "Could not establish a fresh index for '{root}' ({failure_count} failure(s)): {details}. Fix the reported filesystem or extractor issue, then retry. {remedy}"
    )]
    ReconciliationIncomplete {
        root: String,
        failure_count: usize,
        details: String,
        remedy: String,
    },
    #[error(
        "Could not establish a fresh index for '{root}': reconciliation failed: {cause}. Fix the reported issue, then retry. {remedy}"
    )]
    ReconciliationFailed {
        root: String,
        cause: String,
        remedy: String,
    },
}

pub const PINNED_JULIE_VERSION: &str = "3.17.0";

/// Extraction level for new artifacts: facts, call and variable-reference identifiers,
/// call metadata, and annotations, without full-level metrics or source regions.
pub const EXTRACTION_LEVEL: &str = "references";

static CACHED_JULIE_BIN: std::sync::OnceLock<Option<(PathBuf, String)>> =
    std::sync::OnceLock::new();
static HEADER_SCAN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Discovers the `julie-extract` binary and caches the result.
///
/// The first candidate whose version matches the pin wins. When none matches, the first
/// candidate found is used and a warning is logged.
pub fn find_julie_extract_binary() -> Option<PathBuf> {
    installed_extractor().map(|(bin, _)| bin)
}

/// Version reported by the `julie-extract` binary in use, or the pin when none was found.
pub fn installed_extractor_version() -> String {
    installed_extractor()
        .map(|(_, version)| version)
        .unwrap_or_else(|| PINNED_JULIE_VERSION.to_string())
}

fn installed_extractor() -> Option<(PathBuf, String)> {
    CACHED_JULIE_BIN
        .get_or_init(|| {
            let candidates: Vec<(PathBuf, String)> = julie_extract_candidates()
                .into_iter()
                .filter_map(|bin| extractor_version(&bin).map(|version| (bin, version)))
                .collect();
            let pinned = candidates
                .iter()
                .find(|(_, version)| version == PINNED_JULIE_VERSION)
                .cloned();
            if pinned.is_some() {
                return pinned;
            }
            let first = candidates.into_iter().next()?;
            tracing::warn!(
                found = %first.1,
                pinned = %PINNED_JULIE_VERSION,
                binary = %first.0.display(),
                "julie-extract version differs from pinned version; AST facts may drift"
            );
            Some(first)
        })
        .clone()
}

pub(crate) fn extractor_version(bin: &Path) -> Option<String> {
    let output = Command::new(bin).arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.split_whitespace().last().map(str::to_string)
}

fn julie_extract_candidates() -> Vec<PathBuf> {
    let exe_name = if cfg!(windows) {
        "julie-extract.exe"
    } else {
        "julie-extract"
    };
    let mut candidates = Vec::new();

    if let Ok(path_str) = std::env::var("JULIE_EXTRACT_BIN") {
        candidates.push(PathBuf::from(path_str));
    }

    // The current directory is never searched: it may be another repository with its own
    // older `.tools/julie-extract`. A source build finds the checkout's `.tools` above `target/`.
    if let Ok(exe) = std::env::current_exe() {
        candidates.extend(exe_dir_candidates(&exe, exe_name));
    }

    if let Ok(p) = which::which("julie-extract") {
        candidates.push(p);
    }

    candidates
        .into_iter()
        .filter(|p| p.is_file())
        .map(|p| crate::workspace::normalize_path(&p))
        .collect()
}

/// The extractor next to `exe` and in each `.tools` folder above it, for the path as run and,
/// when it is a symlink such as `~/.code-kb/bin/code-kb`, for the file it points to.
fn exe_dir_candidates(exe: &Path, exe_name: &str) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = exe.parent().map(Path::to_path_buf).into_iter().collect();
    if let Some(resolved) = std::fs::canonicalize(exe)
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        && !dirs.contains(&resolved)
    {
        dirs.push(resolved);
    }
    dirs.iter()
        .flat_map(|exe_dir| {
            std::iter::once(exe_dir.join(exe_name)).chain(
                exe_dir
                    .ancestors()
                    .map(|dir| dir.join(".tools").join(exe_name)),
            )
        })
        .collect()
}

/// Page cache of a julie-extract write, in SQLite's negative-KiB form. julie's own default is an
/// eighth of physical memory up to 8 GiB, so a scan's memory grows with the index; on hermes-agent
/// 1 GiB lowers the peak from 5.4 GB to 2.1 GB for 1.4% more scan time.
const JULIE_CACHE_KIB: &str = "-1048576";

/// Run julie-extract command with arguments. `JULIE_BULK_CACHE_KIB` in the environment overrides
/// [`JULIE_CACHE_KIB`].
pub fn execute_julie_extract(args: &[&str]) -> Result<String, SyncError> {
    let bin = find_julie_extract_binary().ok_or(SyncError::BinaryNotFound)?;
    let cache_kib =
        std::env::var("JULIE_BULK_CACHE_KIB").unwrap_or_else(|_| JULIE_CACHE_KIB.to_string());

    let mut attempts = 0;
    loop {
        let output = Command::new(&bin)
            .args(args)
            .env("JULIE_BULK_CACHE_KIB", &cache_kib)
            .output()
            .map_err(SyncError::Io)?;

        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).to_string());
        }

        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        // Retry on database lock / busy collisions with backoff
        if (stderr.contains("database is locked")
            || stderr.contains("busy")
            || stderr.contains("SQLITE_BUSY"))
            && attempts < 5
        {
            attempts += 1;
            std::thread::sleep(std::time::Duration::from_millis(50 * (1 << attempts)));
            continue;
        }

        let code = output.status.code().unwrap_or(-1);
        return Err(SyncError::ExtractionFailed(code, stderr));
    }
}

fn is_header_path(rel_path: &str) -> bool {
    Path::new(rel_path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("h"))
}

/// Tier 1 & Incremental Update: updates one file, except headers use a content-aware scan for language detection.
pub fn update_file(workspace: &Workspace, db_path: &Path, rel_path: &str) -> Result<(), SyncError> {
    if db_path.is_file() && is_header_path(rel_path) {
        return scan_header_file(workspace, db_path, rel_path);
    }

    let root_str = workspace.canonical_root.to_string_lossy();
    let db_str = db_path.to_string_lossy();

    write_incrementally(
        workspace,
        db_path,
        &[
            "update", "--root", &root_str, "--db", &db_str, "--file", rel_path,
        ],
    )
}

/// Runs an extractor write into the existing index. julie-extract refuses one when another
/// extractor build wrote the index (`fingerprint_mismatch`), so the whole index is rescanned in
/// place instead. A forced scan commits atomically, so open readers never see a swapped file.
fn write_incrementally(
    workspace: &Workspace,
    db_path: &Path,
    args: &[&str],
) -> Result<(), SyncError> {
    match execute_julie_extract(args) {
        Err(SyncError::ExtractionFailed(_, stderr)) if is_fingerprint_mismatch(&stderr) => {
            warn!("Index was written by another julie-extract build; rescanning it");
            scan_workspace(workspace, db_path, true)
        }
        Err(error) => Err(error),
        Ok(_) => crate::db::normalize_extractor_facts_path(db_path).map_err(|e| {
            error!(db = %db_path.display(), "Linking method owners failed: {e}");
            e.into()
        }),
    }
}

fn is_fingerprint_mismatch(stderr: &str) -> bool {
    stderr.contains("fingerprint_mismatch")
}

/// julie-extract cannot read the artifact, or cannot write it before a schema migration that it
/// does not run, so only a new artifact works.
fn needs_new_artifact(stderr: &str) -> bool {
    stderr.contains("schema_incompatible") || stderr.contains("schema_migration_required")
}

fn scan_header_file(
    workspace: &Workspace,
    db_path: &Path,
    rel_path: &str,
) -> Result<(), SyncError> {
    // ponytail: serializes header scans per process; use workspace-scoped locks if concurrent workspaces need throughput.
    let _scan_lock = HEADER_SCAN_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if header_hash_matches_disk(workspace, db_path, rel_path)? {
        return Ok(());
    }
    // Julie 3.5.0 classifies `.h` files as C in `update`, while a content-aware scan preserves C++ Qt facts.
    scan_workspace(workspace, db_path, false)?;

    if !header_hash_matches_disk(workspace, db_path, rel_path)? {
        return Err(SyncError::TargetNotIndexed(rel_path.to_string()));
    }

    Ok(())
}

fn header_hash_matches_disk(
    workspace: &Workspace,
    db_path: &Path,
    rel_path: &str,
) -> Result<bool, SyncError> {
    let stored_hash = {
        let conn = crate::db::open_read_only(db_path)?;
        queries::get_file(&conn, rel_path)
            .map_err(|error| match error {
                queries::QueryError::Sqlite(error) => SyncError::Db(error),
                _ => SyncError::TargetNotIndexed(rel_path.to_string()),
            })?
            .map(|file| file.content_hash)
    };
    let Some(stored_hash) = stored_hash else {
        return Ok(false);
    };
    let disk_bytes = match std::fs::read(workspace.canonical_root.join(rel_path)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };

    Ok(compute_content_hash_matches(&disk_bytes, &stored_hash))
}

/// Delete a file's extraction records from the database.
pub fn delete_file(workspace: &Workspace, db_path: &Path, rel_path: &str) -> Result<(), SyncError> {
    let root_str = workspace.canonical_root.to_string_lossy();
    let db_str = db_path.to_string_lossy();

    write_incrementally(
        workspace,
        db_path,
        &[
            "delete", "--root", &root_str, "--db", &db_str, "--file", rel_path,
        ],
    )
}

/// Initial or full scan to build/refresh the database.
///
/// An artifact the extractor cannot read (empty, torn, or older schema) is removed and
/// rebuilt from scratch.
pub fn scan_workspace(workspace: &Workspace, db_path: &Path, force: bool) -> Result<(), SyncError> {
    let root_str = workspace.canonical_root.to_string_lossy();
    let db_str = db_path.to_string_lossy();
    let own_pid = std::process::id().to_string();

    ensure_index_dir(db_path)?;
    let excludes = write_hard_excludes()?;
    let excludes_str = excludes.path().to_string_lossy();

    let scan_args = |new_artifact: bool| {
        let mut args = vec![
            "scan",
            "--root",
            &*root_str,
            "--db",
            &*db_str,
            "--ignore-file",
            &*excludes_str,
        ];
        if new_artifact {
            args.extend(["--level", EXTRACTION_LEVEL]);
        }
        if cfg!(unix) {
            args.extend(["--parent-pid", &*own_pid]);
        }
        if force {
            args.push("--force");
        }
        args
    };

    let rewrites_index = force && db_path.exists();
    if rewrites_index && let Err(e) = crate::db::suspend_fts_index_path(db_path) {
        warn!(db = %db_path.display(), "Search triggers stay active for the forced scan: {e}");
    }

    match execute_julie_extract(&scan_args(!db_path.exists())) {
        Ok(_) => {}
        Err(SyncError::ExtractionFailed(_, stderr))
            if needs_new_artifact(&stderr) && db_path.exists() =>
        {
            warn!("Extractor cannot use the existing artifact; rebuilding from scratch");
            let side_file = PathBuf::from(format!("{}.rescan-{own_pid}", db_path.display()));
            return scan_into_side_file(workspace, db_path, &side_file);
        }
        Err(SyncError::ExtractionFailed(_, stderr))
            if is_fingerprint_mismatch(&stderr) && !force && db_path.exists() =>
        {
            warn!("Index was written by another julie-extract build; rescanning it");
            return scan_workspace(workspace, db_path, true);
        }
        Err(SyncError::ExtractionFailed(1, stderr))
            if stderr.starts_with("partial") && db_path.exists() =>
        {
            warn!(
                "Extractor skipped files it could not read; the next reconcile retries them:\n{stderr}"
            );
        }
        Err(e) => {
            if rewrites_index && let Err(e) = crate::db::ensure_fts_index_path(db_path) {
                warn!(db = %db_path.display(), "FTS index preparation failed: {e}");
            }
            return Err(e);
        }
    }

    crate::db::ensure_fts_index_path(db_path).map_err(|e| {
        error!(db = %db_path.display(), "FTS index preparation failed: {e}");
        e
    })?;

    Ok(())
}

/// Rebuilds the index when it was written by a `julie-extract` other than the one in use or
/// at another extraction level, or when SQLite cannot read it as a database. Returns `true`
/// when a rebuild ran. An index that a newer `julie-extract` wrote is kept, so an older binary
/// never replaces it. The rebuild scans a fresh artifact because the extractor refuses to write
/// into one with an older schema.
pub fn ensure_index_matches_extractor(
    workspace: &Workspace,
    db_path: &Path,
    extractor_version: &str,
) -> Result<bool, SyncError> {
    if !db_path.exists() {
        return Ok(false);
    }
    // Servers that start together on one stale index must not each scan it into the same
    // side file; the first rebuilds and the others wait, then find the index current.
    let _rebuild_lock = std::fs::File::create(format!("{}.rebuild.lock", db_path.display()))
        .and_then(|file| file.lock().map(|()| file))
        .map_err(|e| warn!(db = %db_path.display(), "Index rebuild lock unavailable: {e}"))
        .ok();
    if crate::db::is_unreadable_database(db_path) {
        warn!(db = %db_path.display(), "Index is not a readable SQLite database; rebuilding");
        rebuild_index(workspace, db_path).map_err(|e| SyncError::UnreadableIndex {
            db: db_path.display().to_string(),
            cause: e.to_string().trim_end().to_string(),
            remedy: scan_remedy(&workspace.canonical_root),
        })?;
        return Ok(true);
    }
    let Some((recorded, level)) = other_writer(db_path, extractor_version) else {
        return Ok(false);
    };
    if let Some(newer) = newest_writer_version(db_path, &recorded)
        .filter(|newest| version_is_older(extractor_version, newest))
    {
        warn!(
            written_by = %newer,
            installed = %extractor_version,
            "Index was written by a newer julie-extract than the one in use; keeping it"
        );
        return Ok(false);
    }
    info!(
        recorded = %recorded,
        installed = %extractor_version,
        level = %level,
        wanted_level = %EXTRACTION_LEVEL,
        "Index holds rows from a different julie-extract version or level; rebuilding"
    );
    rebuild_index(workspace, db_path)?;
    Ok(true)
}

/// The command that rebuilds the index of `root` from scratch. It names the running binary,
/// because a plugin install does not put `code-kb` on `PATH`.
pub fn scan_remedy(root: &Path) -> String {
    scan_remedy_text(
        &running_binary(),
        &root.display().to_string(),
        cfg!(windows),
    )
}

/// The remedy text for `binary` and `root`. On Windows it gives the command for PowerShell
/// (Codex and most agents) and for Git Bash (Claude Code), since no one form runs in both:
/// PowerShell runs a quoted path only after the call operator `&`, which `sh` rejects.
fn scan_remedy_text(binary: &str, root: &str, windows: bool) -> String {
    if windows {
        format!(
            "Run `& {} scan --root {}` in PowerShell or `{} scan --root {}` in Git Bash to rebuild the index.",
            powershell_argument(binary),
            powershell_argument(root),
            posix_argument(binary),
            posix_argument(root)
        )
    } else {
        format!(
            "Run `{} scan --root {}` to rebuild the index.",
            posix_argument(binary),
            posix_argument(root)
        )
    }
}

/// `arg` as one `sh` word: bare when it holds only characters that `sh` and `bash` take
/// literally, else in single quotes. A backslash is not bare, because `sh` drops it.
fn posix_argument(arg: &str) -> String {
    let bare = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_alphanumeric() || "/:._-+@%,=".contains(c));
    if bare {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

/// `arg` as one PowerShell word: always in single quotes, where nothing expands. PowerShell
/// also ends a single-quoted string at the typographic single quotes, so each of them is
/// doubled like `'`.
fn powershell_argument(arg: &str) -> String {
    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('\'');
    for c in arg.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            quoted.push(c);
        }
        quoted.push(c);
    }
    quoted.push('\'');
    quoted
}

/// The path of the running `code-kb` binary, or `code-kb` when the platform cannot tell.
fn running_binary() -> String {
    let Ok(exe) = std::env::current_exe() else {
        return "code-kb".to_string();
    };
    let exe = dunce::simplified(&exe).display().to_string();
    // Linux appends this to the path of a binary that a rebuild or an update replaced on disk
    // after it started; the path itself names the binary that replaced it.
    match exe.strip_suffix(" (deleted)") {
        Some(path) => path.to_string(),
        None => exe,
    }
}

/// True when the index records a `julie-extract` version or extraction level other than the ones
/// in use, or holds a file row that another version wrote. A hook checks this before it reads
/// or writes the index, because the first write would rescan the whole index in place.
pub fn index_written_by_other_extractor(db_path: &Path, extractor_version: &str) -> bool {
    other_writer(db_path, extractor_version).is_some()
}

/// The recorded version and level of an index that [`index_written_by_other_extractor`] flags.
fn other_writer(db_path: &Path, extractor_version: &str) -> Option<(String, String)> {
    let metadata = |key: &str| -> Option<String> {
        let conn = crate::db::open_read_only(db_path).ok()?;
        conn.query_row(
            "SELECT value FROM artifact_metadata WHERE key = ?1",
            [key],
            |r| r.get(0),
        )
        .ok()
    };
    let recorded = metadata("binary_version")?;
    let level = metadata("index_level").unwrap_or_else(|| "full".to_string());
    let current = recorded == extractor_version
        && level == EXTRACTION_LEVEL
        && !has_file_written_by_another_extractor(db_path, extractor_version);
    (!current).then_some((recorded, level))
}

/// Scans into a side file and swaps it in only after the scan succeeds, so a failed rebuild
/// leaves the previous index in place. It first waits for the stopped watchers of the root,
/// which can still scan the index or hold it open.
fn rebuild_index(workspace: &Workspace, db_path: &Path) -> Result<(), SyncError> {
    crate::watcher::wait_for_stopped_watchers(&workspace.canonical_root);
    let rebuilt = PathBuf::from(format!("{}.rebuild", db_path.display()));
    scan_into_side_file(workspace, db_path, &rebuilt)
}

/// Scans a new artifact into `side_file` and moves it over `db_path`. The index file stays in
/// place while the scan runs, so readers and the project-root check never find it missing.
fn scan_into_side_file(
    workspace: &Workspace,
    db_path: &Path,
    side_file: &Path,
) -> Result<(), SyncError> {
    remove_artifact_files(side_file)?;
    let scanned = scan_workspace(workspace, side_file, true).and_then(|()| {
        let conn = crate::db::open_read_write(side_file)?;
        crate::db::checkpoint_truncate(&conn)?;
        Ok(())
    });
    if let Err(e) = scanned {
        let _ = remove_artifact_files(side_file);
        return Err(e);
    }
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", side_file.display()));
        match std::fs::remove_file(format!("{}{suffix}", db_path.display())) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    if std::fs::rename(side_file, db_path).is_err() {
        // Windows refuses to replace a file that another handle holds open.
        remove_artifact_files(db_path)?;
        std::fs::rename(side_file, db_path)?;
    }
    Ok(())
}

/// The newest `julie-extract` version recorded for the artifact or any of its file rows.
fn newest_writer_version(db_path: &Path, recorded: &str) -> Option<String> {
    let revisions: Vec<String> = crate::db::open_read_only(db_path)
        .ok()
        .and_then(|conn| {
            let mut stmt = conn
                .prepare("SELECT DISTINCT binary_version FROM extraction_revisions")
                .ok()?;
            let versions = stmt
                .query_map([], |r| r.get(0))
                .ok()?
                .filter_map(Result::ok)
                .collect();
            Some(versions)
        })
        .unwrap_or_default();
    std::iter::once(recorded.to_string())
        .chain(revisions)
        .filter(|version| parse_version(version).is_some())
        .max_by_key(|version| parse_version(version))
}

fn parse_version(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// False when either version is not dotted numbers, so an unreadable version never blocks a rebuild.
fn version_is_older(candidate: &str, than: &str) -> bool {
    matches!((parse_version(candidate), parse_version(than)), (Some(a), Some(b)) if a < b)
}

/// A `julie-extract update` run by a newer binary stamps its version into `artifact_metadata`
/// but leaves every unchanged file's rows as the older binary wrote them, so the guard also
/// checks the revision that last wrote each file.
fn has_file_written_by_another_extractor(db_path: &Path, extractor_version: &str) -> bool {
    let Ok(conn) = crate::db::open_read_only(db_path) else {
        return false;
    };
    conn.query_row(
        "SELECT 1 FROM files f
         JOIN extraction_revisions r ON r.revision_id = f.last_revision_id
         WHERE r.binary_version != ?1
         LIMIT 1",
        [extractor_version],
        |_| Ok(true),
    )
    .unwrap_or(false)
}

fn remove_artifact_files(db_path: &Path) -> Result<(), SyncError> {
    for suffix in ["", "-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", db_path.display()));
        match std::fs::remove_file(&sidecar) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// Check if disk content matches the stored hash in the database.
pub fn compute_content_hash_matches(disk_bytes: &[u8], stored_hash: &str) -> bool {
    if stored_hash.starts_with("blake3:") {
        let b3 = format!("blake3:{}", blake3::hash(disk_bytes).to_hex());
        b3 == stored_hash
    } else {
        let b3 = blake3::hash(disk_bytes).to_hex().to_string();
        if b3 == stored_hash {
            return true;
        }
        let mut hasher = sha2::Sha256::new();
        sha2::Digest::update(&mut hasher, disk_bytes);
        let sha = hex::encode(sha2::Digest::finalize(hasher));
        sha == stored_hash || format!("sha256:{sha}") == stored_hash
    }
}

/// Tier 2: Just-In-Time Staleness Guard
/// Checks if a file on disk has been modified since it was indexed in SQLite.
/// If dirty or missing from index, re-extracts the file synchronously (< 5ms).
pub fn ensure_fresh_file(
    workspace: &Workspace,
    db_path: &Path,
    conn: &Connection,
    rel_path: &str,
) -> Result<bool, SyncError> {
    let abs_path = workspace.canonical_root.join(rel_path);
    let meta = match std::fs::metadata(&abs_path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let existing_file = queries::get_file(conn, rel_path).map_err(|e| match e {
                queries::QueryError::Sqlite(err) => SyncError::Db(err),
                _ => SyncError::Db(rusqlite::Error::QueryReturnedNoRows),
            })?;
            if existing_file.is_some() {
                delete_file(workspace, db_path, rel_path)?;
                return Ok(true);
            }
            return Ok(false);
        }
        Err(error) => return Err(SyncError::Io(error)),
    };

    if meta.is_dir() {
        return Ok(false);
    }

    let disk_bytes = meta.len() as i64;

    // Look up file in SQLite files table
    let existing_file = queries::get_file(conn, rel_path).map_err(|e| match e {
        queries::QueryError::Sqlite(err) => SyncError::Db(err),
        _ => SyncError::Db(rusqlite::Error::QueryReturnedNoRows),
    })?;

    let is_dirty = match existing_file {
        None => true, // Not yet in index
        Some(f) => {
            // Fast check: byte count difference
            if f.content_bytes != disk_bytes {
                true
            } else {
                let disk_content = std::fs::read(&abs_path)?;
                !compute_content_hash_matches(&disk_content, &f.content_hash)
            }
        }
    };

    if is_dirty {
        let stored_root: Option<String> = conn
            .query_row(
                "SELECT value FROM artifact_metadata WHERE key = 'root_path'",
                [],
                |r| r.get(0),
            )
            .ok();
        if let Some(r) = stored_root
            && !crate::workspace::paths_equal(Path::new(&r), &workspace.canonical_root)
        {
            crate::db::retarget_artifact_root(db_path, &workspace.canonical_root)?;
        }

        update_file(workspace, db_path, rel_path)?;
        return Ok(true);
    }

    Ok(false)
}

/// Cold-Start Reconciliation Report
#[derive(Debug, Default)]
pub struct ReconcileReport {
    pub added: Vec<String>,
    pub modified: Vec<String>,
    pub deleted: Vec<String>,
}

/// Shortens `text` to at most `max_chars` characters. A cut ends at a space and is marked with
/// `…`, so a path in the text is either whole or left out.
pub(crate) fn bounded_detail(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let head = text
        .char_indices()
        .nth(max_chars.saturating_sub(2))
        .map_or(text, |(end, _)| &text[..end]);
    let head = match head.rfind(' ') {
        Some(space) if space > 0 => &head[..space],
        _ => head,
    };
    format!("{} …", head.trim_end_matches([' ', ':', ';', ',']))
}

#[derive(Default)]
struct ReconcileFailures {
    count: usize,
    details: Vec<String>,
}

impl ReconcileFailures {
    fn record(&mut self, detail: impl Into<String>) {
        self.count += 1;
        if self.details.len() < 5 {
            self.details.push(bounded_detail(&detail.into(), 512));
        }
    }

    fn summary(&self) -> String {
        let mut summary = self.details.join("; ");
        let remaining = self.count.saturating_sub(self.details.len());
        if remaining > 0 {
            summary.push_str(&format!("; and {remaining} more reconciliation failure(s)"));
        }
        summary
    }
}

/// The index file and its SQLite sidecars. An index that `--db` puts inside the project is
/// never a project file.
fn is_index_file(path: &Path, index: &Path) -> bool {
    path == index
        || (path.parent() == index.parent()
            && path
                .file_name()
                .zip(index.file_name())
                .is_some_and(|(name, index_name)| {
                    ["-wal", "-shm", "-journal"].iter().any(|suffix| {
                        let mut sidecar = index_name.to_os_string();
                        sidecar.push(suffix);
                        name == sidecar
                    })
                }))
}

fn retain_unreadable_path(
    path: &Path,
    root: &Path,
    prefixes: &mut Vec<String>,
    unreadable_root: &mut bool,
) {
    let path = dunce::simplified(path);
    match crate::workspace::strip_prefix_lossy(path, root) {
        Some(relative) => {
            let relative = crate::workspace::to_forward_slash(relative)
                .trim_start_matches('/')
                .to_string();
            if relative.is_empty() || relative == "." {
                *unreadable_root = true;
            } else {
                prefixes.push(relative);
            }
        }
        None => *unreadable_root = true,
    }
}

/// Cold-start background sweep: checks filesystem against SQLite `files` records.
/// Streams disk checks and uses an in-memory SQLite index to eliminate repository-wide heap HashMaps.
/// Creates a missing index. A git worktree copies its parent repository's index and
/// reconciles it against the worktree files, which is much faster than a full scan;
/// anything else runs a full scan. A copy that another `julie-extract` wrote is rebuilt. It
/// first waits for the stopped watchers of the root.
pub fn create_index(workspace: &Workspace, db_path: &Path) -> Result<(), SyncError> {
    crate::watcher::wait_for_stopped_watchers(&workspace.canonical_root);
    if let Some(parent_db) = parent_repository_db(&workspace.canonical_root)
        && copy_parent_index(workspace, db_path, &parent_db)
    {
        ensure_index_matches_extractor(workspace, db_path, &installed_extractor_version())?;
        return Ok(());
    }
    scan_workspace(workspace, db_path, false)
}

/// Writes the folders and file endings that code-kb never indexes to a temporary ignore file
/// for julie. julie's own list lacks some of them, and a reconcile would delete what it scanned.
fn write_hard_excludes() -> std::io::Result<tempfile::NamedTempFile> {
    use std::io::Write;
    let dirs = crate::workspace::HARD_EXCLUDED_DIRS
        .iter()
        .map(|dir| format!("{dir}/\n"));
    let suffixes = crate::workspace::HARD_EXCLUDED_SUFFIXES
        .iter()
        .map(|suffix| format!("*{suffix}\n"));
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(dirs.chain(suffixes).collect::<String>().as_bytes())?;
    file.flush()?;
    Ok(file)
}

/// Creates the index directory. A `.code-kb` directory also gets a `.gitignore` that
/// hides it from git, so no project `.gitignore` edit is ever needed. Any other
/// directory is left alone: a `*` ignore file there would hide the user's own files
/// from the extractor and from git.
pub(crate) fn ensure_index_dir(db_path: &Path) -> std::io::Result<()> {
    let Some(dir) = db_path.parent() else {
        return Ok(());
    };
    std::fs::create_dir_all(dir)?;
    if dir.file_name().is_none_or(|name| name != ".code-kb") {
        return Ok(());
    }
    let gitignore = dir.join(".gitignore");
    if !gitignore.exists() {
        std::fs::write(gitignore, "*\n")?;
    }
    Ok(())
}

fn parent_repository_db(root: &Path) -> Option<PathBuf> {
    let git_marker = root.join(".git");
    if !git_marker.is_file() {
        return None;
    }
    let git_content = std::fs::read_to_string(&git_marker).ok()?;
    let gitdir = git_content
        .lines()
        .find_map(|l| l.strip_prefix("gitdir:"))?
        .trim();
    let gitdir = Path::new(gitdir);
    let mut probe = if gitdir.is_absolute() {
        gitdir.to_path_buf()
    } else {
        root.join(gitdir)
    };
    while let Some(parent) = probe.parent() {
        if parent == probe {
            break;
        }
        if parent.join(".git").exists() {
            let db = parent.join(".code-kb").join("artifact.db");
            return db.exists().then_some(db);
        }
        probe = parent.to_path_buf();
    }
    None
}

fn copy_parent_index(workspace: &Workspace, db_path: &Path, parent_db: &Path) -> bool {
    let flushed = crate::db::open_read_write(parent_db)
        .map(|conn| crate::db::checkpoint_truncate(&conn).is_ok())
        .unwrap_or(false);
    if !flushed {
        return false;
    }
    if ensure_index_dir(db_path).is_err() || std::fs::copy(parent_db, db_path).is_err() {
        return false;
    }
    info!(from = %parent_db.display(), to = %db_path.display(), "Worktree fast-path: copied parent database, reconciling");
    let reconciled = crate::db::retarget_artifact_root(db_path, &workspace.canonical_root)
        .and_then(|_| crate::db::ensure_fts_index_path(db_path))
        .is_ok()
        && crate::db::open_read_only(db_path)
            .ok()
            .and_then(|conn| reconcile_offline_edits(workspace, db_path, &conn).ok())
            .is_some();
    if !reconciled {
        warn!(
            "Failed to retarget worktree database root; removing copied db and falling back to full scan"
        );
        let _ = std::fs::remove_file(db_path);
    }
    reconciled
}

pub fn reconcile_offline_edits(
    workspace: &Workspace,
    db_path: &Path,
    conn: &Connection,
) -> Result<ReconcileReport, SyncError> {
    match reconcile_offline_edits_inner(workspace, db_path, conn) {
        Err(error @ SyncError::ReconciliationIncomplete { .. }) => Err(error),
        Err(error) => Err(SyncError::ReconciliationFailed {
            root: workspace.canonical_root.display().to_string(),
            cause: error.to_string(),
            remedy: scan_remedy(&workspace.canonical_root),
        }),
        Ok(report) => Ok(report),
    }
}

fn reconcile_offline_edits_inner(
    workspace: &Workspace,
    db_path: &Path,
    conn: &Connection,
) -> Result<ReconcileReport, SyncError> {
    let stored_root: Option<String> = conn
        .query_row(
            "SELECT value FROM artifact_metadata WHERE key = 'root_path'",
            [],
            |r| r.get(0),
        )
        .ok();
    if let Some(r) = stored_root
        && !crate::workspace::paths_equal(Path::new(&r), &workspace.canonical_root)
    {
        crate::db::retarget_artifact_root(db_path, &workspace.canonical_root)?;
    }

    let mut report = ReconcileReport::default();

    let temp_conn = Connection::open_in_memory().map_err(SyncError::Db)?;
    temp_conn
        .execute(
            "CREATE TABLE _seen (path TEXT COLLATE NOCASE PRIMARY KEY)",
            [],
        )
        .map_err(SyncError::Db)?;

    let mut insert_seen_stmt = temp_conn
        .prepare("INSERT OR IGNORE INTO _seen (path) VALUES (?1)")
        .map_err(SyncError::Db)?;

    let mut check_file_stmt = conn
        .prepare("SELECT content_bytes, content_hash FROM files WHERE path = ?1")
        .map_err(SyncError::Db)?;
    let mut skipped_stmt = if crate::queries::has_table(conn, "skipped_files") {
        Some(
            conn.prepare(
                "SELECT 1 FROM skipped_files WHERE path = ?1 AND content_bytes = ?2 AND mtime_ns = ?3",
            )
            .map_err(SyncError::Db)?,
        )
    } else {
        None
    };

    let index_path = dunce::canonicalize(db_path).unwrap_or_else(|_| db_path.to_path_buf());
    let mut walker = ignore::WalkBuilder::new(&workspace.canonical_root);
    walker
        .standard_filters(true)
        .hidden(false)
        .add_custom_ignore_filename(".julieignore")
        .add_custom_ignore_filename(".code-kb-ignore")
        .add_custom_ignore_filename(".codekbignore")
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !crate::workspace::is_hard_excluded(&name)
        });
    let walker = walker.build();

    temp_conn
        .execute("BEGIN TRANSACTION", [])
        .map_err(SyncError::Db)?;

    let mut unreadable_prefixes: Vec<String> = Vec::new();
    let mut unreadable_root = false;
    let mut failures = ReconcileFailures::default();

    for result in walker {
        let entry = match result {
            Ok(e) => e,
            Err(e) => {
                if let Some(path) = crate::workspace::permission_denied_path(&e) {
                    let mut root_denied = false;
                    retain_unreadable_path(
                        path,
                        &workspace.canonical_root,
                        &mut unreadable_prefixes,
                        &mut root_denied,
                    );
                    if !root_denied {
                        warn!("Skipping unreadable directory '{}': {e}", path.display());
                        continue;
                    }
                }
                warn!("Reconciliation walker encountered error: {e}");
                failures.record(format!("Workspace traversal failed: {e}"));
                if let Some(path) = crate::workspace::walk_error_path(&e) {
                    retain_unreadable_path(
                        path,
                        &workspace.canonical_root,
                        &mut unreadable_prefixes,
                        &mut unreadable_root,
                    );
                } else {
                    unreadable_root = true;
                }
                continue;
            }
        };

        let file_type = match entry.file_type() {
            Some(file_type) => file_type,
            None => {
                let path = entry.path();
                failures.record(format!(
                    "Failed to determine file type for '{}'",
                    path.display()
                ));
                retain_unreadable_path(
                    path,
                    &workspace.canonical_root,
                    &mut unreadable_prefixes,
                    &mut unreadable_root,
                );
                continue;
            }
        };

        if file_type.is_file() {
            let path = entry.path();
            let norm_path = dunce::simplified(path);
            if is_index_file(norm_path, &index_path) {
                continue;
            }
            if let Some(rel) =
                crate::workspace::strip_prefix_lossy(norm_path, &workspace.canonical_root)
            {
                let rel_str = crate::workspace::to_forward_slash(rel);
                if crate::workspace::is_hard_excluded(&rel_str) {
                    continue;
                }
                let meta = match entry.metadata() {
                    Ok(m) => m,
                    Err(e) => {
                        warn!("Failed to read metadata for '{}': {e}", path.display());
                        failures.record(format!(
                            "Failed to read metadata for '{}': {e}",
                            path.display()
                        ));
                        insert_seen_stmt
                            .execute([&rel_str])
                            .map_err(SyncError::Db)?;
                        continue;
                    }
                };
                let bytes = meta.len() as i64;

                insert_seen_stmt
                    .execute([&rel_str])
                    .map_err(SyncError::Db)?;

                let mut rows = check_file_stmt.query([&rel_str]).map_err(SyncError::Db)?;

                if let Some(row) = rows.next().map_err(SyncError::Db)? {
                    let indexed_bytes: i64 = row.get(0).map_err(SyncError::Db)?;
                    let stored_hash: String = row.get(1).map_err(SyncError::Db)?;

                    let is_modified = if indexed_bytes != bytes {
                        true
                    } else {
                        match std::fs::read(path) {
                            Ok(content) => !compute_content_hash_matches(&content, &stored_hash),
                            Err(e) => {
                                warn!(
                                    "Failed to read '{}' for hash verification: {e}",
                                    path.display()
                                );
                                failures.record(format!(
                                    "Failed to read '{}' for hash verification: {e}",
                                    path.display()
                                ));
                                false
                            }
                        }
                    };

                    if is_modified {
                        report.modified.push(rel_str);
                    }
                } else if !skipped_before(skipped_stmt.as_mut(), &rel_str, bytes, mtime_ns(&meta))?
                {
                    report.added.push(rel_str);
                }
            }
        }
    }

    temp_conn.execute("COMMIT", []).map_err(SyncError::Db)?;

    let mut files_stmt = conn
        .prepare("SELECT path FROM files")
        .map_err(SyncError::Db)?;

    let mut exists_seen_stmt = temp_conn
        .prepare("SELECT 1 FROM _seen WHERE path = ?1")
        .map_err(SyncError::Db)?;

    let mut file_rows = files_stmt.query([]).map_err(SyncError::Db)?;
    if !unreadable_root {
        while let Some(row) = file_rows.next().map_err(SyncError::Db)? {
            let indexed_path: String = row.get(0).map_err(SyncError::Db)?;

            let in_unreadable_prefix = unreadable_prefixes.iter().any(|prefix| {
                indexed_path == *prefix || indexed_path.starts_with(&format!("{prefix}/"))
            });
            if in_unreadable_prefix {
                continue;
            }

            let mut seen_rows = exists_seen_stmt
                .query([&indexed_path])
                .map_err(SyncError::Db)?;
            if seen_rows.next().map_err(SyncError::Db)?.is_none() {
                report.deleted.push(indexed_path);
            }
        }
    }

    drop(file_rows);
    drop(files_stmt);
    drop(check_file_stmt);
    drop(skipped_stmt);
    drop(exists_seen_stmt);
    drop(insert_seen_stmt);
    drop(temp_conn);

    let total_changes = report.added.len() + report.modified.len() + report.deleted.len();
    if total_changes > 0 {
        info!(
            "Cold start reconciliation detected {} changes (+{}, ~{}, -{})",
            total_changes,
            report.added.len(),
            report.modified.len(),
            report.deleted.len()
        );

        let changed_paths = report.added.iter().chain(&report.modified);
        let changed_headers = changed_paths.clone().any(|path| is_header_path(path));
        if total_changes > 50 || changed_headers {
            match scan_workspace(workspace, db_path, false) {
                Ok(()) => {
                    if let Err(e) = remember_skipped_files(workspace, db_path, conn, changed_paths)
                    {
                        failures.record(format!("Failed to update skipped-file records: {e}"));
                    }
                }
                Err(e) => failures.record(format!("Bulk reconciliation scan failed: {e}")),
            }
        } else {
            let mut updated: Vec<&String> = Vec::new();
            for added in &report.added {
                match update_file(workspace, db_path, added) {
                    Ok(()) => updated.push(added),
                    Err(e) => {
                        warn!("Failed to index added file '{}': {e}", added);
                        failures.record(format!("Failed to index added file '{added}': {e}"));
                    }
                }
            }
            for modified in &report.modified {
                match update_file(workspace, db_path, modified) {
                    Ok(()) => updated.push(modified),
                    Err(e) => {
                        warn!("Failed to index modified file '{}': {e}", modified);
                        failures.record(format!("Failed to index modified file '{modified}': {e}"));
                    }
                }
            }
            for deleted in &report.deleted {
                if let Err(e) = delete_file(workspace, db_path, deleted) {
                    warn!("Failed to remove deleted file '{}': {e}", deleted);
                    failures.record(format!("Failed to remove deleted file '{deleted}': {e}"));
                }
            }
            if let Err(e) = remember_skipped_files(workspace, db_path, conn, updated.into_iter()) {
                failures.record(format!("Failed to update skipped-file records: {e}"));
            }
        }
    }

    if failures.count == 0 {
        Ok(report)
    } else {
        Err(SyncError::ReconciliationIncomplete {
            root: workspace.canonical_root.display().to_string(),
            failure_count: failures.count,
            details: failures.summary(),
            remedy: scan_remedy(&workspace.canonical_root),
        })
    }
}

/// A file the extractor reports as unsupported keeps no `files` row, so every reconcile
/// would send it to the extractor again. `skipped_files` remembers such a file by path,
/// size, and mtime until it changes.
const SKIPPED_FILES_DDL: &str = "CREATE TABLE IF NOT EXISTS skipped_files (
    path TEXT PRIMARY KEY, content_bytes INTEGER NOT NULL, mtime_ns INTEGER NOT NULL)";

fn mtime_ns(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i64)
}

fn skipped_before(
    stmt: Option<&mut rusqlite::Statement<'_>>,
    path: &str,
    bytes: i64,
    mtime: i64,
) -> Result<bool, SyncError> {
    let Some(stmt) = stmt else {
        return Ok(false);
    };
    stmt.exists(rusqlite::params![path, bytes, mtime])
        .map_err(SyncError::Db)
}

fn remember_skipped_files<'a>(
    workspace: &Workspace,
    db_path: &Path,
    conn: &Connection,
    paths: impl Iterator<Item = &'a String>,
) -> Result<(), SyncError> {
    let mut indexed = conn
        .prepare("SELECT 1 FROM files WHERE path = ?1")
        .map_err(SyncError::Db)?;
    let mut writer: Option<Connection> = None;
    for path in paths {
        if indexed.exists([path]).map_err(SyncError::Db)? {
            continue;
        }
        let Ok(meta) = std::fs::metadata(workspace.canonical_root.join(path)) else {
            continue;
        };
        if writer.is_none() {
            let conn = crate::db::open_read_write(db_path)?;
            conn.execute_batch(SKIPPED_FILES_DDL)
                .map_err(SyncError::Db)?;
            writer = Some(conn);
        }
        writer
            .as_ref()
            .expect("opened above")
            .execute(
                "INSERT OR REPLACE INTO skipped_files (path, content_bytes, mtime_ns) VALUES (?1, ?2, ?3)",
                rusqlite::params![path, meta.len() as i64, mtime_ns(&meta)],
            )
            .map_err(SyncError::Db)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn pinned_version_matches_the_pins_file() {
        let pins = include_str!("../../../scripts/julie-pins.json");
        let pins: serde_json::Value = serde_json::from_str(pins).unwrap();
        assert_eq!(pins["version"], super::PINNED_JULIE_VERSION);
    }

    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_unix_scan_remedy_quotes_a_root_with_a_space_for_sh() {
        let remedy = scan_remedy(Path::new("/home/me/My Projects/app"));

        assert!(remedy.starts_with("Run `"), "{remedy}");
        assert!(
            remedy.ends_with(" scan --root '/home/me/My Projects/app'` to rebuild the index."),
            "{remedy}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_windows_scan_remedy_names_a_powershell_and_a_git_bash_command() {
        let remedy = scan_remedy(Path::new(r"C:\Users\me\My Projects\app"));

        assert!(remedy.starts_with("Run `& '"), "{remedy}");
        assert!(
            remedy.contains(r" scan --root 'C:\Users\me\My Projects\app'` in PowerShell or `'"),
            "{remedy}"
        );
        assert!(
            remedy.ends_with(
                r" scan --root 'C:\Users\me\My Projects\app'` in Git Bash to rebuild the index."
            ),
            "{remedy}"
        );
    }

    #[test]
    fn the_unix_remedy_text_runs_one_sh_command() {
        assert_eq!(
            scan_remedy_text("/opt/code kb/code-kb", "/repo/app", false),
            "Run `'/opt/code kb/code-kb' scan --root /repo/app` to rebuild the index."
        );
    }

    #[test]
    fn the_windows_remedy_text_runs_the_binary_with_the_call_operator_in_powershell() {
        assert_eq!(
            scan_remedy_text(
                r"C:\Program Files\code-kb\code-kb.exe",
                r"C:\Users\me\it's %USERPROFILE% $HOME `n",
                true
            ),
            concat!(
                r"Run `& 'C:\Program Files\code-kb\code-kb.exe' scan --root ",
                r"'C:\Users\me\it''s %USERPROFILE% $HOME `n'` in PowerShell or ",
                r"`'C:\Program Files\code-kb\code-kb.exe' scan --root ",
                r"'C:\Users\me\it'\''s %USERPROFILE% $HOME `n'` in Git Bash to rebuild the index."
            )
        );
    }

    #[test]
    fn a_powershell_argument_is_single_quoted_with_every_single_quote_doubled() {
        assert_eq!(
            powershell_argument(r"C:\Users\me\app"),
            r"'C:\Users\me\app'"
        );
        assert_eq!(powershell_argument("code-kb"), "'code-kb'");
        assert_eq!(
            powershell_argument("C:\\a\\it's \u{2019}x\u{2018} $env:HOME `t"),
            "'C:\\a\\it''s \u{2019}\u{2019}x\u{2018}\u{2018} $env:HOME `t'"
        );
    }

    #[test]
    fn a_posix_argument_without_special_characters_stays_bare() {
        assert_eq!(
            posix_argument("/repo/src-1/app_v2.rs"),
            "/repo/src-1/app_v2.rs"
        );
        assert_eq!(posix_argument("/a/%x,y=z+@:"), "/a/%x,y=z+@:");
    }

    #[test]
    fn a_posix_argument_with_a_quote_a_backslash_or_an_expansion_is_quoted() {
        assert_eq!(posix_argument("/a/it's here"), r"'/a/it'\''s here'");
        assert_eq!(posix_argument("/a/$HOME"), "'/a/$HOME'");
        assert_eq!(posix_argument(r"/a/b\c"), r"'/a/b\c'");
        assert_eq!(posix_argument(r"C:\Users\me\app"), r"'C:\Users\me\app'");
        assert_eq!(posix_argument("/a/`id`"), "'/a/`id`'");
        assert_eq!(posix_argument(""), "''");
    }

    #[test]
    fn a_long_failure_detail_ends_at_a_whole_word() {
        let path = format!("/{}/locked", "segment".repeat(35));
        let detail =
            format!("Workspace traversal failed: {path}: IO error for operation on {path}: denied");

        let bounded = bounded_detail(&detail, 512);

        assert!(bounded.chars().count() <= 512, "{bounded}");
        assert_eq!(
            bounded,
            format!("Workspace traversal failed: {path}: IO error for operation on …")
        );
        assert_eq!(bounded_detail("short detail", 512), "short detail");
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_executable_also_searches_the_tools_above_its_target() {
        let temp = crate::safe_tempdir();
        let checkout = temp.path().join("checkout");
        let release = checkout.join("target").join("release");
        std::fs::create_dir_all(&release).unwrap();
        std::fs::write(release.join("code-kb"), "").unwrap();
        let link_dir = temp.path().join("home").join(".code-kb").join("bin");
        std::fs::create_dir_all(&link_dir).unwrap();
        std::os::unix::fs::symlink(release.join("code-kb"), link_dir.join("code-kb")).unwrap();

        let candidates = exe_dir_candidates(&link_dir.join("code-kb"), "julie-extract");

        let tools = checkout
            .canonicalize()
            .unwrap()
            .join(".tools")
            .join("julie-extract");
        assert!(candidates.contains(&tools), "{candidates:?}");
        assert_eq!(candidates[0], link_dir.join("julie-extract"));
    }

    #[test]
    fn test_find_julie_extract_binary() {
        let path = find_julie_extract_binary()
            .expect("julie-extract binary must be present for tests (see scripts/julie-pins.json)");
        assert!(path.exists(), "Discovered path must exist: {:?}", path);
    }

    #[test]
    fn ensure_index_dir_writes_self_ignoring_gitignore() {
        let temp = crate::safe_tempdir();
        let db_path = temp.path().join(".code-kb").join("artifact.db");
        ensure_index_dir(&db_path).unwrap();
        let gitignore = db_path.parent().unwrap().join(".gitignore");
        assert_eq!(std::fs::read_to_string(&gitignore).unwrap(), "*\n");
        std::fs::write(&gitignore, "custom\n").unwrap();
        ensure_index_dir(&db_path).unwrap();
        assert_eq!(std::fs::read_to_string(&gitignore).unwrap(), "custom\n");
    }

    #[test]
    fn ensure_index_dir_leaves_non_code_kb_directories_alone() {
        let temp = crate::safe_tempdir();
        let db_path = temp.path().join("test.db");
        ensure_index_dir(&db_path).unwrap();
        assert!(!temp.path().join(".gitignore").exists());
    }

    #[test]
    fn an_index_the_extractor_cannot_use_stays_on_disk_while_it_is_rebuilt() {
        crate::find_julie_extract_binary().expect("julie-extract binary must be present for tests");
        let temp = crate::safe_tempdir();
        let root = temp.path().to_path_buf();
        std::fs::create_dir_all(root.join("src")).unwrap();
        for index in 0..200 {
            std::fs::write(
                root.join(format!("src/m{index}.rs")),
                format!("pub fn f{index}() {{}}\n"),
            )
            .unwrap();
        }
        let db_path = root.join(".code-kb").join("artifact.db");
        std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        rusqlite::Connection::open(&db_path)
            .unwrap()
            .execute_batch("CREATE TABLE files (path TEXT);")
            .unwrap();
        let workspace = Workspace::new(root.clone());
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let watcher = {
            let (db_path, done) = (db_path.clone(), std::sync::Arc::clone(&done));
            std::thread::spawn(move || {
                let mut missing = 0;
                while !done.load(std::sync::atomic::Ordering::Acquire) {
                    missing += usize::from(!db_path.exists());
                }
                missing
            })
        };

        let scanned = scan_workspace(&workspace, &db_path, false);
        done.store(true, std::sync::atomic::Ordering::Release);

        scanned.unwrap();
        assert_eq!(watcher.join().unwrap(), 0);
        let conn = crate::db::open_read_only(&db_path).unwrap();
        let files: i64 = conn
            .query_row("SELECT COUNT(*) FROM files", [], |row| row.get(0))
            .unwrap();
        assert_eq!(files, 200);
        let leftovers = std::fs::read_dir(db_path.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains(".rescan-"))
            .count();
        assert_eq!(leftovers, 0);
    }

    fn sorted_names_in(conn: &rusqlite::Connection, sql: &str) -> Vec<String> {
        conn.prepare(sql)
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn a_forced_scan_writes_without_the_search_triggers_and_restores_them() {
        const TRIGGERS: &str = "SELECT name FROM sqlite_master
             WHERE type = 'trigger' AND name LIKE 'symbols\\_%' ESCAPE '\\' ORDER BY name";
        const FOUND: &str = "SELECT s.name FROM symbols_fts f JOIN symbols s ON s.rowid = f.rowid
             WHERE symbols_fts MATCH 'first OR second' ORDER BY s.name";
        crate::find_julie_extract_binary().expect("julie-extract binary must be present for tests");
        let temp = crate::safe_tempdir();
        let root = temp.path().to_path_buf();
        std::fs::write(root.join("lib.rs"), "pub fn first() {}\n").unwrap();
        let db_path = root.join(".code-kb").join("artifact.db");
        let workspace = Workspace::new(root.clone());
        scan_workspace(&workspace, &db_path, false).unwrap();
        let conn = crate::db::open_read_write(&db_path).unwrap();
        let triggers = sorted_names_in(&conn, TRIGGERS);
        conn.execute_batch(
            "CREATE TABLE trigger_runs (name TEXT);
             DROP TRIGGER symbols_ai;
             CREATE TRIGGER symbols_ai AFTER INSERT ON symbols BEGIN
                 INSERT INTO trigger_runs VALUES (new.name);
             END;",
        )
        .unwrap();
        std::fs::write(root.join("lib.rs"), "pub fn second() {}\n").unwrap();

        scan_workspace(&workspace, &db_path, true).unwrap();

        assert_eq!(
            sorted_names_in(&conn, "SELECT name FROM trigger_runs"),
            Vec::<String>::new()
        );
        assert_eq!(sorted_names_in(&conn, TRIGGERS), triggers);
        assert_eq!(sorted_names_in(&conn, FOUND), ["second"]);
    }

    #[test]
    fn a_failed_forced_scan_keeps_the_search_index_ready() {
        crate::find_julie_extract_binary().expect("julie-extract binary must be present for tests");
        let temp = crate::safe_tempdir();
        let root = temp.path().join("project");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("lib.rs"), "pub fn first() {}\n").unwrap();
        let db_path = temp.path().join("artifact.db");
        let workspace = Workspace::new(root.clone());
        scan_workspace(&workspace, &db_path, false).unwrap();
        std::fs::remove_dir_all(&root).unwrap();

        assert!(scan_workspace(&workspace, &db_path, true).is_err());

        let conn = crate::db::open_read_only(&db_path).unwrap();
        assert!(crate::db::fts_index_is_ready(&conn));
    }

    #[test]
    fn reconcile_never_indexes_an_index_file_inside_the_root() {
        let temp = tempfile::tempdir().unwrap();
        let db_path = temp.path().join("index.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE files (
                file_id TEXT PRIMARY KEY,
                path TEXT NOT NULL,
                language TEXT,
                content_hash TEXT,
                content_bytes INTEGER,
                line_count INTEGER,
                indexed_at TEXT
            );
            PRAGMA journal_mode = WAL;",
        )
        .unwrap();
        std::fs::write(temp.path().join("index.db-journal"), "").unwrap();

        let report =
            reconcile_offline_edits(&Workspace::new(temp.path().to_path_buf()), &db_path, &conn)
                .unwrap();

        assert!(report.added.is_empty(), "{:?}", report.added);
    }

    #[test]
    fn test_reconcile_offline_edits_drive_case_mismatch() {
        let temp = crate::safe_tempdir();
        let db_path = temp.path().join("test.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE files (
                file_id TEXT PRIMARY KEY,
                path TEXT NOT NULL,
                language TEXT,
                content_hash TEXT,
                content_bytes INTEGER,
                line_count INTEGER,
                indexed_at TEXT
            );
            CREATE TABLE symbols (
                symbol_id TEXT PRIMARY KEY,
                file_id TEXT,
                path TEXT NOT NULL
            );",
        )
        .unwrap();

        // Create a real file on disk
        let src_dir = temp.path().join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        let file_path = src_dir.join("main.rs");
        let content = "fn main() {}\n";
        std::fs::write(&file_path, content).unwrap();

        let hash = sha2::Sha256::digest(content.as_bytes());
        let hash_hex = hex::encode(hash);

        conn.execute(
            "INSERT INTO files VALUES ('f1', 'src/main.rs', 'rust', ?1, ?2, 1, '2026-09-14T00:00:00Z')",
            rusqlite::params![hash_hex, content.len() as i64],
        )
        .unwrap();

        #[allow(unused_mut)]
        let mut ws = Workspace::new(temp.path().to_path_buf());
        #[cfg(windows)]
        {
            let root_str = ws.canonical_root.to_string_lossy().to_string();
            if let Some(first_char) = root_str.chars().next() {
                let flipped = if first_char.is_ascii_uppercase() {
                    first_char.to_ascii_lowercase()
                } else {
                    first_char.to_ascii_uppercase()
                };
                let altered_root = format!("{}{}", flipped, &root_str[1..]);
                ws.canonical_root = PathBuf::from(altered_root);
            }
        }

        let report = reconcile_offline_edits(&ws, &db_path, &conn).unwrap();
        assert!(
            report.deleted.is_empty(),
            "Files should not be marked deleted due to drive casing difference: {:?}",
            report.deleted
        );
    }
}
