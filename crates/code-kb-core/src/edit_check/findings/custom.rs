use crate::models::{ReferenceSite, Symbol};
use rusqlite::{Connection, params};

pub(super) fn has_member_access(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    if name.len() > 96 || !python_identifier(name) {
        return Ok(false);
    }
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM identifiers WHERE name = ?1 AND kind='member_access')",
        [name],
        |row| row.get(0),
    )
}

pub(super) fn inspects_exact_member(
    conn: &Connection,
    test_symbol_id: &str,
    target_site: &ReferenceSite,
    target: &Symbol,
    marker: &str,
    owner: &Symbol,
) -> bool {
    let Some(line) = target_site.start_line else {
        return false;
    };
    let Some(column) = target_site.start_column else {
        return false;
    };
    if target_site.from_symbol_id != test_symbol_id
        || target_site.to_symbol_name != target.name
        || target_site.kind != "member_access"
        || target.language != "python"
        || owner.language != "python"
        || owner.kind != "class"
        || target.kind != "method"
        || target.parent_symbol_id.as_deref() != Some(owner.symbol_id.as_str())
    {
        return false;
    }

    let Ok(column) = i64::try_from(column) else {
        return false;
    };
    let Ok(line) = i64::try_from(line) else {
        return false;
    };
    let Some(marker_column) = column
        .checked_add(target.name.len() as i64)
        .and_then(|value| value.checked_add(1))
    else {
        return false;
    };

    conn.query_row(
        "SELECT EXISTS(
            SELECT 1
            FROM identifiers target_use
            JOIN identifiers marker_read
              ON marker_read.containing_symbol_id = target_use.containing_symbol_id
             AND marker_read.path = target_use.path
             AND marker_read.language = target_use.language
             AND marker_read.start_line = target_use.start_line
            WHERE target_use.containing_symbol_id = ?1
              AND target_use.path = ?2
              AND target_use.language = 'python'
              AND target_use.kind = 'member_access'
              AND target_use.name = ?3 COLLATE BINARY
              AND target_use.start_line = ?4
              AND target_use.start_column = ?5
              AND json_valid(target_use.metadata_json)
              AND json_extract(target_use.metadata_json, '$.receiver') = ?6 COLLATE BINARY
              AND marker_read.kind = 'member_access'
              AND marker_read.name = ?7 COLLATE BINARY
              AND marker_read.start_line = target_use.start_line
              AND marker_read.start_column = ?8
              AND json_valid(marker_read.metadata_json)
              AND json_extract(marker_read.metadata_json, '$.receiver') = target_use.name COLLATE BINARY
              AND json_extract(marker_read.metadata_json, '$.receiver_qualifier') = ?6 COLLATE BINARY
              AND json_extract(marker_read.metadata_json, '$.access') = 'read'
        )",
        params![
            test_symbol_id,
            target_site.path,
            target.name,
            line,
            column,
            owner.name,
            marker,
            marker_column,
        ],
        |row| row.get(0),
    )
    .unwrap_or(false)
}

fn python_identifier(value: &str) -> bool {
    let mut characters = value.chars();
    characters
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && characters.all(|character| character == '_' || character.is_ascii_alphanumeric())
}
