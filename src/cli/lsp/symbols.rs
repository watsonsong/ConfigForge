// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Extract ranges from the same declaration keys that drive CLI visibility checks.
use super::{document, members};
use crate::{
    CfsFrontend, ConfigFrontend, ProjectConfig, SourceFile, TomlFrontend, YamlFrontend,
    frontend::{editor_tokens, type_references},
};
use lsp_types::{Position, Range, SymbolKind};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub(super) struct Definition {
    pub name: String,
    pub range: Range,
    pub kind: SymbolKind,
    pub description: String,
}

pub(super) struct Usage {
    pub name: String,
    pub range: Range,
}

#[derive(Default)]
pub(super) struct Module {
    pub schema: members::Index,
    pub imports: Vec<PathBuf>,
    pub definitions: Vec<Definition>,
    pub by_name: std::collections::HashMap<String, Option<usize>>,
    pub usages: Vec<Usage>,
    pub members: Vec<(Range, SymbolKind)>,
    pub enum_values: Vec<(String, String, Range)>,
    pub diagnostics: Vec<Value>,
    pub invalid: bool,
    pub incomplete_ranges: bool,
    pub digest: [u8; 32],
}

pub(super) fn frontend(path: &Path) -> Option<&'static dyn ConfigFrontend> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "yaml" | "yml" => Some(&YamlFrontend),
        "toml" => Some(&TomlFrontend),
        "cfs" => Some(&CfsFrontend),
        _ => None,
    }
}

pub(super) struct Positions<'a> {
    lines: Vec<&'a str>,
    cfs: bool,
    config: &'a ProjectConfig,
}

impl Positions<'_> {
    pub(super) fn display_type(&self, ty: &str) -> String {
        if !self.cfs {
            return ty.into();
        }
        match crate::meta::list_element_type_name(ty) {
            Some(element) => format!("list<{}>", crate::frontend::cfs_scalar(element)),
            None => crate::frontend::cfs_scalar(ty).into(),
        }
    }
    pub(super) fn field_type_range(&self, key: &str, ty: &str) -> Option<Range> {
        let spelling = if self.cfs {
            crate::frontend::cfs_scalar(crate::meta::list_element_type_name(ty).unwrap_or(ty))
        } else {
            ty
        };
        self.range(key, spelling, 0)
    }

    pub(super) fn range(&self, key: &str, name: &str, occurrence: usize) -> Option<Range> {
        let location = self.config.declaration_sources.get(key)?.get(occurrence)?;
        self.locate(location, name, true)
    }

    pub(super) fn locate(
        &self,
        location: &crate::DiagnosticLocation,
        name: &str,
        ty: bool,
    ) -> Option<Range> {
        let line = location.source_row_number?.checked_sub(1)?;
        let content = *self.lines.get(line)?;
        let index = content
            .char_indices()
            .nth(location.source_column_number?.checked_sub(1)?)?
            .0;
        let raw = &content[index..];
        // The TOML and YAML frontends mark the opening quote, if present.
        let value = raw.strip_prefix(['"', '\'']).unwrap_or(raw);
        let scalar = if ty {
            value.strip_prefix("list<").unwrap_or(value).trim_start()
        } else {
            value
        };
        if !scalar.starts_with(name) {
            return None;
        }
        let start = content[..content.len() - scalar.len()]
            .encode_utf16()
            .count() as u32;
        Some(Range::new(
            Position::new(line as u32, start),
            Position::new(line as u32, start + name.encode_utf16().count() as u32),
        ))
    }
}

impl Module {
    pub fn parse(path: &Path, text: &str, cfs: bool) -> Self {
        let source = SourceFile::new(path, text);
        let parser: &dyn ConfigFrontend = if cfs {
            &CfsFrontend
        } else {
            let Some(parser) = frontend(path) else {
                return Self::default();
            };
            parser
        };
        let (config, scalars) = match crate::frontend::parse_editor(&source, parser) {
            Ok(parsed) => parsed,
            Err(error) => {
                return Self {
                    invalid: true,
                    diagnostics: if cfs {
                        document::diagnostics(text, error)
                    } else {
                        vec![]
                    },
                    imports: if cfs {
                        incomplete_imports(text)
                    } else {
                        import_header(parser, path, text)
                    },
                    ..Self::default()
                };
            }
        };
        let pos = Positions {
            cfs: cfs
                || path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("cfs")),
            lines: text.split('\n').collect(),
            config: &config,
        };
        let mut result = Self {
            schema: members::Index::build(&pos, &config, &scalars),
            digest: Sha256::digest(text.as_bytes()).into(),
            ..Self::default()
        };
        for (i, en) in config.enums.iter().enumerate() {
            for (j, v) in en.values.iter().enumerate() {
                let key = format!("enums/{}/values/{}", en.name, v.name);
                let range = pos.range(&key, &v.name, 0).or_else(|| {
                    let toml = format!("enums/{i}/values/{j}/name");
                    let named = format!("{key}/name");
                    let scalar = scalars
                        .iter()
                        .find(|s| (s.key == toml || s.key == named) && s.value == v.name)?;
                    pos.locate(&scalar.at, &v.name, false)
                });
                if let Some(range) = range {
                    if cfs {
                        result.members.push((range, SymbolKind::ENUM_MEMBER));
                    }
                    result
                        .enum_values
                        .push((en.name.clone(), v.name.clone(), range));
                }
            }
        }
        let mut occurrences = std::collections::HashMap::new();
        let mut define = |key: String, name: &str, kind, summary: String, desc: &Option<String>| {
            let count = occurrences.entry(key.clone()).or_insert(0);
            if let Some(range) = pos.range(&key, name, *count) {
                let description = match desc {
                    Some(doc) => format!("{summary}\n{doc}"),
                    None => summary,
                };
                result.definitions.push(Definition {
                    name: name.into(),
                    range,
                    kind,
                    description,
                });
            } else {
                result.incomplete_ranges = true;
            }
            *count += 1;
        };
        for d in &config.enums {
            let values = d
                .values
                .iter()
                .map(|v| v.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            define(
                format!("enums/{}", d.name),
                &d.name,
                SymbolKind::ENUM,
                format!("enum {} {{ {values} }}", d.name),
                &d.desc,
            );
        }
        for d in &config.structs {
            let fields = d
                .fields
                .iter()
                .map(|f| format!("{}: {}", f.name, pos.display_type(&f.field_type)))
                .collect::<Vec<_>>()
                .join("; ");
            define(
                format!("structs/{}", d.name),
                &d.name,
                SymbolKind::STRUCT,
                format!("struct {} {{ {fields} }}", d.name),
                &d.desc,
            );
        }
        type_references(&config, |name, key| {
            if let Some(range) = pos.range(key, name, 0) {
                result.usages.push(Usage {
                    name: name.into(),
                    range,
                });
            } else {
                result.incomplete_ranges = true;
            }
        });
        for (i, d) in result.definitions.iter().enumerate() {
            result
                .by_name
                .entry(d.name.clone())
                .and_modify(|slot| *slot = None)
                .or_insert(Some(i));
        }
        result.imports = config.imports;
        result
    }

    pub fn symbols(&self) -> Value {
        Value::Array(
            self.definitions
                .iter()
                .map(|d| {
                    json!({
                        "name":d.name,"kind":d.kind,"range":d.range,"selectionRange":d.range
                    })
                })
                .collect(),
        )
    }

    pub fn name_at(&self, p: Position) -> Option<&str> {
        let hit = |r: Range| r.start <= p && p < r.end;
        self.definitions
            .iter()
            .find(|d| hit(d.range))
            .map(|d| d.name.as_str())
            .or_else(|| {
                self.usages
                    .iter()
                    .find(|u| hit(u.range))
                    .map(|u| u.name.as_str())
            })
    }
}

// Retain a valid leading import section when the following YAML/TOML is unfinished.
fn import_header(parser: &dyn ConfigFrontend, path: &Path, text: &str) -> Vec<PathBuf> {
    let mut lines = text.split_inclusive('\n').enumerate().filter(|(_, line)| {
        let s = line.trim_start();
        !s.is_empty() && !s.starts_with('#')
    });
    let Some((first, line)) = lines.next() else {
        return vec![];
    };
    if !line.trim_start().starts_with("imports") {
        return vec![];
    }
    let end = lines
        .find(|(_, line)| !line.starts_with(char::is_whitespace) && !line.starts_with(['-', ']']))
        .map(|(idx, _)| idx)
        .unwrap_or(text.lines().count());
    let header = text
        .lines()
        .skip(first)
        .take(end - first)
        .collect::<Vec<_>>()
        .join("\n");
    parser
        .parse(&SourceFile::new(path, &header))
        .map(|p| p.config.imports)
        .unwrap_or_default()
}

// Only complete import statements at top level participate during incomplete edits.
fn incomplete_imports(text: &str) -> Vec<PathBuf> {
    let mut result = vec![];
    let mut depth = 0usize;
    for words in editor_tokens(text).windows(3) {
        match words[0] {
            "{" => depth += 1,
            "}" => depth = depth.saturating_sub(1),
            "import" if depth == 0 && words[2] == ";" => {
                if let Ok(path) = serde_json::from_str::<String>(words[1]) {
                    result.push(PathBuf::from(path));
                }
            }
            _ => {}
        }
    }
    result
}

mod probe;
pub(super) use probe::{Probe, probe};
