// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::meta::{AssetKindMeta, AssetsConfig, EnumMeta, StructMeta, TableMeta};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    #[serde(skip)]
    pub declaration_sources: crate::meta::DeclarationSources,
    #[serde(default)]
    pub imports: Vec<PathBuf>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::config_value::object")]
    pub project: ProjectConfigMeta,
    #[serde(default)]
    #[serde(deserialize_with = "crate::config_value::object")]
    pub assets: AssetsConfig,
    #[serde(default)]
    #[serde(deserialize_with = "crate::config_value::objects")]
    pub enums: Vec<EnumMeta>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::config_value::objects")]
    pub structs: Vec<StructMeta>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::config_value::objects")]
    pub tables: Vec<TableMeta>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::config_value::objects")]
    pub asset_kinds: Vec<AssetKindMeta>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::config_value::objects")]
    pub targets: Vec<TargetConfig>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfigMeta {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub input: Option<PathBuf>,
    #[serde(default)]
    pub desc: Option<String>,
    #[serde(default)]
    pub copyright: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TargetConfig {
    pub name: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::config_value::objects")]
    pub exports: Vec<TargetExportConfig>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TargetExportConfig {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub type_id: String,
    pub output: PathBuf,
    #[serde(flatten)]
    pub options: std::collections::BTreeMap<String, crate::ConfigValue>,
}
