// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod assets;
mod checks;
mod lookup;

use super::{Module, Uri, Workspace};
use crate::cli::lsp::members::{Site, Space};
use lsp_types::{Position, Range};
use std::collections::{BTreeMap, HashMap, HashSet};

impl Space {
    fn parent(&self) -> Option<(Self, &str)> {
        match self {
            Space::Index(t) => Some((Space::Table, t.as_str())),
            Space::Field(key) | Space::Relation(key) => {
                let mut parts = key.split('/');
                let kind = if parts.next() == Some("tables") {
                    Space::Table
                } else {
                    Space::Type
                };
                parts.next().map(|name| (kind, name))
            }
            _ => None,
        }
    }
}

pub(super) struct Bindings<'a> {
    sites: Vec<(&'a Uri, Site)>,
    implicit: HashSet<(String, String)>,
    children: HashMap<(String, String), String>,
}

impl<'a> Bindings<'a> {
    pub fn collect(modules: &BTreeMap<&'a Uri, &Module>, ws: &Workspace) -> Self {
        let mut result = Self {
            sites: vec![],
            implicit: HashSet::new(),
            children: HashMap::new(),
        };
        // Resolve each step where the field or fragment was declared. A
        // transitive import alone does not make a struct visible there.
        for (&uri, m) in modules {
            for (key, child) in &m.schema.children {
                if let Some(ty) = child.strip_prefix("structs/") {
                    let mut matches = std::iter::once(uri)
                        .chain(ws.edges.get(uri).into_iter().flatten())
                        .filter_map(|u| modules.get(u)?.by_name.get(ty));
                    if !matches!(matches.next(), Some(Some(_))) || matches.next().is_some() {
                        continue;
                    }
                }
                result.children.insert(key.clone(), child.clone());
            }
            result.implicit.extend(m.schema.implicit.keys().cloned());
        }
        for (&uri, m) in modules {
            for d in &m.definitions {
                result.sites.push((
                    uri,
                    Site {
                        space: Space::Type,
                        name: d.name.clone(),
                        range: Some(d.range),
                        declaration: true,
                    },
                ));
            }
            for u in &m.usages {
                result.sites.push((
                    uri,
                    Site {
                        space: Space::Type,
                        name: u.name.clone(),
                        range: Some(u.range),
                        declaration: false,
                    },
                ));
            }
            for s in &m.schema.sites {
                if let Space::Field(owner) = &s.space
                    && !s.declaration
                {
                    result.path(uri, owner.clone(), s);
                } else {
                    result.sites.push((uri, s.clone()));
                }
            }
        }
        result
    }

    fn path(&mut self, uri: &'a Uri, mut owner: String, s: &Site) {
        let mut offset = 0;
        for part in s.name.split('.') {
            let name = part.trim_end_matches("[]");
            let range = s.range.map(|r| {
                let start = Position::new(r.start.line, r.start.character + offset);
                Range::new(
                    start,
                    Position::new(
                        start.line,
                        start.character + name.encode_utf16().count() as u32,
                    ),
                )
            });
            self.sites.push((
                uri,
                Site {
                    space: Space::Field(owner.clone()),
                    name: name.into(),
                    range,
                    declaration: false,
                },
            ));
            let Some(child) = self.children.get(&(owner, name.into())) else {
                break;
            };
            owner = child.clone();
            offset += part.encode_utf16().count() as u32 + 1;
        }
    }

    pub fn at(&self, uri: &Uri, p: Position) -> Option<&Site> {
        self.sites
            .iter()
            .find(|(file, s)| *file == uri && s.range.is_some_and(|r| r.start <= p && p < r.end))
            .map(|(_, s)| s)
    }

    pub fn conflicts(&self, space: &Space, old: &str, new: &str) -> bool {
        let implicit =
            |owner: &String, name: &str| self.implicit.contains(&(owner.clone(), name.into()));
        if let Space::Field(owner) = space
            && self.children.contains_key(&(owner.clone(), new.into()))
        {
            return true;
        }
        if let Space::Relation(owner) = space
            && implicit(owner, new)
        {
            return true;
        }
        self.sites.iter().any(|(_, site)| {
            let same_relation = matches!((space, &site.space),
                (Space::Field(a), Space::Relation(b)) if a == b && implicit(a, old));
            site.name == new && (&site.space == space || same_relation)
        })
    }

    fn unique(&self, space: &Space, name: &str) -> Option<&'a Uri> {
        let mut found = self
            .sites
            .iter()
            .filter(|(_, s)| s.declaration && &s.space == space && s.name == name);
        let owner = found.next()?.0;
        found.next().is_none().then_some(owner)
    }

    pub fn ranges(
        &self,
        ws: &Workspace,
        space: &Space,
        name: &str,
    ) -> Option<BTreeMap<Uri, Vec<Range>>> {
        let owner = self.unique(space, name)?;
        // An explicit relation must not shadow the default name of a field FK.
        if let Space::Field(key) | Space::Relation(key) = space
            && self.implicit.contains(&(key.clone(), name.into()))
            && self.sites.iter().any(|(_, site)| {
                site.declaration && site.name == name && site.space == Space::Relation(key.clone())
            })
        {
            return None;
        }
        if let Some((kind, parent)) = space.parent()
            && self.unique(&kind, parent)? != owner
        {
            return None;
        }
        // A target condition may refer to another table. Nested struct fields
        // instead follow the type of the preceding path segment.
        let direct = matches!(
            space,
            Space::Type | Space::Table | Space::Asset | Space::Index(_)
        ) || matches!(space, Space::Field(key) if key.starts_with("tables/"));
        let mut ranges = BTreeMap::<Uri, Vec<Range>>::new();
        for (file, s) in &self.sites {
            if &s.space != space || s.name != name {
                continue;
            }
            if *file != owner && direct && !ws.edges.get(*file)?.contains(owner) {
                return None;
            }
            ranges.entry((*file).clone()).or_default().push(s.range?);
        }
        for list in ranges.values_mut() {
            list.sort_by_key(|r| r.start);
            list.dedup();
        }
        Some(ranges)
    }
}
