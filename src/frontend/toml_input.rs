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
                import_chain: None,
                path: source.path.to_owned(),
                source: error,
            })?;
        config.declaration_sources = declaration_sources(source);
        Ok(ProjectFragment { config })
    }

    fn parse_meta(&self, source: &SourceFile<'_>) -> Result<MetaModel> {
        let mut model: MetaModel =
            toml::from_str(source.text).map_err(|error| ConfigForgeError::ParseMeta {
                import_chain: None,
                path: source.path.to_owned(),
                source: error,
            })?;
        model.declaration_sources = declaration_sources(source);
        Ok(model)
    }
    fn parse_meta_document(
        &self,
        source: &SourceFile<'_>,
    ) -> Result<(Vec<std::path::PathBuf>, MetaModel)> {
        #[derive(Default, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        struct Document {
            imports: Vec<std::path::PathBuf>,
            #[serde(deserialize_with = "crate::config_value::objects")]
            enums: Vec<crate::meta::EnumMeta>,
            #[serde(deserialize_with = "crate::config_value::objects")]
            structs: Vec<crate::meta::StructMeta>,
            #[serde(deserialize_with = "crate::config_value::objects")]
            tables: Vec<crate::meta::TableMeta>,
            #[serde(deserialize_with = "crate::config_value::objects")]
            asset_kinds: Vec<crate::meta::AssetKindMeta>,
        }
        let doc: Document =
            toml::from_str(source.text).map_err(|error| ConfigForgeError::ParseMeta {
                import_chain: None,
                path: source.path.to_owned(),
                source: error,
            })?;
        Ok((
            doc.imports,
            MetaModel {
                enums: doc.enums,
                structs: doc.structs,
                tables: doc.tables,
                asset_kinds: doc.asset_kinds,
                declaration_sources: declaration_sources(source),
            },
        ))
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
    #[serde(default)]
    fragments: Vec<Declaration>,
    #[serde(rename = "type")]
    ty: Option<Token>,
    asset_kind: Option<Token>,
    extends: Option<Token>,
    foreign_key: Option<Token>,
    #[serde(default)]
    foreign_keys: Vec<Token>,
    #[serde(default)]
    validators: Vec<Token>,
}

type Token = toml::Spanned<serde::de::IgnoredAny>;

impl Declaration {
    fn record(self, source: &SourceFile<'_>, prefix: &str, out: &mut DeclarationSources) {
        let key = format!("{prefix}/{}", self.name.get_ref());
        out.entry(key.clone())
            .or_default()
            .push(source.location(self.name.span()));
        for (suffix, token) in [
            ("type", self.ty),
            ("asset_kind", self.asset_kind),
            ("extends", self.extends),
            ("foreign_key", self.foreign_key),
        ] {
            if let Some(token) = token {
                out.entry(format!("{key}/{suffix}"))
                    .or_default()
                    .push(source.location(token.span()));
            }
        }
        for (suffix, tokens) in [
            ("validators", self.validators),
            ("foreign_keys", self.foreign_keys),
        ] {
            for (index, token) in tokens.into_iter().enumerate() {
                out.entry(format!("{key}/{suffix}/{index}"))
                    .or_default()
                    .push(source.location(token.span()));
            }
        }
        for child in self.fields {
            child.record(source, &format!("{key}/fields"), out);
        }
        for child in self.fragments {
            child.record(source, &format!("{key}/fragments"), out);
        }
    }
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
            item.record(source, category, &mut result);
        }
    }
    result
}
