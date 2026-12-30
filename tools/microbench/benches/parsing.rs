// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use config_forge::{DataRow, DataSet, DataTable, MetaModel, TargetTags, TypedExportView};
use criterion::{Criterion, SamplingMode, Throughput, criterion_group, criterion_main};
use std::{hint::black_box, time::Duration};

fn parsing(c: &mut Criterion) {
    const ROWS: usize = 2048;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let model = MetaModel::from_toml_str(
        r#"
[[structs]]
name="Member"
fields=[{name="id",type="int",required=true},{name="note",type="string"}]
[[structs]]
name="Group"
fields=[{name="members",type="Member[]"},{name="values",type="int[]"}]
[[tables]]
name="items"
sources=[{path="items.csv"}]
fields=[{name="id",type="int"},{name="payload",type="Group"}]
"#,
    )
    .unwrap();
    let linked = model.link().unwrap();
    let tags = TargetTags::empty();
    let mut group = c.benchmark_group("parsing");
    group
        .sample_size(30)
        .sampling_mode(SamplingMode::Flat)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2))
        .throughput(Throughput::Elements(ROWS as u64));
    for (case, objects, ints) in [
        ("object_pair", 2, 0),
        ("objects_16", 16, 0),
        ("ints_64", 0, 64),
        ("mixed", 4, 8),
    ] {
        let members = (0..objects)
            .map(|i| format!(r#"{{"id":{i},"note":"text \"{i}\""}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let values = (0..ints)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let payload = format!(r#"{{"members":[{members}],"values":[{values}]}}"#);
        let data = DataSet::new(vec![DataTable::new(
            "items",
            (0..ROWS)
                .map(|i| {
                    DataRow::from([
                        ("id".into(), i.to_string()),
                        ("payload".into(), payload.clone()),
                    ])
                })
                .collect(),
        )]);
        let run = || {
            TypedExportView::for_target_with_pool(&linked, black_box(&data), &tags, &pool).unwrap()
        };
        let view = run();
        let resolved = view.table("items").unwrap().resolved_table().unwrap();
        assert_eq!(resolved.rows.len(), ROWS);
        assert!(resolved.rows.iter().all(|row| row.contains_key("payload")));
        drop(view);
        group.bench_function(case, |b| b.iter(run));
    }
    group.finish();
}
criterion_group!(benches, parsing);
criterion_main!(benches);
