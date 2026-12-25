pub use rusqlite::Connection;
use rusqlite::{OpenFlags, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("Failed to open SQLite database at '{0}': {1}")]
    OpenFailed(String, rusqlite::Error),
    #[error("Failed to configure connection pragmas: {0}")]
    PragmaFailed(rusqlite::Error),
    #[error("Database file does not exist: {0}")]
    NotFound(String),
    #[error("FTS index migration failed: {0}")]
    FtsMigration(rusqlite::Error),
    #[error("Database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

/// A read transaction on `conn`, so every query of one answer reads the same index state: the
/// watcher can refresh a file between two queries, and a row that one query found would be gone
/// in the next. `None` when `conn` is already in a transaction, whose snapshot then holds.
pub fn read_snapshot(conn: &Connection) -> rusqlite::Result<Option<rusqlite::Transaction<'_>>> {
    if !conn.is_autocommit() {
        return Ok(None);
    }
    let snapshot = conn.unchecked_transaction()?;
    // A deferred transaction takes its snapshot at its first read of a table, and a first query
    // over JSON alone reads none.
    snapshot.query_row("SELECT COUNT(*) FROM sqlite_schema", [], |row| {
        row.get::<_, i64>(0)
    })?;
    Ok(Some(snapshot))
}

/// Opens a read-only SQLite connection configured for low-overhead WAL reads.
pub fn open_read_only(path: &Path) -> Result<Connection, DbError> {
    if !path.exists() {
        return Err(DbError::NotFound(path.display().to_string()));
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags)
        .map_err(|e| DbError::OpenFailed(path.display().to_string(), e))?;

    #[cfg(windows)]
    conn.execute_batch(
        "PRAGMA busy_timeout = 5000;
         PRAGMA query_only = ON;
         PRAGMA cache_size = -4000;
         PRAGMA mmap_size = 0;",
    )
    .map_err(DbError::PragmaFailed)?;

    #[cfg(not(windows))]
    conn.execute_batch(
        "PRAGMA busy_timeout = 5000;
         PRAGMA query_only = ON;
         PRAGMA cache_size = -4000;
         PRAGMA mmap_size = 268435456;",
    )
    .map_err(DbError::PragmaFailed)?;

    Ok(conn)
}

/// True when the file at `path` exists but SQLite cannot read it as a database: a non-empty file
/// without the SQLite header, or one that SQLite reports as not a database or corrupt. An empty
/// file is an empty database to SQLite, and a missing or busy file is not flagged.
pub fn is_unreadable_database(path: &Path) -> bool {
    use std::io::Read;
    let mut header = Vec::with_capacity(SQLITE_HEADER.len());
    let read = std::fs::File::open(path).and_then(|file| {
        file.take(SQLITE_HEADER.len() as u64)
            .read_to_end(&mut header)
    });
    match read {
        Err(_) | Ok(0) => return false,
        Ok(_) if header != SQLITE_HEADER => return true,
        Ok(_) => {}
    }
    let error = match open_read_only(path) {
        Ok(conn) => match conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(())) {
            Ok(()) => return false,
            Err(e) => e,
        },
        Err(DbError::OpenFailed(_, e) | DbError::PragmaFailed(e) | DbError::Sqlite(e)) => e,
        Err(_) => return false,
    };
    matches!(
        error.sqlite_error_code(),
        Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt)
    )
}

const SQLITE_HEADER: &[u8] = b"SQLite format 3\0";

/// Safely flushes all committed transactions from the WAL file into the main database file
/// and truncates the WAL to zero bytes. Returns an error if the database is busy and unable to truncate.
pub fn checkpoint_truncate(conn: &Connection) -> Result<(), DbError> {
    let busy: i32 = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE);", [], |r| r.get(0))
        .map_err(DbError::PragmaFailed)?;
    if busy != 0 {
        return Err(DbError::PragmaFailed(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some("wal_checkpoint(TRUNCATE) failed: database busy".to_string()),
        )));
    }
    Ok(())
}

/// Opens a read-write SQLite connection (used when creating fresh or test databases).
pub fn open_read_write(path: &Path) -> Result<Connection, DbError> {
    let conn =
        Connection::open(path).map_err(|e| DbError::OpenFailed(path.display().to_string(), e))?;

    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA busy_timeout = 5000;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;",
    )
    .map_err(DbError::PragmaFailed)?;

    Ok(conn)
}

/// SQL predicate that is true for a symbols row that is a local variable or a parameter:
/// a `variable` declared inside a function, method, or constructor, directly or through
/// enclosing variables such as closures.
pub fn local_variable_predicate(alias: &str) -> String {
    format!(
        "({alias}.kind = 'variable' AND EXISTS (
            WITH RECURSIVE ancestor(symbol_id, kind, parent_symbol_id) AS (
                SELECT p.symbol_id, p.kind, p.parent_symbol_id FROM symbols p
                WHERE p.symbol_id = {alias}.parent_symbol_id
                UNION
                SELECT p.symbol_id, p.kind, p.parent_symbol_id FROM symbols p
                JOIN ancestor a ON p.symbol_id = a.parent_symbol_id
                WHERE a.kind = 'variable'
            )
            SELECT 1 FROM ancestor WHERE kind IN ('function', 'method', 'constructor')))"
    )
}

/// Identifies the rule the FTS content was built under. A stored marker that differs from this
/// value means the index predates the rule and must be repopulated once.
const FTS_RULE: &str = "exclude-locals-v2+names-trigram-v1";

struct FtsBuildPragmaGuard<'a> {
    conn: &'a Connection,
    active: std::cell::Cell<bool>,
}

impl<'a> FtsBuildPragmaGuard<'a> {
    fn new(conn: &'a Connection) -> Self {
        Self {
            conn,
            active: std::cell::Cell::new(false),
        }
    }

    fn enable_index_build(&self) {
        self.active.set(true);
        let _ = self
            .conn
            .execute_batch("PRAGMA temp_store = MEMORY; PRAGMA threads = 4;");
    }

    fn enable_bulk_cache(&self) {
        self.active.set(true);
        let _ = self.conn.execute_batch(
            "PRAGMA cache_size = -32768;
             PRAGMA temp_store = MEMORY;
             PRAGMA threads = 4;",
        );
    }
}

impl Drop for FtsBuildPragmaGuard<'_> {
    fn drop(&mut self) {
        if self.active.get() {
            let _ = self.conn.execute_batch(
                "DROP TABLE IF EXISTS temp._code_kb_local_rowids;
                 PRAGMA cache_size = -2000;
                 PRAGMA temp_store = DEFAULT;
                 PRAGMA threads = 0;",
            );
        }
    }
}

fn stored_fts_rule(conn: &Connection) -> Option<String> {
    conn.query_row(
        "SELECT value FROM artifact_metadata WHERE key = 'fts_rule'",
        [],
        |r| r.get(0),
    )
    .ok()
}

fn fts_content_is_missing(conn: &Connection, table: &str) -> bool {
    let table_exists = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
            [table],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if !table_exists {
        return true;
    }
    let has_symbols = conn
        .query_row("SELECT 1 FROM symbols LIMIT 1", [], |_| Ok(true))
        .unwrap_or(false);
    if !has_symbols {
        return false;
    }
    !conn
        .query_row(
            &format!("SELECT 1 FROM {table}_docsize LIMIT 1"),
            [],
            |_| Ok(true),
        )
        .unwrap_or(false)
}

pub(crate) fn fts_index_is_ready(conn: &Connection) -> bool {
    stored_fts_rule(conn).as_deref() == Some(FTS_RULE)
        && !fts_content_is_missing(conn, "symbols_fts")
        && !fts_content_is_missing(conn, "symbol_names_tri")
}

/// Marker present in the parent-indexed descendant FTS triggers so older databases upgrade their
/// triggers in place without repopulating the FTS tables.
const FTS_TRIGGER_MARKER: &str = "desc_var(";

fn fts_triggers_sql() -> String {
    let new_is_local = local_variable_predicate("new");
    let already_indexed = "EXISTS (SELECT 1 FROM symbols_fts_docsize d WHERE d.id = old.rowid)";
    let name_already_indexed =
        "EXISTS (SELECT 1 FROM symbol_names_tri_docsize d WHERE d.id = old.rowid)";
    let insert_descendants = format!(
        "WITH RECURSIVE desc_var(symbol_id, rowid, name, signature, doc_comment) AS (
             SELECT c.symbol_id, c.rowid, c.name, c.signature, c.doc_comment
             FROM symbols c
             WHERE (new.kind IN ('function', 'method', 'constructor')
                    OR (new.kind = 'variable' AND {new_is_local}))
               AND c.parent_symbol_id = new.symbol_id
               AND c.kind = 'variable'
             UNION
             SELECT c.symbol_id, c.rowid, c.name, c.signature, c.doc_comment
             FROM desc_var dv
             JOIN symbols c ON c.parent_symbol_id = dv.symbol_id
             WHERE c.kind = 'variable'
         )
         SELECT rowid, name, signature, doc_comment FROM desc_var"
    );
    let update_descendants = format!(
        "WITH RECURSIVE desc_var(symbol_id, rowid, name, signature, doc_comment) AS (
             SELECT c.symbol_id, c.rowid, c.name, c.signature, c.doc_comment
             FROM symbols c
             WHERE (old.parent_symbol_id IS NOT new.parent_symbol_id OR old.kind IS NOT new.kind)
               AND (new.kind IN ('function', 'method', 'constructor')
                    OR (new.kind = 'variable' AND {new_is_local}))
               AND c.parent_symbol_id = new.symbol_id
               AND c.kind = 'variable'
             UNION
             SELECT c.symbol_id, c.rowid, c.name, c.signature, c.doc_comment
             FROM desc_var dv
             JOIN symbols c ON c.parent_symbol_id = dv.symbol_id
             WHERE c.kind = 'variable'
         )
         SELECT rowid, name, signature, doc_comment FROM desc_var"
    );

    format!(
        "DROP TRIGGER IF EXISTS symbols_ai;
        DROP TRIGGER IF EXISTS symbols_ad;
        DROP TRIGGER IF EXISTS symbols_au;

        CREATE TRIGGER symbols_ai AFTER INSERT ON symbols BEGIN
            INSERT INTO symbols_fts(rowid, name, signature, doc_comment)
            SELECT new.rowid, new.name, new.signature, new.doc_comment
            WHERE NOT {new_is_local};
            INSERT INTO symbol_names_tri(rowid, name)
            SELECT new.rowid, new.name
            WHERE NOT {new_is_local};
            INSERT INTO symbols_fts(symbols_fts, rowid, name, signature, doc_comment)
            SELECT 'delete', d.rowid, d.name, d.signature, d.doc_comment
            FROM ({insert_descendants}) d
            WHERE EXISTS (SELECT 1 FROM symbols_fts_docsize ds WHERE ds.id = d.rowid);
            INSERT INTO symbol_names_tri(symbol_names_tri, rowid, name)
            SELECT 'delete', d.rowid, d.name
            FROM ({insert_descendants}) d
            WHERE EXISTS (SELECT 1 FROM symbol_names_tri_docsize ds WHERE ds.id = d.rowid);
        END;

        CREATE TRIGGER symbols_ad AFTER DELETE ON symbols BEGIN
            INSERT INTO symbols_fts(symbols_fts, rowid, name, signature, doc_comment)
            SELECT 'delete', old.rowid, old.name, old.signature, old.doc_comment
            WHERE {already_indexed};
            INSERT INTO symbol_names_tri(symbol_names_tri, rowid, name)
            SELECT 'delete', old.rowid, old.name
            WHERE {name_already_indexed};
        END;

        CREATE TRIGGER symbols_au AFTER UPDATE ON symbols BEGIN
            INSERT INTO symbols_fts(symbols_fts, rowid, name, signature, doc_comment)
            SELECT 'delete', old.rowid, old.name, old.signature, old.doc_comment
            WHERE {already_indexed};
            INSERT INTO symbol_names_tri(symbol_names_tri, rowid, name)
            SELECT 'delete', old.rowid, old.name
            WHERE {name_already_indexed};
            INSERT INTO symbols_fts(rowid, name, signature, doc_comment)
            SELECT new.rowid, new.name, new.signature, new.doc_comment
            WHERE NOT {new_is_local};
            INSERT INTO symbol_names_tri(rowid, name)
            SELECT new.rowid, new.name
            WHERE NOT {new_is_local};
            INSERT INTO symbols_fts(symbols_fts, rowid, name, signature, doc_comment)
            SELECT 'delete', d.rowid, d.name, d.signature, d.doc_comment
            FROM ({update_descendants}) d
            WHERE EXISTS (SELECT 1 FROM symbols_fts_docsize ds WHERE ds.id = d.rowid);
            INSERT INTO symbol_names_tri(symbol_names_tri, rowid, name)
            SELECT 'delete', d.rowid, d.name
            FROM ({update_descendants}) d
            WHERE EXISTS (SELECT 1 FROM symbol_names_tri_docsize ds WHERE ds.id = d.rowid);
        END;"
    )
}

fn fts_triggers_current(conn: &Connection) -> bool {
    let ai_sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type='trigger' AND name='symbols_ai'",
            [],
            |row| row.get(0),
        )
        .ok();
    ai_sql.is_some_and(|sql| sql.contains(FTS_TRIGGER_MARKER))
}

fn upgrade_fts_triggers_if_needed(conn: &Connection) -> rusqlite::Result<()> {
    if fts_triggers_current(conn) {
        return Ok(());
    }
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    if fts_triggers_current(&tx) {
        return Ok(());
    }
    tx.execute_batch(&fts_triggers_sql())?;
    tx.commit()
}

/// Ensures the `symbols_fts` (words) and `symbol_names_tri` (name trigrams) FTS5 virtual tables
/// and their synchronization triggers exist in the SQLite database, and that both hold every
/// symbol except locals and parameters. An index built under an earlier rule, or one left
/// without content or without one of the tables, is repopulated once inside a single
/// transaction; the rule marker is written last so an interrupted migration reruns.
/// The migration takes the write lock up front, so a second process waits for the busy
/// timeout instead of failing at once, and re-checks readiness under the lock so it never
/// repeats a migration another process just finished.
/// julie may write a local before its enclosing function, so the insert trigger also drops any
/// same-file variable that became local when its parent arrived.
pub fn ensure_fts_index(conn: &Connection) -> Result<(), rusqlite::Error> {
    let symbols_table_exists: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='symbols'",
            [],
            |_| Ok(true),
        )
        .unwrap_or(false);

    if !symbols_table_exists {
        return Ok(());
    }

    let pragma_guard = FtsBuildPragmaGuard::new(conn);
    if !fts_index_is_ready(conn) {
        pragma_guard.enable_index_build();
    }

    if conn.query_row(
        "SELECT count(*) = 2 FROM pragma_table_info('type_facts')
         WHERE name IN ('resolved_type', 'symbol_id')",
        [],
        |row| row.get::<_, bool>(0),
    )? {
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_type_facts_resolved_symbol
             ON type_facts(resolved_type, symbol_id);",
        )?;
    }

    if conn.query_row(
        "SELECT count(*) = 3 FROM pragma_table_info('pending_relationships')
         WHERE name IN ('target_terminal_name', 'path', 'start_line')",
        [],
        |row| row.get::<_, bool>(0),
    )? {
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_pending_name_site
             ON pending_relationships(target_terminal_name, path, start_line);",
        )?;
    }

    if conn.query_row(
        "SELECT count(*) = 3 FROM pragma_table_info('symbols')
         WHERE name IN ('path', 'name', 'kind')",
        [],
        |row| row.get::<_, bool>(0),
    )? {
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_symbols_import_path_name
             ON symbols(path, name) WHERE kind = 'import';",
        )?;
    }

    if conn.query_row(
        "SELECT count(*) = 2 FROM pragma_table_info('identifiers')
         WHERE name IN ('kind', 'metadata_json')",
        [],
        |row| row.get::<_, bool>(0),
    )? {
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_identifiers_member_receiver
             ON identifiers(json_extract(metadata_json, '$.receiver'))
             WHERE kind = 'member_access'
               AND json_valid(metadata_json)
               AND json_extract(metadata_json, '$.receiver') IS NOT NULL;",
        )?;
    }

    normalize_extractor_facts(conn)?;

    if fts_index_is_ready(conn) {
        upgrade_fts_triggers_if_needed(conn)?;
        return Ok(());
    }

    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    if fts_index_is_ready(&tx) {
        drop(tx);
        upgrade_fts_triggers_if_needed(conn)?;
        return Ok(());
    }

    // Use a temporary larger page cache and in-memory temp B-trees during the one-time FTS bulk
    // build; `pragma_guard` restores defaults on every exit path so retained memory stays low.
    pragma_guard.enable_bulk_cache();

    let triggers_sql = fts_triggers_sql();

    tx.execute_batch(&format!(
        "CREATE VIRTUAL TABLE IF NOT EXISTS symbols_fts USING fts5(
            name,
            signature,
            doc_comment,
            content='symbols',
            content_rowid='rowid',
            tokenize='porter unicode61'
        );

        CREATE VIRTUAL TABLE IF NOT EXISTS symbol_names_tri USING fts5(
            name,
            content='symbols',
            content_rowid='rowid',
            tokenize='trigram'
        );

        {triggers_sql}

        INSERT INTO symbols_fts(symbols_fts) VALUES('delete-all');
        INSERT INTO symbol_names_tri(symbol_names_tri) VALUES('delete-all');

        INSERT INTO symbols_fts(symbols_fts, rank) VALUES('automerge', 0);
        INSERT INTO symbol_names_tri(symbol_names_tri, rank) VALUES('automerge', 0);

        CREATE TEMP TABLE IF NOT EXISTS _code_kb_local_rowids(id INTEGER PRIMARY KEY);
        DELETE FROM _code_kb_local_rowids;
        WITH RECURSIVE lv(symbol_id, rowid) AS (
            SELECT s.symbol_id, s.rowid
            FROM symbols p
            CROSS JOIN symbols s ON s.parent_symbol_id = p.symbol_id
            WHERE p.kind IN ('function', 'method', 'constructor')
              AND s.kind = 'variable'
            UNION
            SELECT s.symbol_id, s.rowid
            FROM lv
            JOIN symbols s ON s.parent_symbol_id = lv.symbol_id
            WHERE s.kind = 'variable'
        )
        INSERT OR IGNORE INTO _code_kb_local_rowids(id)
        SELECT rowid FROM lv;

        INSERT INTO symbols_fts(rowid, name, signature, doc_comment)
        SELECT s.rowid, s.name, s.signature, s.doc_comment
        FROM symbols s
        WHERE s.rowid NOT IN (SELECT id FROM _code_kb_local_rowids);

        INSERT INTO symbol_names_tri(rowid, name)
        SELECT s.rowid, s.name
        FROM symbols s
        WHERE s.rowid NOT IN (SELECT id FROM _code_kb_local_rowids);

        DROP TABLE _code_kb_local_rowids;
        INSERT INTO symbols_fts(symbols_fts, rank) VALUES('automerge', 4);
        INSERT INTO symbol_names_tri(symbol_names_tri, rank) VALUES('automerge', 4);

        CREATE TABLE IF NOT EXISTS artifact_metadata (key TEXT PRIMARY KEY, value TEXT);"
    ))?;
    tx.execute(
        "INSERT INTO artifact_metadata (key, value) VALUES ('fts_rule', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [FTS_RULE],
    )?;
    tx.commit()?;
    drop(pragma_guard);

    Ok(())
}

/// The kinds of type an `impl` block can name.
const IMPL_OWNER_KINDS: &str = "'class', 'struct', 'enum', 'union', 'interface', 'type'";

/// julie leaves `parent_symbol_id` empty on a Rust method whose `impl` block is in another file
/// than its type, and names the type as `impl_type_name` in `metadata_json`. Links each such
/// method to the type with that name nearest to its file, so every query that reads the parent
/// sees the owner. Equally near types leave the method unlinked. julie also leaves it empty on
/// every Go method and names the type as `receiver_type`; Go declares that type in the method's
/// package, its folder, so the method links to the one type with that name in its folder. julie's
/// `ON DELETE SET NULL` clears a link when it rewrites the type's file, and the next call links
/// the method again.
pub fn link_impl_owners(conn: &Connection) -> rusqlite::Result<()> {
    let has_metadata: bool = conn.query_row(
        "SELECT count(*) = 1 FROM pragma_table_info('symbols') WHERE name = 'metadata_json'",
        [],
        |row| row.get(0),
    )?;
    if !has_metadata {
        return Ok(());
    }
    const UNLINKED: &str = "parent_symbol_id IS NULL
         AND metadata_json LIKE '%\"impl_parent_id_resolved\":false%'";
    conn.execute_batch(&format!(
        "CREATE INDEX IF NOT EXISTS idx_symbols_unlinked_impl ON symbols(symbol_id) WHERE {UNLINKED};"
    ))?;
    let unlinked: Vec<(String, String, String, String)> = conn
        .prepare(&format!(
            "SELECT symbol_id, path, language, json_extract(metadata_json, '$.impl_type_name')
             FROM symbols INDEXED BY idx_symbols_unlinked_impl
             WHERE {UNLINKED} AND json_valid(metadata_json)
               AND json_extract(metadata_json, '$.impl_type_name') IS NOT NULL"
        ))?
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut links = go_receiver_links(conn)?;
    if unlinked.is_empty() && links.is_empty() {
        return Ok(());
    }

    let mut owners = conn.prepare(&format!(
        "SELECT symbol_id, path FROM symbols
         WHERE name = ?1 AND language = ?2 AND kind IN ({IMPL_OWNER_KINDS})"
    ))?;
    for (method_id, method_path, language, type_name) in unlinked {
        let candidates: Vec<(String, String)> = owners
            .query_map([&type_name, &language], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        if let Some(owner_id) = nearest_owner(&method_path, &candidates) {
            links.push((owner_id.to_string(), method_id));
        }
    }
    if links.is_empty() {
        return Ok(());
    }

    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    {
        // The owner must still exist: julie checks every foreign key on its next write.
        let mut link = tx.prepare(
            "UPDATE symbols SET parent_symbol_id = ?1
             WHERE symbol_id = ?2 AND parent_symbol_id IS NULL
               AND EXISTS (SELECT 1 FROM symbols WHERE symbol_id = ?1)",
        )?;
        for (owner_id, method_id) in &links {
            link.execute([owner_id, method_id])?;
        }
    }
    tx.commit()
}

/// Normalizes extracted facts that need code-kb semantics: the names of anonymous classes and the
/// owners of methods declared away from their type.
pub(crate) fn normalize_extractor_facts(conn: &Connection) -> rusqlite::Result<()> {
    name_anonymous_classes(conn)?;
    link_impl_owners(conn)
}

/// julie names an anonymous class after its line (`anonymous_class_L12`), a name that no code
/// writes and that a line shift changes. Renames each one to the type it creates and the symbol
/// that creates it (`<anonymous Task in make>`), so every answer shows that name and the edit
/// check pairs its members across a line shift. Rows are renamed in source order, so a nested
/// anonymous class reads the new name of the one around it.
pub(crate) fn name_anonymous_classes(conn: &Connection) -> rusqlite::Result<()> {
    let has_metadata: bool = conn.query_row(
        "SELECT count(*) = 1 FROM pragma_table_info('symbols') WHERE name = 'metadata_json'",
        [],
        |row| row.get(0),
    )?;
    if !has_metadata {
        return Ok(());
    }
    let unnamed: Vec<(String, Option<String>, Option<String>)> = conn
        .prepare(
            "SELECT symbol_id, signature, parent_symbol_id FROM symbols
             WHERE name GLOB 'anonymous_class_L[0-9]*' AND kind = 'class'
               AND json_valid(metadata_json)
               AND json_extract(metadata_json, '$.type') = 'anonymous_class'
             ORDER BY path, start_line, start_column",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if unnamed.is_empty() {
        return Ok(());
    }
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    {
        let mut creator = tx.prepare("SELECT name FROM symbols WHERE symbol_id = ?1")?;
        let mut rename = tx.prepare("UPDATE symbols SET name = ?1 WHERE symbol_id = ?2")?;
        for (symbol_id, signature, parent) in unnamed {
            let creator = match parent {
                Some(parent) => creator
                    .query_row([parent], |row| row.get::<_, String>(0))
                    .optional()?,
                None => None,
            };
            let name = crate::models::anonymous_class_label(
                signature.as_deref().unwrap_or(""),
                creator.as_deref(),
            );
            rename.execute([name, symbol_id])?;
        }
    }
    tx.commit()
}

/// `(owner, method)` pairs for the Go methods with no parent whose receiver type is declared
/// once in the method's package: its folder, narrowed by the `package` clause when an external
/// test package shares the folder, and then by the method's own file.
fn go_receiver_links(conn: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    const UNLINKED: &str = "parent_symbol_id IS NULL AND language = 'go' AND kind = 'method'";
    conn.execute_batch(&format!(
        "CREATE INDEX IF NOT EXISTS idx_symbols_unlinked_go_method ON symbols(symbol_id) WHERE {UNLINKED};"
    ))?;
    let unlinked: Vec<(String, String, String)> = conn
        .prepare(&format!(
            "SELECT symbol_id, path, json_extract(metadata_json, '$.receiver_type')
             FROM symbols INDEXED BY idx_symbols_unlinked_go_method
             WHERE {UNLINKED} AND json_valid(metadata_json)
               AND json_extract(metadata_json, '$.receiver_type') IS NOT NULL"
        ))?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if unlinked.is_empty() {
        return Ok(Vec::new());
    }

    let mut owners = conn.prepare(&format!(
        "SELECT symbol_id, path FROM symbols
         WHERE name = ?1 AND language = 'go' AND kind IN ({IMPL_OWNER_KINDS})"
    ))?;
    let mut types: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let mut packages = GoPackages::new(conn)?;
    let mut links = Vec::new();
    for (method_id, method_path, receiver) in unlinked {
        let type_name = go_receiver_type_name(&receiver);
        if type_name.is_empty() {
            continue;
        }
        if !types.contains_key(type_name) {
            let candidates = owners
                .query_map([type_name], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            types.insert(type_name.to_string(), candidates);
        }
        let folder = parent_folder(&method_path);
        let mut in_folder: Vec<&(String, String)> = types[type_name]
            .iter()
            .filter(|(_, path)| parent_folder(path) == folder)
            .collect();
        if in_folder.len() > 1 {
            let package = packages.of(&method_path)?;
            let mut same_package = Vec::new();
            for candidate in in_folder {
                if packages.of(&candidate.1)? == package {
                    same_package.push(candidate);
                }
            }
            in_folder = same_package;
        }
        if in_folder.len() > 1 {
            in_folder.retain(|(_, path)| *path == method_path);
        }
        if let [(owner_id, _)] = in_folder.as_slice() {
            links.push((owner_id.clone(), method_id));
        }
    }
    Ok(links)
}

/// The `package` clause of each Go file, read once per file.
struct GoPackages<'c> {
    statement: rusqlite::Statement<'c>,
    names: HashMap<String, Option<String>>,
}

impl<'c> GoPackages<'c> {
    fn new(conn: &'c Connection) -> rusqlite::Result<Self> {
        let statement = conn.prepare(
            "SELECT name FROM symbols WHERE path = ?1 AND language = 'go' AND kind = 'module' LIMIT 1",
        )?;
        Ok(Self {
            statement,
            names: HashMap::new(),
        })
    }

    fn of(&mut self, path: &str) -> rusqlite::Result<Option<String>> {
        if let Some(name) = self.names.get(path) {
            return Ok(name.clone());
        }
        let name = self
            .statement
            .query_row([path], |row| row.get(0))
            .optional()?;
        self.names.insert(path.to_string(), name.clone());
        Ok(name)
    }
}

/// The type name of a Go receiver, without a pointer, parentheses, or type parameters:
/// `*List[T]` is `List`.
pub(crate) fn go_receiver_type_name(receiver: &str) -> &str {
    let bare =
        receiver.trim_matches(|c: char| c == '*' || c == '(' || c == ')' || c.is_whitespace());
    bare.split('[').next().unwrap_or(bare).trim()
}

pub(crate) fn parent_folder(path: &str) -> &str {
    path.rfind(['/', '\\']).map_or("", |end| &path[..end])
}

/// The candidate whose folder shares the most leading folders with `path`, unless two tie.
fn nearest_owner<'a>(path: &str, candidates: &'a [(String, String)]) -> Option<&'a str> {
    fn folders(path: &str) -> impl Iterator<Item = &str> {
        let mut segments: Vec<&str> = path.split(['/', '\\']).collect();
        segments.pop();
        segments.into_iter()
    }
    let mut best: Option<(&str, usize)> = None;
    let mut tied = false;
    for (id, candidate_path) in candidates {
        let score = folders(path)
            .zip(folders(candidate_path))
            .take_while(|(a, b)| a == b)
            .count();
        match best {
            Some((_, top)) if score < top => {}
            Some((_, top)) if score == top => tied = true,
            _ => {
                best = Some((id, score));
                tied = false;
            }
        }
    }
    best.filter(|_| !tied).map(|(id, _)| id)
}

/// Ensures the FTS5 index on `symbols` exists at the specified database file path. The
/// connection waits up to 60 s for another process's migration; a large index takes seconds.
pub fn ensure_fts_index_path(path: &Path) -> Result<(), DbError> {
    if !path.exists() {
        return Err(DbError::NotFound(path.display().to_string()));
    }
    let conn = open_read_write(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(60))
        .map_err(DbError::PragmaFailed)?;
    ensure_fts_index(&conn).map_err(DbError::FtsMigration)?;
    Ok(())
}

/// Drops the triggers that keep the search index in step with `symbols`, and the mark that the
/// search index is ready, so the next [`ensure_fts_index`] builds both again. A forced scan
/// writes every row while the other indexes of the artifact are absent; each trigger then reads
/// whole tables for one row, and a project of 40,000 symbols takes minutes.
pub(crate) fn suspend_fts_index_path(path: &Path) -> Result<(), DbError> {
    let conn = open_read_write(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(60))
        .map_err(DbError::PragmaFailed)?;
    if stored_fts_rule(&conn).is_none() {
        return Ok(());
    }
    let suspend = || {
        let tx =
            rusqlite::Transaction::new_unchecked(&conn, rusqlite::TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS symbols_ai;
             DROP TRIGGER IF EXISTS symbols_ad;
             DROP TRIGGER IF EXISTS symbols_au;
             DELETE FROM artifact_metadata WHERE key = 'fts_rule';",
        )?;
        tx.commit()
    };
    suspend().map_err(DbError::FtsMigration)
}

/// Runs [`link_impl_owners`] on the database file after an incremental write.
pub fn link_impl_owners_path(path: &Path) -> Result<(), DbError> {
    let conn = open_read_write(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(60))
        .map_err(DbError::PragmaFailed)?;
    link_impl_owners(&conn)?;
    Ok(())
}

/// Runs [`normalize_extractor_facts`] on the database file after an incremental write.
pub(crate) fn normalize_extractor_facts_path(path: &Path) -> Result<(), DbError> {
    let conn = open_read_write(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(60))
        .map_err(DbError::PragmaFailed)?;
    normalize_extractor_facts(&conn)?;
    Ok(())
}

/// Retargets the `root_path` key in `artifact_metadata` to a new workspace canonical root.
/// This is essential when cloning or copying an artifact database (e.g. into a git worktree),
/// ensuring `julie-extract update`, `delete`, and `scan` recognize the new root without root mismatch errors.
pub fn retarget_artifact_root(db_path: &Path, new_root: &Path) -> Result<(), DbError> {
    if !db_path.exists() {
        return Err(DbError::NotFound(db_path.display().to_string()));
    }
    let conn = open_read_write(db_path)?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS artifact_metadata (key TEXT PRIMARY KEY, value TEXT)",
        [],
    )?;

    let existing_root: Option<String> = conn
        .query_row(
            "SELECT value FROM artifact_metadata WHERE key = 'root_path'",
            [],
            |r| r.get(0),
        )
        .ok();

    let root_str = if existing_root
        .as_deref()
        .is_some_and(|ex| ex.starts_with(r"\\?\") || ex.starts_with(r"\\.\"))
        || (existing_root.is_none() && cfg!(windows))
    {
        std::fs::canonicalize(new_root)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| {
                let s = new_root.to_string_lossy();
                format!(r"\\?\{s}")
            })
    } else {
        new_root.to_string_lossy().to_string()
    };

    conn.execute(
        "INSERT INTO artifact_metadata (key, value) VALUES ('root_path', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![root_str],
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_owner_prefers_the_closest_folder_and_refuses_a_tie() {
        let owners = |paths: &[&str]| -> Vec<(String, String)> {
            paths
                .iter()
                .map(|path| (format!("id:{path}"), path.to_string()))
                .collect()
        };
        let near = owners(&["crates/a/src/runtime.rs", "crates/b/src/runtime.rs"]);
        assert_eq!(
            nearest_owner("crates/a/src/runtime/processing.rs", &near),
            Some("id:crates/a/src/runtime.rs")
        );
        let tied = owners(&["crates/a/src/x.rs", "crates/a/src/y.rs"]);
        assert_eq!(nearest_owner("crates/a/src/z/w.rs", &tied), None);
        assert_eq!(nearest_owner("crates/a/src/z/w.rs", &[]), None);
    }

    #[test]
    fn go_receiver_type_name_drops_the_pointer_and_type_parameters() {
        assert_eq!(go_receiver_type_name("*List[T]"), "List");
        assert_eq!(go_receiver_type_name("Pair[K, V]"), "Pair");
        assert_eq!(go_receiver_type_name("(*Command)"), "Command");
        assert_eq!(go_receiver_type_name("Name"), "Name");
    }

    #[test]
    fn link_impl_owners_ignores_unrelated_parentless_symbols() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE symbols (
                symbol_id TEXT PRIMARY KEY,
                path TEXT,
                name TEXT,
                kind TEXT,
                language TEXT,
                parent_symbol_id TEXT,
                metadata_json TEXT
            );
            CREATE INDEX idx_symbols_parent ON symbols(parent_symbol_id);
            CREATE INDEX idx_symbols_name_kind ON symbols(name, kind);",
        )
        .unwrap();
        link_impl_owners(&conn).unwrap();

        let count_steps = |conn: &Connection| {
            let steps = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let progress = std::sync::Arc::clone(&steps);
            conn.progress_handler(
                1,
                Some(move || {
                    progress.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    false
                }),
            )
            .unwrap();
            link_impl_owners(conn).unwrap();
            conn.progress_handler(0, None::<fn() -> bool>).unwrap();
            steps.load(std::sync::atomic::Ordering::Relaxed)
        };

        let empty_steps = count_steps(&conn);
        let tx = conn.transaction().unwrap();
        {
            let mut insert = tx
                .prepare(
                    "INSERT INTO symbols
                     (symbol_id, path, name, kind, language, parent_symbol_id, metadata_json)
                     VALUES (?1, ?2, ?3, 'function', 'rust', NULL, '{}')",
                )
                .unwrap();
            for index in 0..4096 {
                let id = format!("noise-{index}");
                let path = format!("noise/{index}.rs");
                let name = format!("noise_{index}");
                insert.execute(rusqlite::params![id, path, name]).unwrap();
            }
        }
        tx.commit().unwrap();

        let noisy_steps = count_steps(&conn);
        assert!(
            noisy_steps <= empty_steps + 128,
            "unrelated parentless symbols increased linking work from {empty_steps} to {noisy_steps} SQLite VM steps"
        );
    }

    #[test]
    fn test_open_read_write_and_read_only() {
        let dir = crate::safe_tempdir();
        let db_path = dir.path().join("test.db");
        let conn_rw = open_read_write(&db_path).unwrap();
        conn_rw
            .execute("CREATE TABLE test (id INTEGER PRIMARY KEY, name TEXT);", [])
            .unwrap();
        conn_rw
            .execute("INSERT INTO test (name) VALUES ('alpha');", [])
            .unwrap();
        drop(conn_rw);

        let conn_ro = open_read_only(&db_path).unwrap();
        let name: String = conn_ro
            .query_row("SELECT name FROM test WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "alpha");

        // Verifying query_only prevents writes
        let write_res = conn_ro.execute("INSERT INTO test (name) VALUES ('beta');", []);
        assert!(write_res.is_err());
    }

    #[test]
    fn test_fts5_support() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute("CREATE VIRTUAL TABLE test_fts USING fts5(content);", [])
            .unwrap();
        conn.execute(
            "INSERT INTO test_fts (content) VALUES ('hello world token search');",
            [],
        )
        .unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM test_fts WHERE test_fts MATCH 'token'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn test_ensure_fts_index_lifecycle() {
        let dir = crate::safe_tempdir();
        let db_path = dir.path().join("fts_lifecycle.db");
        let conn = open_read_write(&db_path).unwrap();

        conn.execute_batch(
            "CREATE TABLE symbols (
                symbol_id TEXT PRIMARY KEY,
                path TEXT,
                name TEXT,
                kind TEXT,
                parent_symbol_id TEXT,
                signature TEXT,
                doc_comment TEXT
            );
            INSERT INTO symbols VALUES ('1', 'src/pay.rs', 'PaymentGateway', 'trait', NULL, 'pub trait PaymentGateway', 'Core payment provider interface');
            INSERT INTO symbols VALUES ('2', 'src/pay.rs', 'StripeClient', 'struct', NULL, 'pub struct StripeClient', 'Handles HTTP requests to stripe API');",
        )
        .unwrap();

        ensure_fts_index(&conn).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM symbols_fts WHERE symbols_fts MATCH 'payment'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);

        conn.execute(
            "INSERT INTO symbols VALUES ('3', 'src/pay.rs', 'RefundHandler', 'function', NULL, 'pub fn handle_refund()', 'Processes transaction refunds');",
            [],
        )
        .unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM symbols_fts WHERE symbols_fts MATCH 'refund'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);

        conn.execute("DELETE FROM symbols WHERE symbol_id = '3';", [])
            .unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM symbols_fts WHERE symbols_fts MATCH 'refund'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn ensure_fts_index_drops_a_local_indexed_before_its_parent() {
        let dir = crate::safe_tempdir();
        let db_path = dir.path().join("fts_rule.db");
        let conn = open_read_write(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE symbols (
                symbol_id TEXT PRIMARY KEY,
                path TEXT,
                name TEXT,
                kind TEXT,
                parent_symbol_id TEXT,
                signature TEXT,
                doc_comment TEXT
            );
            INSERT INTO symbols VALUES ('1', 'src/db.rs', 'open_conn', 'function', NULL, 'fn open_conn()', '');",
        )
        .unwrap();

        ensure_fts_index(&conn).unwrap();

        let rule: String = conn
            .query_row(
                "SELECT value FROM artifact_metadata WHERE key = 'fts_rule'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rule, FTS_RULE);

        conn.execute(
            "INSERT INTO symbols VALUES ('2', 'src/db.rs', 'drifted', 'variable', '3', 'let drifted = 1', '')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO symbols VALUES ('3', 'src/db.rs', 'later', 'function', NULL, 'fn later()', '')",
            [],
        )
        .unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM symbols_fts WHERE symbols_fts MATCH 'drifted'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
        assert!(trigram_names(&conn, "drifted").is_empty());
        assert_eq!(trigram_names(&conn, "later"), vec!["later"]);
    }

    #[test]
    fn ensure_fts_index_repopulates_an_emptied_index() {
        let dir = crate::safe_tempdir();
        let db_path = dir.path().join("fts_empty.db");
        let conn = open_read_write(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE symbols (
                symbol_id TEXT PRIMARY KEY,
                path TEXT,
                name TEXT,
                kind TEXT,
                parent_symbol_id TEXT,
                signature TEXT,
                doc_comment TEXT
            );
            INSERT INTO symbols VALUES ('1', 'src/pay.rs', 'RefundHandler', 'function', NULL, 'fn handle_refund()', '');",
        )
        .unwrap();

        ensure_fts_index(&conn).unwrap();
        conn.execute(
            "INSERT INTO symbols_fts(symbols_fts) VALUES('delete-all')",
            [],
        )
        .unwrap();

        ensure_fts_index(&conn).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM symbols_fts WHERE symbols_fts MATCH 'refund'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    fn symbols_db(file: &str) -> (tempfile::TempDir, Connection) {
        let dir = crate::safe_tempdir();
        let conn = open_read_write(&dir.path().join(file)).unwrap();
        conn.execute_batch(
            "CREATE TABLE symbols (
                symbol_id TEXT PRIMARY KEY,
                path TEXT,
                name TEXT,
                kind TEXT,
                parent_symbol_id TEXT,
                signature TEXT,
                doc_comment TEXT
            );
            INSERT INTO symbols VALUES ('1', 'src/sidecar.ts', 'parseSha256Sidecar', 'function', NULL, 'function parseSha256Sidecar()', 'Reads the checksum sidecar');
            INSERT INTO symbols VALUES ('2', 'src/sidecar.ts', 'digestBuffer', 'variable', '1', 'const digestBuffer', '');",
        )
        .unwrap();
        (dir, conn)
    }

    fn trigram_names(conn: &Connection, term: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare(
                "SELECT name FROM symbol_names_tri WHERE symbol_names_tri MATCH ?1 ORDER BY name",
            )
            .unwrap();
        stmt.query_map([format!("\"{term}\"")], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    fn word_names(conn: &Connection, term: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM symbols_fts WHERE symbols_fts MATCH ?1 ORDER BY name")
            .unwrap();
        stmt.query_map([term], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    fn docsize_rows(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT count(*) FROM {table}_docsize"), [], |r| {
            r.get(0)
        })
        .unwrap()
    }

    fn schema_version(conn: &Connection) -> i64 {
        conn.query_row("PRAGMA schema_version", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn fresh_index_populates_both_tables_without_locals() {
        let (_dir, conn) = symbols_db("fresh.db");

        ensure_fts_index(&conn).unwrap();

        assert_eq!(trigram_names(&conn, "sha256"), vec!["parseSha256Sidecar"]);
        assert_eq!(word_names(&conn, "sidecar"), vec!["parseSha256Sidecar"]);
        assert!(trigram_names(&conn, "digest").is_empty());
        assert!(word_names(&conn, "digestBuffer").is_empty());
        assert_eq!(stored_fts_rule(&conn).as_deref(), Some(FTS_RULE));
    }

    #[test]
    fn ready_search_indexes_gain_bounded_reference_lookups() {
        let (_dir, conn) = symbols_db("reference-lookups.db");
        ensure_fts_index(&conn).unwrap();
        conn.execute_batch(
            "CREATE TABLE type_facts (symbol_id TEXT, resolved_type TEXT);
             CREATE INDEX idx_type_facts_symbol ON type_facts(symbol_id);
             WITH RECURSIVE n(value) AS (
                 VALUES(1) UNION ALL SELECT value + 1 FROM n WHERE value < 2000
             )
             INSERT INTO type_facts SELECT 'noise-' || value, 'Other' FROM n;
             INSERT INTO type_facts VALUES ('receiver', 'Selected');

             CREATE TABLE pending_relationships (
                 target_terminal_name TEXT, path TEXT, start_line INTEGER
             );
             CREATE INDEX idx_pending_terminal ON pending_relationships(target_terminal_name);
             WITH RECURSIVE n(value) AS (
                 VALUES(1) UNION ALL SELECT value + 1 FROM n WHERE value < 2000
             )
             INSERT INTO pending_relationships SELECT 'get', 'noise/' || value || '.py', 42 FROM n;
             INSERT INTO pending_relationships VALUES ('get', 'main.py', 42);",
        )
        .unwrap();

        ensure_fts_index(&conn).unwrap();
        ensure_fts_index(&conn).unwrap();

        for (sql, expected) in [
            (
                "SELECT symbol_id FROM type_facts WHERE resolved_type = 'Selected'",
                "receiver",
            ),
            (
                "SELECT target_terminal_name FROM pending_relationships
                 WHERE target_terminal_name = 'get' AND path = 'main.py' AND start_line = 42",
                "get",
            ),
        ] {
            let mut statement = conn.prepare(sql).unwrap();
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(rows, [expected]);
            let steps = statement.get_status(rusqlite::StatementStatus::VmStep);
            assert!(steps < 100, "{steps} SQLite steps for {sql}");
        }
    }

    #[test]
    fn ready_search_indexes_gain_bounded_import_lookups() {
        let (_dir, conn) = symbols_db("import-lookups.db");
        ensure_fts_index(&conn).unwrap();
        conn.execute_batch(
            "DROP INDEX IF EXISTS idx_symbols_import_path_name;
             CREATE INDEX idx_symbols_path ON symbols(path);
             CREATE INDEX idx_symbols_name_kind ON symbols(name, kind);
             WITH RECURSIVE n(value) AS (
                 VALUES(1) UNION ALL SELECT value + 1 FROM n WHERE value < 2000
             )
             INSERT INTO symbols(symbol_id, path, name, kind)
             SELECT 'local-' || value, 'main.py', 'other_' || value, 'function' FROM n;
             WITH RECURSIVE n(value) AS (
                 VALUES(1) UNION ALL SELECT value + 1 FROM n WHERE value < 2000
             )
             INSERT INTO symbols(symbol_id, path, name, kind)
             SELECT 'import-' || value, 'noise/' || value || '.py', 'Factory', 'import' FROM n;
             INSERT INTO symbols(symbol_id, path, name, kind)
             VALUES ('selected-import', 'main.py', 'Factory', 'import');",
        )
        .unwrap();

        ensure_fts_index(&conn).unwrap();
        ensure_fts_index(&conn).unwrap();

        for sql in [
            "SELECT name FROM symbols WHERE kind = 'import' AND path = 'main.py'",
            "SELECT name FROM symbols
             WHERE kind = 'import' AND path = 'main.py' AND name = 'Factory'",
        ] {
            let mut statement = conn.prepare(sql).unwrap();
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(rows, ["Factory"]);
            let steps = statement.get_status(rusqlite::StatementStatus::VmStep);
            assert!(steps < 100, "{steps} SQLite steps for {sql}");
        }
    }

    fn exclude_locals_v1_layout(conn: &Connection) {
        conn.execute_batch(
            "CREATE VIRTUAL TABLE symbols_fts USING fts5(
                name, signature, doc_comment,
                content='symbols', content_rowid='rowid', tokenize='porter unicode61'
            );
            INSERT INTO symbols_fts(rowid, name, signature, doc_comment)
            SELECT rowid, name, signature, doc_comment FROM symbols WHERE kind != 'variable';
            CREATE TABLE artifact_metadata (key TEXT PRIMARY KEY, value TEXT);
            INSERT INTO artifact_metadata VALUES ('fts_rule', 'exclude-locals-v1');",
        )
        .unwrap();
    }

    #[test]
    fn upgrade_from_exclude_locals_v1_adds_the_trigram_table() {
        let (_dir, conn) = symbols_db("upgrade.db");
        exclude_locals_v1_layout(&conn);

        ensure_fts_index(&conn).unwrap();

        assert_eq!(trigram_names(&conn, "sha256"), vec!["parseSha256Sidecar"]);
        assert_eq!(word_names(&conn, "sidecar"), vec!["parseSha256Sidecar"]);
        assert_eq!(stored_fts_rule(&conn).as_deref(), Some(FTS_RULE));
    }

    #[test]
    fn migration_waits_for_another_writer_and_does_not_repeat_its_work() {
        let (dir, a) = symbols_db("contended.db");
        exclude_locals_v1_layout(&a);
        let b = open_read_write(&dir.path().join("contended.db")).unwrap();
        b.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
        let (locked_tx, locked_rx) = std::sync::mpsc::channel();

        let writer = std::thread::spawn(move || {
            a.execute_batch("BEGIN IMMEDIATE").unwrap();
            locked_tx.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            a.execute_batch("COMMIT").unwrap();
            ensure_fts_index(&a).unwrap();
            schema_version(&a)
        });
        locked_rx.recv().unwrap();

        ensure_fts_index(&b).unwrap();

        assert_eq!(schema_version(&b), writer.join().unwrap());
        assert_eq!(trigram_names(&b, "sha256"), vec!["parseSha256Sidecar"]);
        assert_eq!(word_names(&b, "sidecar"), vec!["parseSha256Sidecar"]);
        assert_eq!(stored_fts_rule(&b).as_deref(), Some(FTS_RULE));
    }

    #[test]
    fn interrupted_migration_is_completed_once_and_then_left_alone() {
        let (_dir, conn) = symbols_db("interrupted.db");
        ensure_fts_index(&conn).unwrap();
        conn.execute("DELETE FROM artifact_metadata WHERE key = 'fts_rule'", [])
            .unwrap();
        let before_repair = schema_version(&conn);

        ensure_fts_index(&conn).unwrap();

        assert_eq!(stored_fts_rule(&conn).as_deref(), Some(FTS_RULE));
        assert_eq!(trigram_names(&conn, "sha256"), vec!["parseSha256Sidecar"]);
        assert_ne!(schema_version(&conn), before_repair);
        let settled = schema_version(&conn);
        let rows = (
            docsize_rows(&conn, "symbols_fts"),
            docsize_rows(&conn, "symbol_names_tri"),
        );

        ensure_fts_index(&conn).unwrap();

        assert_eq!(schema_version(&conn), settled);
        assert_eq!(
            (
                docsize_rows(&conn, "symbols_fts"),
                docsize_rows(&conn, "symbol_names_tri")
            ),
            rows
        );
    }

    #[test]
    fn missing_trigram_table_is_recreated_despite_the_marker() {
        let (_dir, conn) = symbols_db("dropped.db");
        ensure_fts_index(&conn).unwrap();
        conn.execute("DROP TABLE symbol_names_tri", []).unwrap();

        ensure_fts_index(&conn).unwrap();

        assert_eq!(trigram_names(&conn, "sha256"), vec!["parseSha256Sidecar"]);
        assert_eq!(docsize_rows(&conn, "symbol_names_tri"), 1);
    }

    #[test]
    fn triggers_keep_the_trigram_table_in_sync() {
        let (_dir, conn) = symbols_db("triggers.db");
        ensure_fts_index(&conn).unwrap();

        conn.execute(
            "INSERT INTO symbols VALUES ('3', 'src/verify.ts', 'verifyChecksum', 'function', NULL, 'function verifyChecksum()', '')",
            [],
        )
        .unwrap();
        assert_eq!(trigram_names(&conn, "checksum"), vec!["verifyChecksum"]);

        conn.execute(
            "UPDATE symbols SET name = 'verifyDigest' WHERE symbol_id = '3'",
            [],
        )
        .unwrap();
        assert!(trigram_names(&conn, "checksum").is_empty());
        assert_eq!(trigram_names(&conn, "digest"), vec!["verifyDigest"]);

        conn.execute("DELETE FROM symbols WHERE symbol_id = '3'", [])
            .unwrap();
        assert!(trigram_names(&conn, "digest").is_empty());
        assert_eq!(docsize_rows(&conn, "symbol_names_tri"), 1);
    }

    #[test]
    fn test_mmap_size_configuration() {
        let dir = crate::safe_tempdir();
        let db_path = dir.path().join("mmap_test.db");
        let conn_rw = open_read_write(&db_path).unwrap();
        conn_rw.execute("CREATE TABLE t (x INT);", []).unwrap();
        drop(conn_rw);

        let conn_ro = open_read_only(&db_path).unwrap();
        let mmap_size: i64 = conn_ro
            .query_row("PRAGMA mmap_size;", [], |r| r.get(0))
            .unwrap();
        #[cfg(windows)]
        assert_eq!(
            mmap_size, 0,
            "mmap_size must be 0 on Windows to prevent file locks"
        );
        #[cfg(not(windows))]
        assert_eq!(
            mmap_size, 268435456,
            "mmap_size should be 256MB on non-Windows"
        );
    }

    #[test]
    fn test_checkpoint_truncate() {
        let dir = crate::safe_tempdir();
        let db_path = dir.path().join("wal_checkpoint.db");
        let conn_rw = open_read_write(&db_path).unwrap();
        conn_rw
            .execute("CREATE TABLE items (id INTEGER PRIMARY KEY, val TEXT);", [])
            .unwrap();
        conn_rw
            .execute("INSERT INTO items (val) VALUES ('persisted_val');", [])
            .unwrap();
        checkpoint_truncate(&conn_rw).expect("checkpoint_truncate should succeed");
        drop(conn_rw);

        let conn_ro = open_read_only(&db_path).unwrap();
        let val: String = conn_ro
            .query_row("SELECT val FROM items WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(val, "persisted_val");
    }

    #[test]
    fn test_retarget_artifact_root() {
        let dir = crate::safe_tempdir();
        let db_path = dir.path().join("retarget.db");

        // 1. Missing db file -> NotFound error
        let missing_path = dir.path().join("missing.db");
        assert!(matches!(
            retarget_artifact_root(&missing_path, dir.path()),
            Err(DbError::NotFound(_))
        ));

        // 2. Db without existing artifact_metadata table -> creates table and sets root_path
        {
            let conn = open_read_write(&db_path).unwrap();
            conn.execute("CREATE TABLE other (x INT);", []).unwrap();
        }
        let fresh_root = dir.path().join("fresh_root");
        std::fs::create_dir_all(&fresh_root).unwrap();
        retarget_artifact_root(&db_path, &fresh_root).expect("Must create table and succeed");
        {
            let conn = open_read_only(&db_path).unwrap();
            let val: String = conn
                .query_row(
                    "SELECT value FROM artifact_metadata WHERE key = 'root_path'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                crate::workspace::paths_equal(Path::new(&val), &fresh_root),
                "Paths must be equal: got {val}, expected {}",
                fresh_root.display()
            );
        }

        // 3. Db with existing artifact_metadata -> updates root_path
        {
            let conn = open_read_write(&db_path).unwrap();
            conn.execute(
                "UPDATE artifact_metadata SET value = '/old/root' WHERE key = 'root_path';",
                [],
            )
            .unwrap();
        }

        let new_root = dir.path().join("new_root");
        std::fs::create_dir_all(&new_root).unwrap();
        retarget_artifact_root(&db_path, &new_root).expect("retargeting must succeed");

        {
            let conn = open_read_only(&db_path).unwrap();
            let val: String = conn
                .query_row(
                    "SELECT value FROM artifact_metadata WHERE key = 'root_path'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                crate::workspace::paths_equal(Path::new(&val), &new_root),
                "Paths must be equal: got {val}, expected {}",
                new_root.display()
            );
        }

        // 4. Verbatim prefix preservation on Windows when existing root started with \\?\
        #[cfg(windows)]
        {
            {
                let conn = open_read_write(&db_path).unwrap();
                conn.execute(
                    "UPDATE artifact_metadata SET value = '\\\\?\\C:\\old\\root' WHERE key = 'root_path';",
                    [],
                )
                .unwrap();
            }

            retarget_artifact_root(&db_path, &new_root).expect("retargeting verbatim must succeed");

            let conn = open_read_only(&db_path).unwrap();
            let val: String = conn
                .query_row(
                    "SELECT value FROM artifact_metadata WHERE key = 'root_path'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                val.starts_with(r"\\?\"),
                "Must preserve \\\\?\\ prefix when existing root had it: got {val}"
            );
        }
    }

    #[test]
    fn ensure_fts_index_excludes_nested_local_variables_and_keeps_module_variables() {
        let dir = crate::safe_tempdir();
        let conn = open_read_write(&dir.path().join("nested_locals.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE symbols (
                symbol_id TEXT PRIMARY KEY,
                path TEXT,
                name TEXT,
                kind TEXT,
                parent_symbol_id TEXT,
                signature TEXT,
                doc_comment TEXT
            );
            CREATE INDEX idx_symbols_parent ON symbols(parent_symbol_id);
            INSERT INTO symbols VALUES ('m1', 'src/a.rs', 'mod_a', 'module', NULL, 'mod mod_a', '');
            INSERT INTO symbols VALUES ('v_mod', 'src/a.rs', 'GLOBAL_VAR', 'variable', 'm1', 'static GLOBAL_VAR', '');
            INSERT INTO symbols VALUES ('v_top', 'src/a.rs', 'TOP_VAR', 'variable', NULL, 'let TOP_VAR', '');
            INSERT INTO symbols VALUES ('f1', 'src/a.rs', 'outer_fn', 'function', 'm1', 'fn outer_fn()', '');
            INSERT INTO symbols VALUES ('v_loc1', 'src/a.rs', 'direct_local', 'variable', 'f1', 'let direct_local', '');
            INSERT INTO symbols VALUES ('v_loc2', 'src/a.rs', 'nested_closure_var', 'variable', 'v_loc1', 'let nested_closure_var', '');
            INSERT INTO symbols VALUES ('v_loc3', 'src/a.rs', 'deep_closure_var', 'variable', 'v_loc2', 'let deep_closure_var', '');",
        )
        .unwrap();

        ensure_fts_index(&conn).unwrap();

        assert_eq!(word_names(&conn, "GLOBAL_VAR"), vec!["GLOBAL_VAR"]);
        assert_eq!(word_names(&conn, "TOP_VAR"), vec!["TOP_VAR"]);
        assert_eq!(word_names(&conn, "outer_fn"), vec!["outer_fn"]);
        assert!(word_names(&conn, "direct_local").is_empty());
        assert!(word_names(&conn, "nested_closure_var").is_empty());
        assert!(word_names(&conn, "deep_closure_var").is_empty());
        assert_eq!(trigram_names(&conn, "GLOBAL_VAR"), vec!["GLOBAL_VAR"]);
        assert!(trigram_names(&conn, "nested_closure").is_empty());
        assert!(trigram_names(&conn, "deep_closure").is_empty());
    }

    #[test]
    fn fts_triggers_drop_nested_locals_on_child_first_insert_and_parent_update() {
        let dir = crate::safe_tempdir();
        let conn = open_read_write(&dir.path().join("trigger_nested_locals.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE symbols (
                symbol_id TEXT PRIMARY KEY,
                path TEXT,
                name TEXT,
                kind TEXT,
                parent_symbol_id TEXT,
                signature TEXT,
                doc_comment TEXT
            );
            CREATE INDEX idx_symbols_parent ON symbols(parent_symbol_id);
            INSERT INTO symbols VALUES ('f_init', 'src/a.rs', 'init_fn', 'function', NULL, 'fn init_fn()', '');",
        )
        .unwrap();

        ensure_fts_index(&conn).unwrap();

        // Case 1: child-first INSERT where intermediate variable arrives after its child variable.
        conn.execute_batch(
            "INSERT INTO symbols VALUES ('f1', 'src/a.rs', 'owner_one', 'function', NULL, 'fn owner_one()', '');
             INSERT INTO symbols VALUES ('v2', 'src/a.rs', 'child_first_leaf', 'variable', 'v1', 'let child_first_leaf', '');
             INSERT INTO symbols VALUES ('v1', 'src/a.rs', 'child_first_mid', 'variable', 'f1', 'let child_first_mid', '');",
        )
        .unwrap();

        assert!(word_names(&conn, "child_first_mid").is_empty());
        assert!(word_names(&conn, "child_first_leaf").is_empty());
        assert!(trigram_names(&conn, "child_first_leaf").is_empty());

        // Case 2: NULL-parent INSERTs followed by UPDATE parent_symbol_id in child-first order.
        conn.execute_batch(
            "INSERT INTO symbols VALUES ('f2', 'src/b.rs', 'owner_two', 'function', NULL, 'fn owner_two()', '');
             INSERT INTO symbols VALUES ('u2', 'src/b.rs', 'updated_nested_leaf', 'variable', NULL, 'let updated_nested_leaf', '');
             INSERT INTO symbols VALUES ('u1', 'src/b.rs', 'updated_nested_mid', 'variable', NULL, 'let updated_nested_mid', '');
             UPDATE symbols SET parent_symbol_id = 'u1' WHERE symbol_id = 'u2';
             UPDATE symbols SET parent_symbol_id = 'f2' WHERE symbol_id = 'u1';",
        )
        .unwrap();

        assert!(word_names(&conn, "updated_nested_mid").is_empty());
        assert!(word_names(&conn, "updated_nested_leaf").is_empty());
        assert!(trigram_names(&conn, "updated_nested_mid").is_empty());
        assert!(trigram_names(&conn, "updated_nested_leaf").is_empty());

        // Case 3: Pragma guard restored default connection settings after ensure_fts_index.
        let cache_size: i64 = conn
            .query_row("PRAGMA cache_size;", [], |r| r.get(0))
            .unwrap();
        let temp_store: i64 = conn
            .query_row("PRAGMA temp_store;", [], |r| r.get(0))
            .unwrap();
        let threads: i64 = conn.query_row("PRAGMA threads;", [], |r| r.get(0)).unwrap();
        assert_eq!(cache_size, -2000);
        assert_eq!(temp_store, 0);
        assert_eq!(threads, 0);
    }
}
