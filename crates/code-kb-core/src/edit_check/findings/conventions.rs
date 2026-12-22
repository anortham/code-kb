//! A new member can inherit a convention only from peers present at the base.
use super::{
    Candidate, ComparedFile, FileMarkers, Finding, FindingDisposition, FindingEvidence,
    FindingKind, Marker, RevisionSide, Row, marker_name, subject,
};
use crate::edit_check::{Budget, Key, is_attribute_write};
use crate::formatters::display_kind;
use std::collections::{HashMap, HashSet};

#[derive(PartialEq, Eq, Hash)]
struct Group<'a> {
    language: &'a str,
    owner: &'a [String],
    kind: &'a str,
    shown_kind: &'a str,
    visibility: Option<&'a str>,
}

fn group(row: &Row) -> Group<'_> {
    Group {
        language: &row.symbol.language,
        owner: &row.parents,
        kind: &row.symbol.kind,
        shown_kind: display_kind(&row.symbol),
        visibility: row.symbol.visibility.as_deref(),
    }
}

pub(super) struct History<'a> {
    removed: HashSet<(&'a str, &'a str)>,
    bodies: HashSet<&'a str>,
    pub hints: Vec<Candidate<'a>>,
}

impl<'a> History<'a> {
    pub fn new(files: &[&'a ComparedFile]) -> Self {
        let mut removed = HashSet::new();
        let mut bodies = HashSet::new();
        for file in files {
            for &index in &file.pairing.removed {
                let symbol = &file.before[index].symbol;
                removed.insert((symbol.kind.as_str(), symbol.name.as_str()));
                if let Some(hash) = symbol.body_hash.as_deref().filter(|hash| !hash.is_empty()) {
                    bodies.insert(hash);
                }
            }
        }
        Self {
            removed,
            bodies,
            hints: Vec::new(),
        }
    }

    fn possibly_moved(&self, row: &Row) -> bool {
        self.removed
            .contains(&(row.symbol.kind.as_str(), row.symbol.name.as_str()))
            || row
                .symbol
                .body_hash
                .as_deref()
                .is_some_and(|body| self.bodies.contains(body))
    }

    pub fn compare(
        &mut self,
        file: &'a ComparedFile,
        sides: Sides<'_, 'a>,
        budget: &Budget,
        slots: usize,
    ) {
        let Some(base_path) = file.changed.base_path.as_ref() else {
            return;
        };
        let mut peers = HashMap::<Group<'_>, Vec<&Row>>::new();
        for row in &file.before {
            if !is_attribute_write(row) {
                peers.entry(group(row)).or_default().push(row);
            }
        }
        for new in &file.after {
            if self.hints.len() > slots || budget.spent() {
                break;
            }
            if is_attribute_write(new) || self.possibly_moved(new) {
                continue;
            }
            let key = new.key();
            if sides.old.contains_key(&key) || !matches!(sides.new.get(&key), Some(Some(_))) {
                continue;
            }
            let Some(group) = peers.get(&group(new)).filter(|rows| rows.len() >= 3) else {
                continue;
            };
            let Some(markers) = sides.before.get(&group[0].symbol.symbol_id) else {
                continue;
            };
            let mut evidence = Vec::new();
            let mut coverage = Vec::new();
            for (marker, name) in markers {
                if marker.routing_name()
                    || sides.has_marker(new, marker)
                    || !sides.unanimous(new, group, marker)
                {
                    continue;
                }
                let Some(label) = marker_name(marker, name, &new.symbol.language) else {
                    continue;
                };
                if evidence.len() == super::MAX_EVIDENCE {
                    coverage.push("Additional shared markers were folded.".into());
                    break;
                }
                let count = group.len();
                let visibility = new
                    .symbol
                    .visibility
                    .as_deref()
                    .map_or(String::new(), |v| format!("{v} "));
                evidence.push(FindingEvidence {
                    path: base_path.clone(),
                    line: group[0].symbol.start_line,
                    side: RevisionSide::Base,
                    reason: format!("{count} of {count} pre-existing {visibility}{} peers carry {label}. The addition lacks it.", display_kind(&new.symbol)),
                });
            }
            if evidence.is_empty() {
                continue;
            }
            coverage.push("A local convention is a hint. Verify the intended contract.".into());
            self.hints.push(Candidate {
                finding: Finding {
                    kind: FindingKind::MissingConvention,
                    disposition: FindingDisposition::Review,
                    subject: subject(&file.after, new),
                    before: None,
                    after: None,
                    path: file.changed.path.clone(),
                    line: new.symbol.start_line,
                    side: RevisionSide::Current,
                    evidence,
                    tests: Vec::new(),
                    coverage,
                },
                target: &new.symbol,
                descriptor: None,
                unconfirmed: Vec::new(),
            });
        }
    }
}

pub(super) struct Sides<'m, 'a> {
    pub old: &'m HashMap<Key, Option<&'a Row>>,
    pub new: &'m HashMap<Key, Option<&'a Row>>,
    pub before: &'m FileMarkers,
    pub after: &'m FileMarkers,
}

impl Sides<'_, '_> {
    fn has_marker(&self, row: &Row, marker: &Marker) -> bool {
        self.after
            .get(&row.symbol.symbol_id)
            .is_some_and(|set| set.contains_key(marker))
    }

    fn unanimous(&self, target: &Row, peers: &[&Row], marker: &Marker) -> bool {
        peers.iter().all(|old| {
            let key = old.key();
            let Some(Some(current)) = self.new.get(&key) else {
                return false;
            };
            matches!(self.old.get(&key), Some(Some(_)))
                && old.symbol.parent_symbol_id == peers[0].symbol.parent_symbol_id
                && current.symbol.parent_symbol_id == target.symbol.parent_symbol_id
                && group(old) == group(current)
                && self
                    .before
                    .get(&old.symbol.symbol_id)
                    .is_some_and(|set| set.contains_key(marker))
                && self.has_marker(current, marker)
        })
    }
}
