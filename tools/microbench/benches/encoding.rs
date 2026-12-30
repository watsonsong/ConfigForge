// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use config_forge::{
    DataRow, DataSet, DataTable, MetaModel, TargetTags, TypedExportView, bench_encode,
};
use criterion::{Criterion, SamplingMode, Throughput, criterion_group, criterion_main};
use sha2::{Digest, Sha256};
use std::{hint::black_box, time::Duration};

fn encoding(c: &mut Criterion) {
    const COUNT: usize = 8192;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let model = MetaModel::from_toml_str(
        r#"
[[structs]]
name="Reward"
fields=[{name="id",type="int"},{name="name",type="string"}]
[[structs]]
name="Bundle"
fields=[{name="main",type="Reward"},{name="list",type="Reward[]"},{name="costs",type="int[]"}]
[[tables]]
name="items"
sources=[{path="items.csv"}]
fields=[{name="id",type="int"},{name="bundle",type="Bundle"}]
"#,
    )
    .unwrap();
    let linked = model.link().unwrap();
    let tags = TargetTags::empty();
    let rows=(0..COUNT).map(|i|DataRow::from([
        ("id".into(), i.to_string()),
        ("bundle".into(),r#"{"main":{"id":7,"name":"金币"},"list":[{"id":1,"name":"A"},{"id":2,"name":"B"}],"costs":[2,4,8]}"#.into())
    ])).collect();
    let data = DataSet::new(vec![DataTable::new("items", rows)]);
    let resolve = || TypedExportView::for_target_with_pool(&linked, &data, &tags, &pool).unwrap();
    let view = resolve();
    let table = view.table("items").unwrap();
    assert_eq!(table.resolved_table().unwrap().rows.len(), COUNT);
    let mut group = c.benchmark_group("encoding");
    group
        .sample_size(30)
        .sampling_mode(SamplingMode::Flat)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2));
    group.throughput(Throughput::Elements(COUNT as u64));
    group.bench_function("resolve", |b| b.iter(|| black_box(resolve())));
    for format in ["json", "bin", "messagepack"] {
        let run = || pool.install(|| bench_encode(black_box(table), &tags, format, 4).unwrap());
        let bytes = run();
        assert!(bytes > COUNT);
        assert_eq!(bytes, bench_encode(table, &tags, format, 1).unwrap());
        group.bench_function(format, |b| b.iter(run));
    }
    // Keep the repeated-cell case and measure misses independently.
    let varied = (0..COUNT)
        .map(|i| {
            let mut row = data.table("items").unwrap().rows[i].clone();
            let bundle = row
                .get("bundle")
                .unwrap()
                .replacen(":7,", &format!(":{i},"), 1);
            row.insert("bundle".into(), bundle);
            row
        })
        .collect();
    let varied = DataSet::new(vec![DataTable::new("items", varied)]);
    group.bench_function("resolve_varied", |b| {
        b.iter(|| {
            black_box(
                TypedExportView::for_target_with_pool(&linked, &varied, &tags, &pool).unwrap(),
            )
        })
    });
    // Every nested object and both arrays change in every row.
    let distinct=(0..COUNT).map(|i|DataRow::from([
        ("id".into(),i.to_string()),
        ("bundle".into(),format!(r#"{{"main":{{"id":{i},"name":"item{i}"}},"list":[{{"id":{i},"name":"A{i}"}},{{"id":{i},"name":"B{i}"}}],"costs":[{i},4,8]}}"#))
    ])).collect();
    let distinct = DataSet::new(vec![DataTable::new("items", distinct)]);
    group.bench_function("resolve_distinct", |b| {
        b.iter(|| {
            black_box(
                TypedExportView::for_target_with_pool(&linked, &distinct, &tags, &pool).unwrap(),
            )
        })
    });
    let input = vec![0x61u8; 1 << 20];
    group.throughput(Throughput::Bytes(input.len() as u64));
    group.bench_function("sha256_1mib", |b| {
        b.iter(|| Sha256::digest(black_box(&input)))
    });
    group.finish();
}
criterion_group!(benches, encoding);
criterion_main!(benches);
