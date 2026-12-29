// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Extra scalar spans for editor refactorings. Normal project loading skips this pass.
use super::{ConfigFrontend, ProjectConfig, SourceFile, cfs, domain, toml_input, yaml_input};
use crate::{DiagnosticLocation, Result};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use std::fmt;
use toml::Spanned;

pub(crate) struct Scalar {
    pub key: String,
    pub value: String,
    pub at: DiagnosticLocation,
}

pub(crate) fn parse_editor(
    source: &SourceFile<'_>,
    parser: &dyn ConfigFrontend,
) -> Result<(ProjectConfig, Vec<Scalar>)> {
    let mut scalars = Vec::new();
    let config = match parser.descriptor().id {
        "cfs" => domain::editor_document(
            source,
            cfs::syntax::parse(source)?,
            Some(&mut scalars),
            false,
        )?,
        "yaml" => domain::editor_document(
            source,
            yaml_input::syntax::parse(source)?,
            Some(&mut scalars),
            false,
        )?,
        _ => {
            let config = toml_input::TomlFrontend.parse(source)?.config;
            let tree = toml::from_str::<Tree>(source.text()).map_err(|error| {
                crate::ConfigForgeError::ParseProject {
                    import_chain: None,
                    path: source.path.to_owned(),
                    source: error,
                }
            })?;
            tree.collect(source, "", &mut scalars);
            config
        }
    };
    Ok((config, scalars))
}

// Retain TOML spans before deserialization flattens inline tables and arrays.
enum Tree {
    Text(String),
    Map(Vec<(Spanned<String>, Spanned<Tree>)>),
    List(Vec<Spanned<Tree>>),
    Other,
}

impl Tree {
    fn name(&self) -> Option<&str> {
        let Self::Map(entries) = self else {
            return None;
        };
        entries.iter().find_map(|(k, v)| match v.get_ref() {
            Self::Text(name) if k.get_ref() == "name" => Some(name.as_str()),
            _ => None,
        })
    }

    fn collect(&self, source: &SourceFile<'_>, path: &str, out: &mut Vec<Scalar>) {
        let visit = |key: String, v: &Spanned<Tree>, out: &mut Vec<Scalar>| {
            if let Tree::Text(value) = v.get_ref() {
                out.push(Scalar {
                    key,
                    value: value.clone(),
                    at: source.location(v.span()),
                });
            } else {
                v.get_ref().collect(source, &key, out)
            }
        };
        match self {
            Self::Map(entries) => {
                for (key, value) in entries {
                    let name = key.get_ref();
                    if path.ends_with("/where") {
                        out.push(Scalar {
                            key: format!("{path}/$key"),
                            value: name.clone(),
                            at: source.location(key.span()),
                        });
                    }
                    let child = if path.is_empty() {
                        name.clone()
                    } else {
                        format!("{path}/{name}")
                    };
                    visit(child, value, out);
                }
            }
            Self::List(items) => {
                for (i, v) in items.iter().enumerate() {
                    let named = matches!(
                        path.rsplit('/').next(),
                        Some(
                            "tables"
                                | "structs"
                                | "fields"
                                | "fragments"
                                | "indexes"
                                | "asset_kinds"
                        )
                    );
                    let part = if named { v.get_ref().name() } else { None };
                    let key = match part {
                        Some(n) => format!("{path}/{n}"),
                        None => format!("{path}/{i}"),
                    };
                    visit(key, v, out);
                }
            }
            _ => {}
        }
    }
}

struct Reader;
impl<'de> Deserialize<'de> for Tree {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        d.deserialize_any(Reader)
    }
}
impl<'de> Visitor<'de> for Reader {
    type Value = Tree;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a TOML value")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Tree, A::Error> {
        let mut values = vec![];
        while let Some(entry) = map.next_entry()? {
            values.push(entry)
        }
        Ok(Tree::Map(values))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Tree, A::Error> {
        let mut values = vec![];
        while let Some(value) = seq.next_element()? {
            values.push(value)
        }
        Ok(Tree::List(values))
    }
    fn visit_str<E: de::Error>(self, s: &str) -> std::result::Result<Tree, E> {
        Ok(Tree::Text(s.into()))
    }
    fn visit_bool<E: de::Error>(self, _: bool) -> std::result::Result<Tree, E> {
        Ok(Tree::Other)
    }
    fn visit_i64<E: de::Error>(self, _: i64) -> std::result::Result<Tree, E> {
        Ok(Tree::Other)
    }
    fn visit_u64<E: de::Error>(self, _: u64) -> std::result::Result<Tree, E> {
        Ok(Tree::Other)
    }
    fn visit_f64<E: de::Error>(self, _: f64) -> std::result::Result<Tree, E> {
        Ok(Tree::Other)
    }
}
