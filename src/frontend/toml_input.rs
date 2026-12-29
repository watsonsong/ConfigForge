// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{ConfigFrontend, FrontendDescriptor, ProjectConfig, ProjectFragment, SourceFile};
use crate::{ConfigForgeError, MetaModel, Result, meta::DeclarationSources};
use serde::Deserialize;

pub struct TomlFrontend;

impl ConfigFrontend for TomlFrontend {
    fn descriptor(&self) -> FrontendDescriptor {
        FrontendDescriptor {
            id: "toml",
            extensions: &["toml"],
        }
    }

    fn parse(&self, source: &SourceFile<'_>) -> Result<ProjectFragment> {
        let mut config: ProjectConfig =
            toml::from_str(source.text).map_err(|error| ConfigForgeError::ParseProject {
                path: source.path.to_owned(),
                source: error,
            })?;
        config.declaration_sources = declaration_sources(source);
        Ok(ProjectFragment { config })
    }

    fn parse_meta(&self, source: &SourceFile<'_>) -> Result<MetaModel> {
        let mut model: MetaModel =
            toml::from_str(source.text).map_err(|error| ConfigForgeError::ParseMeta {
                path: source.path.to_owned(),
                source: error,
            })?;
        model.declaration_sources = declaration_sources(source);
        Ok(model)
    }
}

pub(super) fn parse_str(input: &str) -> Result<MetaModel> {
    let mut model: MetaModel = toml::from_str(input).map_err(ConfigForgeError::ParseMetaString)?;
    let source = SourceFile::new(std::path::Path::new(""), input);
    model.declaration_sources = declaration_sources(&source);
    Ok(model)
}
#[derive(Deserialize)]
struct Declaration {
    name: toml::Spanned<String>,
    #[serde(default)]
    fields: Vec<Declaration>,
}

fn declaration_sources(source: &SourceFile<'_>) -> DeclarationSources {
    #[derive(Deserialize)]
    struct Document {
        #[serde(default)]
        tables: Vec<Declaration>,
        #[serde(default)]
        structs: Vec<Declaration>,
        #[serde(default)]
        enums: Vec<Declaration>,
        #[serde(default)]
        asset_kinds: Vec<Declaration>,
    }
    let Ok(document) = toml::from_str::<Document>(source.text) else {
        return DeclarationSources::new();
    };
    let mut result = DeclarationSources::new();
    for (category, items) in [
        ("tables", document.tables),
        ("structs", document.structs),
        ("enums", document.enums),
        ("asset_kinds", document.asset_kinds),
    ] {
        for item in items {
            let key = format!("{category}/{}", item.name.get_ref());
            result
                .entry(key.clone())
                .or_default()
                .push(source.location(item.name.span()));
            for field in item.fields {
                result
                    .entry(format!("{key}/fields/{}", field.name.get_ref()))
                    .or_default()
                    .push(source.location(field.name.span()));
            }
        }
    }
    result
}
