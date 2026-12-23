use super::*;

impl Accounting<'_> {
    pub(super) fn constructed_owner(
        &mut self,
        row: &NameRow,
        target: &Symbol,
    ) -> Result<bool, QueryError> {
        if !matches!(row.language.as_str(), "go" | "python")
            || !row
                .receiver
                .as_deref()
                .is_some_and(|r| r.ends_with([')', '}']))
            || !row.is_call()
            || target.kind != "method"
            || row.language != target.language
            || !row.namespace.is_empty()
        {
            return Ok(false);
        }
        let (Some(receiver), Some(owner)) =
            (row.receiver.as_deref(), target.parent_symbol_id.as_deref())
        else {
            return Ok(false);
        };
        let Some(parent) = self.definition_by_id(owner)? else {
            return Ok(false);
        };
        match row.language.as_str() {
            "python" => {
                let Some((class, args)) = receiver.split_once('(') else {
                    return Ok(false);
                };
                if class != parent.name
                    || !is_plain_identifier(class)
                    || !args.ends_with(')')
                    || args[..args.len() - 1].contains(['(', ')'])
                {
                    return Ok(false);
                }
                self.python_class_binding(&row.path, class, owner)
            }
            "go" => {
                let literal = receiver
                    .strip_prefix('(')
                    .and_then(|s| s.strip_suffix(')'))
                    .unwrap_or(receiver);
                let Some((ty, fields)) = literal.split_once('{') else {
                    return Ok(false);
                };
                if !fields.ends_with('}') || fields[..fields.len() - 1].contains(['{', '}']) {
                    return Ok(false);
                }
                if let Some((alias, name)) = ty.split_once('.') {
                    return Ok(
                        name == parent.name && self.go_package_target(row, alias, name, owner)?
                    );
                }
                if ty != parent.name
                    || Path::new(&row.path).parent() != Path::new(&target.path).parent()
                {
                    return Ok(false);
                }
                self.with_statement("SELECT 1 FROM symbols a JOIN symbols b ON a.name=b.name
                    WHERE a.path=?1 AND b.path=?2 AND a.kind='module' AND b.kind='module'
                    AND NOT EXISTS(SELECT 1 FROM symbols WHERE path=?1 AND name=?3 AND parent_symbol_id IS NOT NULL)",
                    |s|s.exists(params![row.path,target.path,ty]))
            }
            _ => Ok(false),
        }
    }

    fn python_class_binding(
        &mut self,
        path: &str,
        class: &str,
        owner: &str,
    ) -> Result<bool, QueryError> {
        let ids = self.imported_definitions(path, "python", class)?;
        if ids.as_slice() != [owner] {
            return Ok(false);
        }
        self.with_statement("SELECT 1 FROM symbols WHERE path=?1 AND name=?2
            AND kind='import' AND json_extract(metadata_json,'$.importedName')=?2
            AND (SELECT count(*) FROM symbols WHERE path=?1 AND name=?2)=1
            AND NOT EXISTS(SELECT 1 FROM symbols WHERE parent_symbol_id=?3 AND name IN ('__new__','__getattribute__'))",
            |s|s.exists(params![path,class,owner]))
    }

    pub(super) fn go_package_target(
        &self,
        row: &NameRow,
        alias: &str,
        name: &str,
        id: &str,
    ) -> Result<bool, QueryError> {
        if !is_plain_identifier(alias) || !name.starts_with(char::is_uppercase) {
            return Ok(false);
        }
        let Some(definition) = crate::queries::get_symbol_by_id(self.conn, id)? else {
            return Ok(false);
        };
        let module = |path: &str| -> Result<Option<String>, QueryError> {
            for dir in Path::new(path).ancestors().skip(1).take(64) {
                let manifest = dir.join("go.mod").to_string_lossy().replace('\\', "/");
                if self.with_statement("SELECT 1 FROM files WHERE path=?1", |s| {
                    s.exists([&manifest])
                })? {
                    return Ok(Some(manifest));
                }
            }
            Ok(None)
        };
        let Some(manifest) = module(&row.path)? else {
            return Ok(false);
        };
        if module(&definition.path)?.as_ref()!=Some(&manifest) ||
            self.with_statement("SELECT 1 FROM symbols WHERE path=?1 AND json_extract(metadata_json,'$.directive')='replace'",|s|s.exists([manifest]))? {
            return Ok(false)
        }
        let dir = definition.path.rsplit_once('/').map_or("", |(d, _)| d);
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        if self.with_statement(
            "SELECT 1 FROM symbols WHERE name=?1 AND language='go' AND symbol_id<>?2
            AND parent_symbol_id IS NULL AND kind<>'import' AND substr(path,1,length(?3))=?3
            AND instr(substr(path,length(?3)+1),'/')=0",
            |s| s.exists(params![name, id, prefix]),
        )? {
            return Ok(false);
        }
        let proof = crate::queries::go_import_owner_sql("d", "?2", "?3", "'go'");
        let sql = format!(
            "SELECT 1 FROM symbols d WHERE d.symbol_id=?1 AND {proof}
            AND (SELECT count(*) FROM symbols WHERE path=?3 AND name=?4)=1"
        );
        Ok(self.conn.prepare(&sql)?.exists(params![
            id,
            format!("{alias}.{name}"),
            row.path,
            alias
        ])?)
    }
}
