// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Mixed projects still run the complete merge, defaults and validation.
//! Only rendering is optional. Files are checked again during publication.
use sha2::{Digest, Sha256};

use super::NormalizedTargetConfig;
use crate::{
    ArtifactProjectInfo,
    artifact::ArtifactSink,
    data::DataSet,
    meta::{MetaModel, TargetTags},
};

pub(super) fn probe(
    sink: &ArtifactSink,
    data: &DataSet,
    model: &MetaModel,
    target: &NormalizedTargetConfig,
    tags: &TargetTags,
    info: &ArtifactProjectInfo,
) {
    if !target
        .exports
        .iter()
        .any(|t| matches!(t.type_id.as_str(), "rust" | "cpp_unreal"))
        || !sink.enable_reuse(&target.name)
    {
        return;
    }
    // Bump the epoch for changes to defaults, resolution or built-in renderers.
    let Ok(schema) = rmp_serde::to_vec_named(&(
        "mixed-v1",
        env!("CARGO_PKG_VERSION"),
        &target.name,
        tags.iter().collect::<Vec<_>>(),
        model,
        &info.name,
        &info.desc,
        &info.copyright,
    )) else {
        return;
    };
    let prefix = Sha256::digest(schema);
    for task in &target.exports {
        let Ok(options) =
            rmp_serde::to_vec_named(&(&task.type_id, &task.name, &task.output, &task.options))
        else {
            continue;
        };
        let key = Sha256::new().chain_update(prefix).chain_update(options);
        match task.type_id.as_str() {
            // Even project variables in a custom header can expand to {{datetime}}.
            "rust" | "cpp_unreal" if !task.options.contains_key("file_header") => {
                sink.probe_task(&target.name, &task.name, &key.finalize());
            }
            "json" if task.options.is_empty() && model.asset_kinds.is_empty() => {
                for table in data.tables() {
                    // Avoid a second full pass over large tables.
                    if table.rows.len() > 4096 || table.rows.len() != table.row_sources.len() {
                        continue;
                    }
                    let mut hash = key.clone();
                    field(&mut hash, &table.name);
                    for (row, source) in table.rows.iter().zip(&table.row_sources) {
                        // Source index selects the fragment set in the ordered schema.
                        hash.update((source.source_index as u64).to_le_bytes());
                        hash.update((source.source_row_number as u64).to_le_bytes());
                        hash.update((row.len() as u64).to_le_bytes());
                        for (name, value) in row {
                            field(&mut hash, name);
                            field(&mut hash, value);
                        }
                    }
                    let path = task.output.join(format!("{}.json", table.name));
                    sink.probe_reuse(&target.name, &[path], &hash.finalize());
                }
            }
            _ => {}
        }
    }
}

fn field(hash: &mut Sha256, value: &str) {
    hash.update((value.len() as u64).to_le_bytes());
    hash.update(value.as_bytes());
}
