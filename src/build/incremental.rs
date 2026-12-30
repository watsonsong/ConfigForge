// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
};

use rayon::prelude::*;
use sha2::{Digest, Sha256};

use super::{
    NormalizedTargetConfig,
    pipeline::{BuildInputPreparation, TargetPipelineExecutionContext},
};
use crate::{
    artifact::ArtifactSink,
    data::{
        DataLoader, DataProvider, DataRow, DataSourcePlan, DataTable, RawSourceData, SourceReadPlan,
    },
    meta::{FieldMeta, MetaModel, TableKind, TargetTags, ValidationSeverity},
};

// Only local, error-only validators are safe to skip. Warnings must
// still be emitted and arbitrary validators can read other tables.
fn eligible(model: &MetaModel) -> bool {
    fn local(f: &FieldMeta) -> bool {
        f.validators
            .iter()
            .all(|v| v.kind == "range" && v.severity == ValidationSeverity::Error)
            && f.asset_kind.is_none()
            && f.default.is_none()
            && f.foreign_key_scalar_type_name() != "asset"
    }
    model.asset_kinds.is_empty()
        && model.structs.iter().all(|s| {
            s.foreign_keys.iter().all(|fk| {
                fk.target_table.is_some() && fk.discriminator.is_none() && fk.cases.is_none()
            }) && s.fields.iter().all(local)
        })
        && model.tables.iter().all(|t| {
            t.kind == TableKind::Collection
                && t.sources.len() == 1
                && t.override_sources.is_empty()
                && t.fragments.is_empty()
                && t.validators
                    .iter()
                    .all(|v| v.kind == "sum" && v.severity == ValidationSeverity::Error)
                && t.fields.iter().all(local)
        })
}

#[derive(Debug, PartialEq)]
struct Edge {
    target: usize,
    projection: Option<usize>,
}

struct Dependencies {
    edges: Vec<Vec<Edge>>,
    columns: Vec<Vec<BTreeSet<String>>>,
}

fn dependencies(
    model: &MetaModel,
    tags: &TargetTags,
    plan: &SourceReadPlan,
) -> Option<Dependencies> {
    let positions = plan
        .sources()
        .iter()
        .enumerate()
        .map(|(i, s)| (s.table_name.as_str(), i))
        .collect::<BTreeMap<_, _>>();
    let mut columns = vec![Vec::new(); plan.sources().len()];
    let mut edge = |table: &str, index: Option<&str>| {
        let target = *positions.get(table)?;
        let projection =
            reference_columns(model, &plan.sources()[target], index).and_then(|names| {
                let groups = &mut columns[target];
                if let Some(i) = groups.iter().position(|g| g == &names) {
                    return Some(i);
                }
                // Bound hash state and work even with many unrelated secondary keys.
                if groups.len() >= 8 {
                    return None;
                }
                groups.push(names);
                Some(groups.len() - 1)
            });
        Some(Edge { target, projection })
    };
    let edges = model
        .tables
        .iter()
        .filter(|t| t.is_exported_for(tags))
        .map(|t| {
            let mut targets = t
                .resolved_foreign_keys()
                .iter()
                .map(|fk| edge(fk.target_table, fk.target_index))
                .collect::<Option<Vec<_>>>()?;
            // Follow both inline and list members. Include hidden links
            // conservatively, and visit each struct once per source table.
            let mut seen = BTreeSet::new();
            let mut pending = vec![t.fields.as_slice()];
            while let Some(fields) = pending.pop() {
                for field in fields {
                    let Some(s) = model.struct_meta(field.foreign_key_scalar_type_name()) else {
                        continue;
                    };
                    if !seen.insert(&s.name) {
                        continue;
                    }
                    for fk in &s.foreign_keys {
                        targets.push(edge(
                            fk.target_table.as_deref()?,
                            fk.target_index.as_deref(),
                        )?);
                    }
                    for fk in s.fields.iter().filter_map(|f| f.foreign_key.as_ref()) {
                        targets.push(edge(&fk.target_table, fk.target_index.as_deref())?);
                    }
                    pending.push(&s.fields);
                }
            }
            Some(targets)
        })
        .collect::<Option<Vec<_>>>()?;
    if positions.len() != edges.len() || edges.len() != plan.sources().len() {
        return None;
    }
    Some(Dependencies { edges, columns })
}

struct Recipe {
    target: String,
    formats: Vec<(String, PathBuf, &'static str)>,
    prefix: [u8; 32],
}

impl Recipe {
    fn new(
        epoch: &str,
        model: &MetaModel,
        target: &NormalizedTargetConfig,
        tags: &TargetTags,
    ) -> Option<Self> {
        if target.exports.is_empty() {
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
        // Bump the epoch whenever validation, parsing or a runtime wire format changes.
        let schema = serde_json::to_vec(&(
            epoch,
            env!("CARGO_PKG_VERSION"),
            &target.name,
            tags.iter().collect::<Vec<_>>(),
            model,
            &formats,
        ))
        .ok()?;

        Some(Self {
            target: target.name.clone(),
            formats,
            prefix: Sha256::digest(schema).into(),
        })
    }

    fn key(&self, name: &str) -> Sha256 {
        Sha256::new()
            .chain_update(self.prefix)
            .chain_update((name.len() as u64).to_le_bytes())
            .chain_update(name.as_bytes())
    }

    fn probe(&self, sink: &ArtifactSink, name: &str, key: Sha256) -> bool {
        let outputs = self
            .formats
            .iter()
            .map(|(_, dir, ext)| dir.join(format!("{name}.{ext}")))
            .collect::<Vec<_>>();
        sink.probe_reuse(&self.target, &outputs, &key.finalize())
    }
}

fn has_struct_links(model: &MetaModel) -> bool {
    model
        .structs
        .iter()
        .any(|s| !s.foreign_keys.is_empty() || s.fields.iter().any(|f| f.foreign_key.is_some()))
}

// All projections must agree on the read plan. A miss in any target
// loads the real source and the complete dependency closure for the group.
pub(super) fn shared_related(
    model: &MetaModel,
    targets: &[NormalizedTargetConfig],
    tags: &[TargetTags],
    plans: &[Option<SourceReadPlan>],
    sink: &ArtifactSink,
    loader: &DataLoader,
    pool: &rayon::ThreadPool,
) -> Option<crate::Result<RawSourceData>> {
    let plan = plans.first()?.as_ref()?;
    if !eligible(model)
        || !plans.windows(2).all(|p| p[0] == p[1])
        || !plan
            .sources()
            .iter()
            .all(|s| s.provider == DataProvider::Csv)
    {
        return None;
    }
    let graph = dependencies(model, &tags[0], plan)?;
    if graph.edges.iter().all(Vec::is_empty) {
        return None;
    }
    let recipes = targets
        .iter()
        .zip(tags)
        .map(|(target, tags)| Recipe::new("shared-related-v1", model, target, tags))
        .collect::<Option<Vec<_>>>()?;
    if !targets.iter().all(|t| sink.enable_reuse(&t.name)) {
        return None;
    }
    Some(read_related(
        loader,
        plan,
        pool,
        &graph,
        32 * 1024 * 1024,
        |_| Sha256::new(),
        |name, key| {
            let digest = key.finalize();
            let mut hit = true;
            for recipe in &recipes {
                hit &= recipe.probe(sink, name, recipe.key(name).chain_update(digest));
            }
            hit
        },
    ))
}

// A shared read can disappear only when *every* consumer has a valid
// binding. On a partial miss parse the exact bytes that were fingerprinted.
pub(super) fn shared<'a>(
    model: &MetaModel,
    targets: &[NormalizedTargetConfig],
    tags: &[TargetTags],
    plans: &[Option<SourceReadPlan>],
    sink: &'a ArtifactSink,
) -> Option<impl Fn(&DataSourcePlan, &[u8]) -> bool + Sync + use<'a>> {
    if !eligible(model)
        || has_struct_links(model)
        || model
            .tables
            .iter()
            .any(|t| !t.resolved_foreign_keys().is_empty() || !t.validators.is_empty())
    {
        return None;
    }
    let mut consumers = HashMap::<DataSourcePlan, Vec<usize>>::new();
    let mut recipes = Vec::new();
    for (i, plan) in plans.iter().enumerate() {
        recipes.push(Recipe::new(
            "shared-runtime-v1",
            model,
            &targets[i],
            &tags[i],
        )?);
        for source in plan.as_ref()?.sources() {
            if source.provider != DataProvider::Csv {
                return None;
            }
            consumers.entry(source.clone()).or_default().push(i);
        }
    }
    if !targets.iter().all(|target| sink.enable_reuse(&target.name)) {
        return None;
    }
    Some(move |source: &DataSourcePlan, bytes: &[u8]| {
        let name = &source.table_name;
        let digest = Sha256::digest(bytes);
        let mut hit = true;
        for &i in &consumers[source] {
            let recipe = &recipes[i];
            // Record pending bindings even after the first miss.
            hit &= recipe.probe(sink, name, recipe.key(name).chain_update(digest));
        }
        hit
    })
}

pub(super) fn prepare<'a>(
    context: &TargetPipelineExecutionContext<'a, '_>,
    target: &NormalizedTargetConfig,
    tags: &TargetTags,
) -> Option<BuildInputPreparation<'a>> {
    let model = context.raw_meta;
    let root = context.data_root?;
    if !eligible(model) {
        return None;
    }
    let runtime = Recipe::new("runtime-v1", model, target, tags)?;
    let plan = SourceReadPlan::from_tables(
        model.tables.iter().filter(|t| t.is_exported_for(tags)),
        Some(tags),
    )
    .ok()?;
    let mut paths = BTreeSet::new();
    let workbook = plan.sources().len() > 1
        && plan
            .sources()
            .iter()
            .all(|s| s.provider == DataProvider::Xlsx && s.path == plan.sources()[0].path);
    if !workbook && !plan.sources().iter().all(|s| paths.insert(&s.path)) {
        return None;
    }
    let graph = dependencies(model, tags, &plan)?;
    let sink = context.sink;
    let pool = context.pool;
    if !sink.enable_reuse(&target.name) {
        return None;
    }
    // Bound input snapshots across concurrently parsed tables. Larger
    // sources keep the ordinary streaming reader and full validation.
    let active = pool.current_num_threads().min(plan.sources().len()).max(1) as u64;
    let limit = (32 * 1024 * 1024).min(128 * 1024 * 1024 / active);
    let loader = DataLoader::new(root);
    Some(BuildInputPreparation {
        read_sources: Some(Box::new(move || {
            let probe = |name: &str, key: Sha256| runtime.probe(sink, name, key);
            let recipe = |name: &str| runtime.key(name);
            if workbook {
                // Every sheet depends on the entire package, including
                // shared strings, relationships, styles and other sheets.
                return loader.read_workbook(&plan, pool, |bytes| {
                    let digest = Sha256::digest(bytes);
                    let mut all = true;
                    for source in plan.sources() {
                        let name = &source.table_name;
                        all &= probe(
                            name,
                            recipe(name)
                                .chain_update(b"workbook-v1")
                                .chain_update(digest),
                        );
                    }
                    all
                });
            }
            if graph.edges.iter().all(Vec::is_empty) {
                return loader.read_independent(&plan, pool, limit, |name, bytes| {
                    probe(name, recipe(name).chain_update(bytes))
                });
            }
            read_related(&loader, &plan, pool, &graph, limit, recipe, probe)
        })),
    })
}

// Each FK observes one index. An unsupported index keeps its original
// full-source dependency without disabling projections for other consumers.
fn reference_columns(
    model: &MetaModel,
    source: &DataSourcePlan,
    name: Option<&str>,
) -> Option<BTreeSet<String>> {
    let table = model.table(&source.table_name)?;
    let index = match name {
        Some(name) => table.index(name)?,
        None => table.primary_index()?,
    };
    if source.provider != DataProvider::Csv
        || table.row_export.is_some()
        || table.polymorphic
        || !index.filter.is_empty()
        || !index.distinct_by.is_empty()
        || index.start.is_some()
        || index.end.is_some()
        || index.fields.is_empty()
        || index.fields.len() >= table.fields.len()
        || index.fields.iter().any(|name| table.field(name).is_none())
    {
        return None;
    }
    Some(index.fields.iter().cloned().collect())
}

fn read_related(
    loader: &DataLoader,
    plan: &SourceReadPlan,
    pool: &rayon::ThreadPool,
    graph: &Dependencies,
    limit: u64,
    recipe: impl Fn(&str) -> Sha256,
    probe: impl Fn(&str, Sha256) -> bool,
) -> crate::Result<RawSourceData> {
    let edges = &graph.edges;
    // Freeze all FK inputs before probing. If any snapshot is
    // unavailable there must be no partial hits or pending hints.
    let limit = limit.min(128 * 1024 * 1024 / edges.len() as u64);
    let inputs = pool.install(|| {
        plan.sources()
            .par_iter()
            .enumerate()
            .map(|(i, source)| {
                let (path, bytes) = loader.snapshot(source, limit)?;
                let hash: [u8; 32] = Sha256::digest(&bytes).into();
                let projection =
                    crate::data::CsvDataReader::key_digests(source, &bytes, &graph.columns[i]);
                Some((path, bytes, hash, projection))
            })
            .collect::<Option<Vec<_>>>()
    });
    let Some(inputs) = inputs else {
        return loader.read_sources_with_pool(plan, pool);
    };
    let mut load = vec![false; edges.len()];
    let mut stack = Vec::new();
    let mut indices = BTreeMap::new();
    for (i, source) in plan.sources().iter().enumerate() {
        let name = &source.table_name;
        indices.insert(name, i);
        // The FK predicate reads the referenced table's own keys,
        // never values obtained by following its other references.
        let mut key = recipe(name).chain_update(inputs[i].2);
        for edge in &edges[i] {
            let to = edge.target;
            match edge
                .projection
                .and_then(|slot| inputs[to].3.as_ref()?.get(slot))
            {
                Some(digest) => {
                    key.update(b"csv-index-v2");
                    key.update(digest);
                }
                None => key.update(inputs[to].2),
            }
        }
        if !probe(name, key) {
            stack.push(i);
        }
    }
    // Misses must see real rows all the way down the graph, including
    // cycles. A loaded dependency can still reuse its serialized file.
    while let Some(i) = stack.pop() {
        if !std::mem::replace(&mut load[i], true) {
            stack.extend(edges[i].iter().map(|edge| edge.target));
        }
    }
    loader.read_sources_with_reader_and_pool(plan, pool, |source| {
        let i = indices[&source.table_name];
        if load[i] {
            DataLoader::parse_snapshot(source, &inputs[i].0, &inputs[i].1)
        } else {
            Ok(DataTable::new(&source.table_name, Vec::<DataRow>::new()))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_preserves_composite_boundaries_and_csv_layout() {
        let model: MetaModel = toml::from_str(
            r#"
            [[tables]]
            name="catalog"
            sources=[{path="catalog.csv",header_row=2,data_start_row=4}]
            indexes=[{name="pair",fields=["a","b"],unique=true}]
            fields=[{name="a",type="string"},{name="b",type="string"},{name="label",type="string"}]
        "#,
        )
        .unwrap();
        let plan = SourceReadPlan::from_meta_model(&model).unwrap();
        let source = &plan.sources()[0];
        let columns = [reference_columns(&model, source, Some("pair")).unwrap()];
        let digest = |csv: &str| {
            crate::CsvDataReader::key_digests(source, csv.as_bytes(), &columns).map(|v| v[0])
        };
        let good = digest("x,y,z\na,b,label\nA,B,L\n1,23,old\n").unwrap();
        assert_eq!(
            Some(good),
            digest("x,y,z\nlabel,b,a\nL,B,A\n\"new\nlabel\",23,1\n")
        );
        for row in ["12,3,old", "01,23,old", "1,23,old\n1,23,old"] {
            assert_ne!(
                Some(good),
                digest(&format!("x,y,z\na,b,label\nA,B,L\n{row}\n"))
            );
        }
        for bad in [
            "a,a,label\nA,B,L\n1,2,3",
            "a,b,label\nA,B,L\n1,2",
            "a,b,label\nA,B,L\n1,2,3,4",
        ] {
            assert_eq!(None, digest(&format!("x,y,z\n{bad}")));
        }
    }

    #[test]
    fn oversized_dependency_falls_back_before_any_probe() {
        let dir = tempfile::tempdir().unwrap();
        let model: MetaModel = toml::from_str(
            r#"
            [[tables]]
            name = "child"
            sources = [{path = "child.csv"}]
            fields = [{name = "id",type = "int",foreign_key={target_table="parent"}}]
            [[tables]]
            name = "parent"
            sources = [{path = "parent.csv"}]
            fields = [{name = "id",type = "int"}]
        "#,
        )
        .unwrap();
        std::fs::write(dir.path().join("child.csv"), "id\nID\n1\n").unwrap();
        std::fs::write(dir.path().join("parent.csv"), "id\nID\n1\n2\n").unwrap();
        let tags = TargetTags::empty();
        let plan = SourceReadPlan::from_meta_model(&model).unwrap();
        let graph = dependencies(&model, &tags, &plan).unwrap();
        assert_eq!(
            graph.edges,
            vec![
                vec![Edge {
                    target: 1,
                    projection: None
                }],
                vec![]
            ]
        );
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .unwrap();
        let loader = DataLoader::new(dir.path());
        let result = read_related(
            &loader,
            &plan,
            &pool,
            &graph,
            9,
            |_| Sha256::new(),
            |_, _| panic!("partial probe"),
        )
        .unwrap();
        assert_eq!(result, loader.read_sources(&plan).unwrap());
        let hidden = SourceReadPlan::new(vec![plan.sources()[0].clone()]);
        assert!(dependencies(&model, &tags, &hidden).is_none());
    }
}
