use super::*;

impl Accounting<'_> {
    pub(super) fn constructed_owner(
        &mut self,
        row: &NameRow,
        target: &Symbol,
    ) -> Result<bool, QueryError> {
        if !matches!(row.language.as_str(), "go" | "python")
            || !row.receiver.as_deref().is_some_and(|r| {
                r.ends_with([')', '}']) || (row.language == "go" && is_plain_identifier(r))
            })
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
                self.python_class_binding(row, class, owner)
            }
            "go" => {
                if is_plain_identifier(receiver) {
                    let Some(caller) = row.caller_id.as_deref() else {
                        return Ok(false);
                    };
                    let types=self.with_statement(
                        "SELECT t.resolved_type FROM symbols v JOIN type_facts t ON t.symbol_id=v.symbol_id
                         WHERE v.path=?1 AND v.parent_symbol_id=?2 AND v.name=?3 AND v.kind='variable'
                         AND v.start_line<?4 AND instr(replace(v.signature,' ',''),v.name||':='||t.resolved_type||'{')=1
                         AND (SELECT count(*) FROM symbols WHERE parent_symbol_id=?2 AND name=?3)=1 LIMIT 2",
                        |s|s.query_map(params![row.path,caller,receiver,row.site_line as i64],|r|r.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>())?;
                    let [ty] = types.as_slice() else {
                        return Ok(false);
                    };
                    let Some((alias, name)) = ty.split_once('.') else {
                        return Ok(false);
                    };
                    return Ok(
                        name == parent.name && self.go_package_target(row, alias, name, owner)?
                    );
                }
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
        row: &NameRow,
        class: &str,
        owner: &str,
    ) -> Result<bool, QueryError> {
        let path = &row.path;
        if let Some(caller) = row.caller_id.as_deref()
            && self.with_statement(SHADOW_IN_CHAIN_SQL, |stmt| {
                stmt.exists(params![caller, class, path, false, row.site_line as i64])
            })?
        {
            return Ok(false);
        }
        let ids = self.imported_definitions(path, "python", class)?;
        if ids.as_slice() != [owner] {
            return Ok(false);
        }
        self.with_statement("SELECT 1 FROM symbols WHERE path=?1 AND name=?2
            AND kind='import' AND parent_symbol_id IS NULL AND json_extract(metadata_json,'$.importedName')=?2
            AND (SELECT count(*) FROM symbols WHERE path=?1 AND name=?2 AND parent_symbol_id IS NULL)=1
            AND NOT EXISTS(SELECT 1 FROM symbols WHERE parent_symbol_id=?3 AND (name='__getattribute__'
              OR (name='__new__' AND json_extract(metadata_json,'$.returns_allocation') IS NOT 1)))
            AND (SELECT count(*) FROM symbols WHERE parent_symbol_id=?3 AND name='__new__')<=1",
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
        if module(&definition.path)?.as_ref() != Some(&manifest) {
            return Ok(false);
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
        let import = crate::queries::go_import_path_sql("binding");
        let sql = format!(
            "SELECT 1 FROM symbols d WHERE d.symbol_id=?1 AND {proof}
            AND NOT EXISTS (
                SELECT 1 FROM structural_facts replacement
                JOIN symbols binding ON binding.path=?3 AND binding.name=?4 AND binding.kind='import'
                WHERE replacement.path=?5 AND replacement.pattern_id='gomod.replace.v1'
                AND instr(({import}) || '/',json_extract(replacement.metadata_json,'$.module_path') || '/')=1
            )
            AND (SELECT count(*) FROM symbols WHERE path=?3 AND name=?4)=1"
        );
        Ok(self.conn.prepare(&sql)?.exists(params![
            id,
            format!("{alias}.{name}"),
            row.path,
            alias,
            manifest
        ])?)
    }
}

impl Accounting<'_> {
    pub(super) fn python_field_owner(
        &mut self,
        row: &NameRow,
        target: &Symbol,
    ) -> Result<bool, QueryError> {
        if row.language != "python" || !row.is_call() || target.kind != "method" {
            return Ok(false);
        }
        let ([local], Some(field), Some(owner), Some(caller)) = (
            row.namespace.as_slice(),
            row.receiver.as_deref(),
            target.parent_symbol_id.as_deref(),
            row.caller_id.as_deref(),
        ) else {
            return Ok(false);
        };
        let roots=self.with_statement(
            "SELECT root.name,root.symbol_id FROM symbols v
             JOIN symbols root ON root.path=?1 AND root.kind='class' AND root.parent_symbol_id IS NULL
             WHERE v.path=?2 AND v.parent_symbol_id=?3 AND v.name=?4 AND v.start_line<?5
             AND replace(v.signature,' ','') IN (?4||'='||root.name||'()',?4||':'||root.name||'='||root.name||'()')
             AND (SELECT count(*) FROM symbols WHERE parent_symbol_id=?3 AND name=?4)=1
             AND NOT EXISTS(SELECT 1 FROM identifiers WHERE path=?2 AND containing_symbol_id=?3
               AND name=?6 AND json_extract(metadata_json,'$.access') LIKE '%write%') LIMIT 2",
            |s|s.query_map(params![target.path,row.path,caller,local,row.line as i64,field],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?.collect::<Result<Vec<_>,_>>())?;
        let [(name, id)] = roots.as_slice() else {
            return Ok(false);
        };
        if !self.python_class_binding(row, name, id)? {
            return Ok(false);
        }
        self.with_statement(
            "SELECT 1 FROM symbols root
             JOIN symbols base ON base.path=root.path AND base.kind='class' AND base.parent_symbol_id IS NULL
             JOIN symbols f ON f.parent_symbol_id=base.symbol_id AND f.name=?2 AND f.kind='variable'
             JOIN type_facts ft ON ft.symbol_id=f.symbol_id
             JOIN symbols owner ON owner.symbol_id=?3 AND owner.name=ft.resolved_type AND owner.path=root.path
             JOIN relationships call ON call.from_symbol_id=base.symbol_id AND call.kind='calls' AND call.start_line=f.start_line
             JOIN symbols factory ON factory.symbol_id=call.to_symbol_id AND factory.path=root.path AND factory.kind='function'
             JOIN type_facts ret ON ret.symbol_id=factory.symbol_id AND ret.resolved_type=owner.name
             WHERE factory.end_line=factory.start_line+1
             AND EXISTS(SELECT 1 FROM identifiers WHERE path=factory.path AND containing_symbol_id=factory.symbol_id
                 AND kind='call' AND name=owner.name AND start_line=factory.end_line)
             AND NOT EXISTS(SELECT 1 FROM identifiers WHERE path=factory.path AND containing_symbol_id=factory.symbol_id
                 AND kind='call' AND name<>owner.name)
             AND root.symbol_id=?1 AND (base.symbol_id=root.symbol_id OR
                (json_extract(root.metadata_json,'$.superclasses')=json_array(base.name)
                 AND EXISTS(SELECT 1 FROM relationships WHERE from_symbol_id=root.symbol_id AND kind='extends' AND to_symbol_id=base.symbol_id)))
             AND replace(f.signature,' ','')=f.name||':'||owner.name||'='||factory.name||'()'
             AND NOT EXISTS(SELECT 1 FROM symbols WHERE parent_symbol_id IN (root.symbol_id,base.symbol_id)
                 AND (name=?2 OR name IN ('__init__','__getattribute__')) AND symbol_id<>f.symbol_id)
             AND NOT EXISTS(SELECT 1 FROM symbols WHERE path=root.path AND parent_symbol_id IS NULL
                 AND name IN (owner.name,base.name,factory.name) AND symbol_id NOT IN (owner.symbol_id,base.symbol_id,factory.symbol_id))",
            |s|s.exists(params![id,field,owner]))
    }
}
