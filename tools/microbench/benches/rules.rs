// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Exercise the public target validation pipeline without disk or generators.
//! These cases include resolution. CLI tests separately time batched exports.
use config_forge::{
    DataRow, DataSet, DataTable, MetaModel, TargetTags,
    validate_normalized_data_set_for_target_with_report_and_pool as validate,
};
use criterion::{Criterion, SamplingMode, Throughput, criterion_group, criterion_main};
use std::{hint::black_box, time::Duration};

const ROWS: usize = 16384;

fn rules(c: &mut Criterion) {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let tags = TargetTags::empty();
    let mut group = c.benchmark_group("rules");
    group
        .sample_size(30)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2))
        .sampling_mode(SamplingMode::Flat);
    for (name, refs, grouped, stride) in [
        ("shuffled_index", false, false, 1),
        ("grouped_sum", false, true, 1),
        ("dense_fk", true, false, 1),
        ("sparse_fk", true, false, 1009),
        ("combined", true, true, 1),
    ] {
        let table_count = if refs { 4 } else { 1 };
        let mut schema = String::new();
        let mut tables = Vec::new();
        for n in 0..table_count {
            let table = format!("records_{n}");
            let link = if n == 0 {
                ""
            } else {
                r#", foreign_key={target_table="records_0"}"#
            };
            schema.push_str(&format!(r#"
[[tables]]
name = "{table}"
sources = [{{path = "{table}.csv"}}]
primary_index = "by_id"
indexes = [{{name="by_id", fields=["id"], unique=true}}]
fields = [{{name="id",type="int"{link}}}, {{name="bucket",type="int"}}, {{name="amount",type="int"}}]
"#));
            if grouped {
                schema.push_str(
                    r#"
[[tables.validators]]
kind="sum"
field="amount"
group_by=["bucket"]
equals=1024
"#,
                );
            }
            let rows = (0..ROWS)
                .map(|i| {
                    let key = (i * 7919) % ROWS;
                    DataRow::from([
                        ("id".into(), (key * stride + 1).to_string()),
                        ("bucket".into(), (i % 16).to_string()),
                        ("amount".into(), "1".into()),
                    ])
                })
                .collect();
            tables.push(DataTable::new(table, rows));
        }
        let model = MetaModel::from_toml_str(&schema).unwrap();
        let linked = model.link().unwrap();
        let data = DataSet::new(tables);
        assert!(
            validate(&linked, &tags, &data, &pool)
                .unwrap()
                .issues
                .is_empty()
        );
        group.throughput(Throughput::Elements((ROWS * table_count) as u64));
        group.bench_function(name, |b| {
            b.iter(|| validate(black_box(&linked), &tags, black_box(&data), &pool).unwrap())
        });
    }
    group.finish();
}
criterion_group!(benches, rules);
criterion_main!(benches);
