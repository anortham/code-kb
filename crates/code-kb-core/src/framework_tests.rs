use rusqlite::{Connection, params};

use crate::models::{BlastRadiusResult, Symbol, TestTarget};
use crate::queries::QueryError;

pub(crate) const WSGI_REASON: &str = "heuristic: WSGI test-client request with an error handler";

pub(crate) fn suggest_wsgi_tests(
    conn: &Connection,
    target: &Symbol,
    result: &mut BlastRadiusResult,
    limit: usize,
) -> Result<(), QueryError> {
    let name = target.name.to_ascii_lowercase();
    if target.language != "python"
        || target.kind != "method"
        || !(name.contains("exception") || name.contains("error"))
        || !result.likely_tests.is_empty()
        || result.likely_tests_truncated
    {
        return Ok(());
    }
    let Some(owner) = target.parent_symbol_id.as_ref() else {
        return Ok(());
    };
    let mut entry = conn.prepare(
        "SELECT EXISTS(SELECT 1 FROM symbols
         WHERE parent_symbol_id = ?1 AND path = ?2 AND start_line = ?3
           AND name = '__call__' AND kind = 'method'
           AND signature LIKE '%environ%start_response%')",
    )?;
    for end in &result.open_ends {
        if end.name != "__call__" || end.path != target.path || end.kind != "method" {
            continue;
        }
        if entry.query_row(params![owner, target.path, end.line as i64], |r| {
            r.get::<_, bool>(0)
        })? {
            result.likely_tests = conn
                .prepare(WSGI_TESTS)?
                .query_map(params![owner, limit as i64 + 1], |row| {
                    Ok(TestTarget {
                        name: row.get(0)?,
                        path: row.get(1)?,
                        line: row.get::<_, i64>(2)? as usize,
                        reason: WSGI_REASON.into(),
                    })
                })?
                .collect::<Result<_, _>>()?;
            result.likely_tests_found = result.likely_tests.len();
            result.likely_tests_truncated = result.likely_tests.len() > limit;
            result.likely_tests.truncate(limit);
            break;
        }
    }
    Ok(())
}

const WSGI_TESTS: &str = "
WITH handlers AS (
    SELECT DISTINCT coalesce(parent.symbol_id, holder.symbol_id) AS test_id
    FROM identifiers AS registration
    JOIN symbols AS holder ON holder.symbol_id = registration.containing_symbol_id
    LEFT JOIN symbols AS parent ON parent.symbol_id = holder.parent_symbol_id
        AND holder.is_test = 0 AND parent.is_test = 1
    WHERE registration.name IN ('errorhandler', 'register_error_handler', 'error_handler')
      AND registration.kind = 'call' AND registration.language = 'python'
)
SELECT test.name, test.path, test.start_line
FROM handlers
JOIN symbols AS test ON test.symbol_id = handlers.test_id
JOIN symbols AS owner ON owner.symbol_id = ?1
WHERE test.is_test = 1 AND test.kind IN ('function', 'method')
  AND (test.path = owner.path OR EXISTS (
      SELECT 1 FROM symbols AS binding
      WHERE binding.path = test.path AND binding.kind = 'import'
        AND lower(binding.name) = lower(owner.name)
  ))
  AND EXISTS (
      SELECT 1 FROM identifiers AS request
      WHERE request.containing_symbol_id = test.symbol_id AND request.kind = 'call'
        AND request.name IN ('delete', 'get', 'open', 'patch', 'post', 'put', 'request')
        AND ((json_extract(request.metadata_json, '$.receiver') = 'client'
              AND test.signature LIKE '%client%')
             OR EXISTS (
                 SELECT 1 FROM identifiers AS factory
                 WHERE factory.containing_symbol_id = test.symbol_id
                   AND factory.name = 'test_client' AND factory.kind = 'call'
                   AND (json_extract(request.metadata_json, '$.receiver') IN ('c', 'client', 'test_client')
                        OR (json_extract(request.metadata_json, '$.receiver') IS NULL
                            AND request.start_byte = factory.end_byte + length('().')))
             ))
  )
ORDER BY (lower(test.path) LIKE '%error%' OR lower(test.path) LIKE '%exception%') DESC,
         test.path, test.start_line, test.symbol_id
LIMIT ?2";
