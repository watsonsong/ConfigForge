// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use sha2::{Digest, Sha256};

use super::{
    NormalizedTargetConfig,
    pipeline::{BuildInputPreparation, TargetPipelineExecutionContext},
};
use crate::{
    data::{DataLoader, SourceReadPlan},
    meta::{FieldMeta, MetaModel, TableKind, TargetTags},
};

// This is a proof for independent runtime tables only. A cached table has no
// consumers except its own previously verified files. Never use an empty row
// set as a substitute for input to a relation, validator or aggregate export.
fn independent(model: &MetaModel) -> bool {
    fn local(f: &FieldMeta) -> bool {
        f.foreign_key.is_none()
            && f.validators.is_empty()
            && f.asset_kind.is_none()
            && f.default.is_none()
            && f.field_type.trim_end_matches("[]") != "asset"
    }
    model.asset_kinds.is_empty()
        && model
            .structs
            .iter()
            .all(|s| s.foreign_keys.is_empty() && s.fields.iter().all(local))
        && model.tables.iter().all(|t| {
            t.kind == TableKind::Collection
                && t.sources.len() == 1
                && t.override_sources.is_empty()
                && t.fragments.is_empty()
                && t.foreign_keys.is_empty()
                && t.validators.is_empty()
                && t.indexes.is_empty()
                && t.fields.iter().all(local)
        })
}

pub(super) fn prepare<'a>(
    context: &TargetPipelineExecutionContext<'a, '_>,
    target: &NormalizedTargetConfig,
    tags: &TargetTags,
) -> Option<BuildInputPreparation<'a>> {
    let model = context.raw_meta;
    let root = context.data_root?;
    if !independent(model) || target.exports.is_empty() {
        return None;
    }
    let formats = target
        .exports
        .iter()
        .map(|task| {
            let ext = match task.type_id.as_str() {
                "json" => "json",
                "bin" => "bin",
                "messagepack" => "msgpack",
                _ => return None,
            };
            task.options
                .is_empty()
                .then(|| (task.name.clone(), task.output.clone(), ext))
        })
        .collect::<Option<Vec<_>>>()?;
    let plan = SourceReadPlan::from_tables(
        model.tables.iter().filter(|t| t.is_exported_for(tags)),
        Some(tags),
    )
    .ok()?;
    // Preserve shared workbook loading for projects with multiple sheets.
    let mut paths = BTreeSet::new();
    if !plan.sources().iter().all(|s| paths.insert(&s.path)) {
        return None;
    }
    let sink = context.sink;
    let pool = context.pool;
    // Bump the epoch whenever validation, parsing or a runtime wire format changes.
    let schema = serde_json::to_vec(&(
        "runtime-v1",
        env!("CARGO_PKG_VERSION"),
        &target.name,
        tags.iter().collect::<Vec<_>>(),
        model,
        &formats,
    ))
    .ok()?;
    if !sink.enable_reuse(&target.name) {
        return None;
    }
    // Bound input snapshots across concurrently parsed tables. Larger
    // sources keep the ordinary streaming reader and full validation.
    let active = pool.current_num_threads().min(plan.sources().len()).max(1) as u64;
    let limit = (32 * 1024 * 1024).min(128 * 1024 * 1024 / active);
    let prefix = Sha256::digest(schema);
    let loader = DataLoader::new(root);
    Some(BuildInputPreparation {
        read_sources: Some(Box::new(move || {
            loader.read_sources_with_reader_and_pool(&plan, pool, |source| {
                loader.load_snapshot(source, limit, |bytes| {
                    let name = &source.table_name;
                    let outputs = formats
                        .iter()
                        .map(|(_, dir, ext)| dir.join(format!("{name}.{ext}")))
                        .collect::<Vec<_>>();
                    let key = Sha256::new()
                        .chain_update(prefix)
                        .chain_update((name.len() as u64).to_le_bytes())
                        .chain_update(name.as_bytes())
                        .chain_update(bytes)
                        .finalize();
                    sink.probe_reuse(&outputs, &key)
                })
            })
        })),
    })
}
