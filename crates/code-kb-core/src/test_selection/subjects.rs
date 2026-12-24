use super::{Binding, Budget, Change, EvidenceMap, Link, MAX_RESULT_LIMIT, first_line};
use crate::{
    Workspace,
    models::Symbol,
    queries::{self, QueryError},
    reference_report::{ImpactReporter, unchecked_site_count},
};
use rusqlite::{Connection, params};
use std::collections::{BTreeSet, HashSet};

const EXTRA_CUT: &str = "Additional evidence stopped at five targets or three seconds.";

impl EvidenceMap {
    pub(super) fn setup_relation(&mut self, conn: &Connection, subject: &Symbol) -> &'static str {
        if !matches!(subject.language.as_str(), "python" | "csharp") {
            return "direct";
        }
        let registration = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM structural_facts
                WHERE containing_symbol_id=?1 AND pattern_id IN ('flask.route.v1','flask.blueprint_registration.v1'))
             OR EXISTS(SELECT 1 FROM identifiers
                WHERE containing_symbol_id=?1 AND language='csharp' AND kind='call'
                AND name IN ('MapGet','MapPost','MapPut','MapDelete','MapMethods','MapPatch'))",
            [&subject.symbol_id], |r| r.get::<_, bool>(0),
        );
        match registration {
            Ok(true) => {
                self.limits
                    .insert("Setup calls do not verify an HTTP service, method or route.".into());
                "factory"
            }
            Ok(false) => "direct",
            Err(_) => {
                self.limits
                    .insert("Registration facts were unavailable.".into());
                "direct"
            }
        }
    }

    pub(super) fn remember(&mut self, path: &str, line: usize) {
        if self.additional.len() >= MAX_RESULT_LIMIT {
            self.limits
                .insert("Additional test locations reached 200.".into());
        } else {
            self.additional.insert((path.replace('\\', "/"), line));
        }
    }

    pub(super) fn subject_change(&self, subject: &Symbol) -> Option<Change> {
        first_line(&self.actual, subject).or_else(|| {
            let path = subject.path.replace('\\', "/");
            self.removed
                .iter()
                .find(|h| {
                    h.path == path
                        && ((h.annotation && h.before + 1 == subject.start_line)
                            || (h.inside_body
                                && h.before >= subject.start_line
                                && h.before < subject.end_line))
                })
                .map(|h| Change {
                    path: h.old_path.clone(),
                    line: h.head_line,
                    side: "head",
                })
        })
    }

    pub(super) fn expand(
        &mut self,
        ws: &Workspace,
        conn: &Connection,
        valid: &BTreeSet<String>,
        depth: usize,
        budget: &mut Budget,
    ) -> Result<(), QueryError> {
        let mut reporter = ImpactReporter::new(conn, &ws.root);
        let mut inspected = HashSet::new();
        let mut spans = 0;
        let has_lifecycle = queries::has_column(conn, "symbols", "test_lifecycle");
        if !has_lifecycle {
            self.limits
                .insert("Fixture metadata was unavailable.".into());
        }
        for path in valid {
            let mut ranges = self.actual.get(path).cloned().unwrap_or_default();
            for h in self.removed.iter().filter(|h| &h.path == path) {
                if h.annotation || h.inside_body {
                    ranges.push((h.before + 1, h.before + 1));
                } else {
                    self.limits
                        .insert("A removal could not be tied to a surviving declaration.".into());
                }
            }
            if ranges.is_empty() {
                self.limits
                    .insert("No verified new lines for part of the diff.".into());
            }
            for (first, last) in ranges {
                spans += 1;
                if spans > MAX_RESULT_LIMIT || budget.expired() {
                    self.limits.insert(
                        "Additional edit spans reached the 200-span or three-second limit.".into(),
                    );
                    return Ok(());
                }
                let candidates = subjects_at(conn, path, first, last, has_lifecycle)?;
                if candidates.len() > MAX_RESULT_LIMIT {
                    self.limits
                        .insert("Only 200 declarations were checked in a changed range.".into());
                }
                for (id, fixture) in candidates.into_iter().take(MAX_RESULT_LIMIT) {
                    if inspected.len() >= MAX_RESULT_LIMIT || budget.expired() {
                        self.limits.insert(
                            "Additional declarations reached their row or time limit.".into(),
                        );
                        return Ok(());
                    }
                    if !inspected.insert(id.clone()) {
                        continue;
                    }
                    let Some(subject) = queries::get_symbol_by_id(conn, &id)? else {
                        continue;
                    };
                    let Some(change) = self.subject_change(&subject) else {
                        continue;
                    };
                    if subject.is_test && !fixture || subject.test_container {
                        continue;
                    }
                    if fixture {
                        if budget.take().is_none() {
                            self.limits.insert(EXTRA_CUT.into());
                            return Ok(());
                        }
                        self.fixture_consumers(conn, &subject, &change, budget)?;
                        continue;
                    }
                    let component = subject.kind == "class" && subject.language == "razor";
                    if !component && !self.checked.contains(&id) {
                        let Some(remaining) = budget.take() else {
                            self.limits.insert(EXTRA_CUT.into());
                            return Ok(());
                        };
                        match reporter.report_within(&subject, remaining) {
                            Ok(report) => {
                                if unchecked_site_count(&report) > 0 {
                                    self.limits
                                        .insert("Some member references were not checked.".into());
                                }
                                self.record_target(conn, &subject, &report);
                            }
                            Err(_) => {
                                self.limits.insert("A changed member lookup failed.".into());
                            }
                        }
                    }
                    if matches!(subject.language.as_str(), "csharp" | "razor")
                        && (component
                            || matches!(
                                subject.kind.as_str(),
                                "property" | "field" | "method" | "constant"
                            ))
                    {
                        self.dotnet_owner(conn, &subject, &change, budget)?;
                    }
                }
            }
        }
        self.callers(ws, conn, depth, budget)
    }

    fn connect(&mut self, symbol: Symbol, origin: &Link) {
        let link = origin.through(Binding::Likely);
        if symbol.is_test {
            self.remember(&symbol.path, symbol.start_line);
            if self.links.len() < MAX_RESULT_LIMIT || self.links.contains_key(&symbol.symbol_id) {
                self.links.entry(symbol.symbol_id).or_default().push(link);
            } else {
                self.limits
                    .insert("Test evidence reached 200 identities.".into());
            }
        } else if !self.checked.contains(&symbol.symbol_id) {
            if let Some((_, paths)) = self
                .pending
                .iter_mut()
                .find(|(id, _)| id == &symbol.symbol_id)
            {
                paths.push(link);
            } else if self.pending.len() < MAX_RESULT_LIMIT {
                self.pending.push_back((symbol.symbol_id, vec![link]));
            } else {
                self.limits
                    .insert("Caller evidence reached 200 locations.".into());
            }
        }
    }

    fn fixture_consumers(
        &mut self,
        conn: &Connection,
        fixture: &Symbol,
        change: &Change,
        budget: &Budget,
    ) -> Result<(), QueryError> {
        if fixture.language != "python" {
            self.limits
                .insert("Lifecycle links depend on the test runner.".into());
            return Ok(());
        }
        let name = queries::declared_fixture_name(fixture.signature.as_deref().unwrap_or(""))
            .unwrap_or_else(|| fixture.name.clone());
        let path = fixture.path.replace('\\', "/");
        let root = path
            .strip_suffix("conftest.py")
            .filter(|dir| dir.is_empty() || dir.ends_with('/'));
        let mut stmt = conn.prepare(
            "SELECT DISTINCT t.symbol_id,t.path FROM symbols p JOIN symbols t ON t.symbol_id=p.parent_symbol_id
             WHERE p.name=?1 AND (p.kind='parameter' OR (p.kind='variable' AND json_valid(p.metadata_json) AND json_extract(p.metadata_json, '$.role')='parameter'))
             AND t.language='python' AND t.is_test=1 AND COALESCE(t.test_lifecycle,0)=0
             AND (t.path=?2 OR (?3 IS NOT NULL AND substr(t.path,1,length(?3))=?3))
             ORDER BY t.path,t.start_line LIMIT 201")?;
        let mut rows = stmt.query(params![name, path, root])?;
        let mut shadow = conn.prepare(
          "SELECT 1 FROM symbols s WHERE (s.name=?1 OR (s.signature LIKE '%fixture(%' AND instr(s.signature, ?1)>0)) AND s.language='python' AND s.symbol_id<>?2
           AND s.test_lifecycle=1 AND (s.path=?3 OR
             (s.path LIKE '%conftest.py' AND length(s.path)>=length(?4) AND substr(?3,1,length(s.path)-11)=substr(s.path,1,length(s.path)-11))) LIMIT 1")?;
        let mut seen = 0;
        while let Some(row) = rows.next()? {
            seen += 1;
            if seen > MAX_RESULT_LIMIT || budget.expired() {
                self.limits
                    .insert("Fixture users reached their row or time limit.".into());
                break;
            }
            let test_path = row.get::<_, String>(1)?;
            if shadow.exists(params![name, fixture.symbol_id, test_path, path])? {
                self.limits
                    .insert("A nearer fixture may override the edited fixture.".into());
                continue;
            }
            if let Some(test) = queries::get_symbol_by_id(conn, &row.get::<_, String>(0)?)? {
                self.connect(
                    test,
                    &Link {
                        change: change.clone(),
                        subject: name.clone(),
                        relation: "fixture",
                        binding: Binding::Likely,
                        hops: 0,
                    },
                );
            }
        }
        Ok(())
    }
}

fn subjects_at(
    conn: &Connection,
    path: &str,
    first: usize,
    last: usize,
    has_lifecycle: bool,
) -> Result<Vec<(String, bool)>, QueryError> {
    let lifecycle = if has_lifecycle {
        "COALESCE(test_lifecycle,0)<>0"
    } else {
        "0"
    };
    let mut statement = conn.prepare(&format!(
        "SELECT symbol_id,{lifecycle} FROM symbols
        WHERE path=?1 AND start_line<=?3 AND end_line>=?2 AND
        (kind IN ('function','method','constructor','field','property','constant','enum_member')
         OR (kind='class' AND language='razor'))
        ORDER BY start_line,end_line,symbol_id LIMIT 201",
    ))?;
    let rows = statement.query_map(params![path, first as i64, last as i64], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

impl EvidenceMap {
    fn dotnet_owner(
        &mut self,
        conn: &Connection,
        edited: &Symbol,
        change: &Change,
        budget: &mut Budget,
    ) -> Result<(), QueryError> {
        let parent;
        let owner = if edited.kind == "class" {
            edited
        } else {
            let Some(id) = &edited.parent_symbol_id else {
                return Ok(());
            };
            let Some(symbol) = queries::get_symbol_by_id(conn, id)? else {
                return Ok(());
            };
            parent = symbol;
            &parent
        };
        if !matches!(owner.kind.as_str(), "class" | "struct" | "record") {
            return Ok(());
        }
        let method = edited.kind == "method";
        let component = owner.language == "razor" || owner.path.ends_with(".razor.cs");
        if !component && !method && !matches!(edited.kind.as_str(), "field" | "property") {
            return Ok(());
        }
        if !queries::call_languages_compatible("csharp", &owner.language) {
            return Ok(());
        }
        if budget.take().is_none() {
            self.limits.insert(EXTRA_CUT.into());
            return Ok(());
        }
        if !unique_owner(conn, owner)? {
            self.limits
                .insert("Multiple declaring types could own a test reference.".into());
            return Ok(());
        }
        let namespace = namespace_of(conn, owner)?;
        if component {
            self.limits.insert(
                "Component use does not establish which rendered behavior a test exercises.".into(),
            );
        }
        let mut stmt = conn.prepare(
        "SELECT DISTINCT t.symbol_id,t.path,t.start_line FROM identifiers u JOIN symbols t ON t.symbol_id=u.containing_symbol_id
        WHERE u.name=?1 AND u.kind='type_usage' AND t.language='csharp' AND u.language='csharp'
          AND t.kind IN ('method','function')
          AND EXISTS(SELECT 1 FROM identifiers evidence WHERE evidence.containing_symbol_id=t.symbol_id
           AND evidence.path=u.path AND evidence.language=u.language AND evidence.start_line=u.start_line AND (
                (?2 AND evidence.kind='call' AND evidence.name=?3 AND evidence.start_byte=u.end_byte+2)
             OR (?4 AND evidence.kind='call' AND evidence.name IN ('RenderComponent','RenderComponentAsync','Render') AND evidence.end_byte+1=u.start_byte)
          ))
          AND (?2 OR ?5 OR EXISTS(SELECT 1 FROM identifiers member WHERE member.containing_symbol_id=t.symbol_id
              AND member.path=u.path AND member.kind='member_access' AND member.name=?6))
        ORDER BY t.path,t.start_line,t.symbol_id LIMIT 201")?;
        let enumeration = match edited.kind.as_str() {
            "method" => "GetMethods",
            "field" => "GetFields",
            "property" => "GetProperties",
            _ => "",
        };
        let mut rows = stmt.query(params![
            owner.name,
            !component,
            enumeration,
            component,
            edited.kind == "class",
            edited.name
        ])?;
        let mut seen = 0;
        while let Some(row) = rows.next()? {
            seen += 1;
            if seen > MAX_RESULT_LIMIT || budget.expired() {
                self.limits
                    .insert("Declaring type evidence reached its row or time limit.".into());
                break;
            }
            let Some(test) = queries::get_symbol_by_id(conn, &row.get::<_, String>(0)?)? else {
                continue;
            };
            if !in_scope(conn, &test, namespace.as_deref(), owner)? {
                self.limits
                    .insert("The namespace of a declaring type could not be verified.".into());
                continue;
            }
            self.connect(
                test,
                &Link {
                    change: change.clone(),
                    subject: owner.name.clone(),
                    relation: "owner",
                    binding: Binding::Likely,
                    hops: 0,
                },
            );
        }
        Ok(())
    }
}

fn unique_owner(conn: &Connection, owner: &Symbol) -> Result<bool, QueryError> {
    let mut query = conn.prepare("SELECT path,language FROM symbols WHERE name=?1 AND symbol_id<>?2
        AND kind IN ('class','struct','record','interface','enum') AND language IN ('csharp','razor') LIMIT 2")?;
    let mut rows = query.query(params![owner.name, owner.symbol_id])?;
    let Some(other) = rows.next()? else {
        return Ok(true);
    };
    let other_path = other.get::<_, String>(0)?.replace('\\', "/");
    let paired = owner.language == "csharp"
        && other.get::<_, String>(1)? == "razor"
        && owner
            .signature
            .as_deref()
            .is_some_and(|s| s.split_whitespace().any(|w| w == "partial"))
        && owner.path.replace('\\', "/") == format!("{other_path}.cs");
    Ok(paired && rows.next()?.is_none())
}

fn namespace_of(conn: &Connection, symbol: &Symbol) -> Result<Option<String>, QueryError> {
    let mut parent = symbol.parent_symbol_id.clone();
    let mut parts = Vec::new();
    for _ in 0..20 {
        let Some(id) = parent else {
            parts.reverse();
            return Ok((!parts.is_empty()).then(|| parts.join(".")));
        };
        let Some(row) = queries::get_symbol_by_id(conn, &id)? else {
            return Ok(None);
        };
        if row.kind == "namespace" {
            parts.push(row.name);
        }
        parent = row.parent_symbol_id;
    }
    Ok(None)
}

fn in_scope(
    conn: &Connection,
    test: &Symbol,
    namespace: Option<&str>,
    owner: &Symbol,
) -> Result<bool, QueryError> {
    let test_ns = namespace_of(conn, test)?;
    let Some(namespace) = namespace else {
        return Ok(owner.language == "csharp" && test_ns.is_none());
    };
    if test_ns.as_deref().is_some_and(|ns| {
        ns == namespace
            || ns
                .strip_prefix(namespace)
                .is_some_and(|rest| rest.starts_with('.'))
    }) {
        return Ok(true);
    }
    let imported = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM symbols WHERE path=?1 AND kind='import'
        AND (signature=?2 OR signature=?2||';'))",
        params![test.path, format!("using {namespace}")],
        |r| r.get(0),
    )?;
    Ok(imported)
}

impl EvidenceMap {
    pub(super) fn previous_values(
        &mut self,
        ws: &Workspace,
        conn: &Connection,
        previous: &mut crate::edit_check::PreviousFiles,
        path: &str,
        ranges: &[(usize, usize)],
        budget: &mut Budget,
    ) -> Result<(), QueryError> {
        if !conn
            .prepare("SELECT 1 FROM symbols WHERE path=?1 AND kind='property'")?
            .exists([path])?
        {
            return Ok(());
        }
        if !self.removed.iter().any(|h| h.path == path) {
            let mut changed_field = conn.prepare(
                "SELECT 1 FROM symbols v JOIN symbols c ON c.symbol_id=v.parent_symbol_id
                 WHERE v.path=?1 AND v.kind='variable' AND c.kind='class'
                 AND v.start_line BETWEEN ?2 AND ?3",
            )?;
            let mut relevant = false;
            for &(start, end) in self
                .actual
                .get(path)
                .into_iter()
                .flatten()
                .take(MAX_RESULT_LIMIT)
            {
                if changed_field.exists(params![path, start as i64, end as i64])? {
                    relevant = true;
                    break;
                }
            }
            if !relevant {
                return Ok(());
            }
        }
        if budget.take().is_none() {
            self.limits.insert(EXTRA_CUT.into());
            return Ok(());
        }
        let readers = previous.read(ws, path, |old| {
            let mut stmt = old.prepare("SELECT c.name,v.name,g.name,v.start_line,v.signature FROM symbols v
                JOIN symbols c ON c.symbol_id=v.parent_symbol_id AND c.kind='class' AND c.parent_symbol_id IS NULL
                JOIN symbols g ON g.parent_symbol_id=c.symbol_id AND g.kind='property'
                JOIN identifiers i ON i.path=v.path AND i.containing_symbol_id=g.symbol_id AND i.name=v.name
                WHERE v.path=?1 AND v.kind='variable' AND i.kind='member_access'
                AND json_extract(i.metadata_json,'$.receiver')='self' AND json_extract(i.metadata_json,'$.access')='read'
                AND (SELECT count(*) FROM symbols WHERE path=v.path AND name=c.name AND kind='class')=1
                LIMIT 201")?;
            stmt.query_map([path], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? as usize,
                    r.get::<_,Option<String>>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
        });
        let Ok(Some(readers)) = readers else {
            self.limits
                .insert("Earlier Python attributes could not be checked.".into());
            return Ok(());
        };
        if readers.len() > MAX_RESULT_LIMIT {
            self.limits.insert(EXTRA_CUT.into());
            return Ok(());
        }
        let mut find = conn.prepare("SELECT g.symbol_id FROM symbols c JOIN symbols g ON g.parent_symbol_id=c.symbol_id
           JOIN identifiers i ON i.path=c.path AND i.containing_symbol_id=g.symbol_id AND i.name=?3
           WHERE c.path=?1 AND c.kind='class' AND c.name=?2 AND c.parent_symbol_id IS NULL
           AND g.name=?4 AND g.kind='property' AND i.kind='member_access'
           AND json_extract(i.metadata_json,'$.receiver')='self' AND json_extract(i.metadata_json,'$.access')='read'
           AND (NOT EXISTS(SELECT 1 FROM symbols WHERE parent_symbol_id=c.symbol_id AND name=?3)
              OR ((SELECT count(*) FROM symbols WHERE parent_symbol_id=c.symbol_id AND name=?3)=1
              AND EXISTS(SELECT 1 FROM symbols WHERE parent_symbol_id=c.symbol_id AND name=?3
              AND kind='variable' AND signature<>?5 AND start_line=?6)))
           AND (SELECT count(*) FROM symbols WHERE path=c.path AND name=c.name AND kind='class')=1 LIMIT 2")?;
        for (owner, field, getter, line, signature) in readers {
            if !ranges.iter().any(|&(a, b)| a <= line && line <= b) {
                continue;
            }
            let ids = find
                .query_map(
                    params![path, owner, field, getter, signature, line as i64],
                    |r| r.get::<_, String>(0),
                )?
                .collect::<Result<Vec<_>, _>>()?;
            if self.pending.len() >= MAX_RESULT_LIMIT || budget.expired() {
                self.limits.insert(EXTRA_CUT.into());
                break;
            }
            if let [id] = ids.as_slice() {
                self.pending.push_back((
                    id.clone(),
                    vec![Link {
                        change: Change {
                            path: path.into(),
                            line,
                            side: "head",
                        },
                        subject: field,
                        relation: "caller",
                        binding: Binding::Proven,
                        hops: 1,
                    }],
                ));
            }
        }
        Ok(())
    }
}

impl EvidenceMap {
    pub(super) fn dispatch_values(
        &mut self,
        ws: &Workspace,
        conn: &Connection,
        previous: &mut crate::edit_check::PreviousFiles,
        path: &str,
        ranges: &[(usize, usize)],
        budget: &mut Budget,
    ) -> Result<(), QueryError> {
        let mut stmt = conn.prepare(
            "SELECT table_var.name,entry.key,entry.value ->> '$.value',entry.value ->> '$.line',i.containing_symbol_id,
                    json_extract(i.metadata_json,'$.dispatch_parameter.position'),entry.value ->> '$.end'
             FROM symbols table_var
             JOIN json_each(table_var.metadata_json,'$.dispatch_entries') entry
             JOIN identifiers i ON i.path=table_var.path AND i.name=table_var.name
             WHERE table_var.path=?1 AND table_var.kind='variable' AND table_var.parent_symbol_id IS NULL
             AND json_extract(i.metadata_json,'$.dispatch_parameter.position') IS NOT NULL
             AND (SELECT count(*) FROM symbols WHERE path=?1 AND name=table_var.name)=1
             LIMIT 201")?;
        let entries = stmt
            .query_map([path], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? as usize,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)? as usize,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        if entries.is_empty() {
            return Ok(());
        }
        if entries.len() > MAX_RESULT_LIMIT || budget.take().is_none() {
            self.limits.insert(EXTRA_CUT.into());
            return Ok(());
        }
        let changed = previous.read(ws, path, |old| {
            let mut before=old.prepare("SELECT e.value ->> '$.value',e.value ->> '$.line',e.value ->> '$.end' FROM symbols t JOIN json_each(t.metadata_json,'$.dispatch_entries') e
                WHERE t.path=?1 AND t.name=?2 AND t.parent_symbol_id IS NULL AND t.kind='variable' AND e.key=?3 LIMIT 2")?;
            let mut changed = Vec::new();
            for (table, key, value, line, id, position,end) in entries {
                let Some(line)=self
                    .actual
                    .get(path)
                    .and_then(|rs| rs.iter().find_map(|&(a, b)| (a <= end && line <= b).then_some(line.max(a))))
                else {
                    continue;
                };
                let values = before
                    .query_map(params![path, table, key], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize,r.get::<_,i64>(2)? as usize))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                if let [(previous, start,end)] = values.as_slice()
                    && previous != &value
                    && ranges.iter().any(|&(a, b)| a <= *end && *start <= b)
                {
                    changed.push((key, line, id, position));
                }
            }
            Ok(changed)
        });
        let Ok(Some(changed)) = changed else {
            self.limits
                .insert("Earlier dispatch values could not be checked.".into());
            return Ok(());
        };
        let mut reporter = ImpactReporter::new(conn, &ws.root);
        for (key, line, id, position) in changed {
            let Some(dispatch) = queries::get_symbol_by_id(conn, &id)? else {
                continue;
            };
            let Some(remaining) = budget.take() else {
                self.limits.insert(EXTRA_CUT.into());
                break;
            };
            let mut report = reporter.report_within(&dispatch, remaining)?;
            if unchecked_site_count(&report) > 0 {
                self.limits
                    .insert("Some dispatch callers were not checked.".into());
            }
            let mut argument = conn.prepare("SELECT json_extract(metadata_json,?5) FROM identifiers
               WHERE path=?1 AND containing_symbol_id=?2 AND start_line=?3 AND name=?4 AND kind='call' LIMIT 2")?;
            let mut matched = HashSet::new();
            for site in &report.sites {
                if site.label != crate::models::SiteLabel::Proven {
                    continue;
                }
                let Some(start) = site.site.start_line else {
                    continue;
                };
                let values = argument
                    .query_map(
                        params![
                            site.site.path,
                            site.site.from_symbol_id,
                            start as i64,
                            dispatch.name,
                            format!("$.literal_arguments.\"{position}\"")
                        ],
                        |r| r.get::<_, Option<String>>(0),
                    )?
                    .collect::<Result<Vec<_>, _>>()?;
                if matches!(values.as_slice(),[Some(v)] if v==&key) {
                    matched.insert(site.site.from_symbol_id.clone());
                }
            }
            report
                .sites
                .retain(|s| matched.contains(&s.site.from_symbol_id));
            report.tests.retain(|t| matched.contains(&t.symbol_id));
            self.record_report(
                &report,
                &[Link {
                    change: Change {
                        path: path.into(),
                        line,
                        side: "worktree",
                    },
                    subject: key,
                    relation: "caller",
                    binding: Binding::Proven,
                    hops: 1,
                }],
            );
        }
        Ok(())
    }
}
