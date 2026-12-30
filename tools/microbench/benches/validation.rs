// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{hint::black_box, time::Duration};

use config_forge::{DataRow, DataSet, DataTable, MetaModel, validate_normalized_data_set};
use criterion::{Criterion, Throughput, criterion_group, criterion_main};

fn validation(c: &mut Criterion) {
    // The public validation API includes resolution. Keep linking, fixture
    // construction and file I/O out of both measurements.
    let mut group = c.benchmark_group("normalized");
    group
        .sample_size(30)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2));
    for (name, count, kind, text) in [
        ("scalar", 2048, "uint64", "18446744073709551615"),
        (
            "nested",
            512,
            "Stats",
            r#"{"base":{"id":2},"extras":[{"id":3},{"id":7}],"weights":[1,2,3]}"#,
        ),
    ] {
        let model = MetaModel::from_toml_str(&format!(r#"
[[structs]]
name = "Bonus"
fields = [{{name = "id", type = "int"}}]
[[structs]]
name = "Stats"
fields = [{{name = "base", type = "Bonus"}}, {{name = "extras", type = "Bonus[]"}}, {{name = "weights", type = "int[]"}}]
[[tables]]
name = "items"
sources = [{{path = "items.csv"}}]
fields = [{{name = "id", type = "int"}}, {{name = "value", type = "{kind}", required = true}}]
"#)).unwrap();
        let linked = model.link().unwrap();
        let rows = (0..count)
            .map(|i| DataRow::from([("id".into(), i.to_string()), ("value".into(), text.into())]))
            .collect();
        let data = DataSet::new(vec![DataTable::new("items", rows)]);
        validate_normalized_data_set(&linked, &data).unwrap();
        group.throughput(Throughput::Elements(count));
        group.bench_function(name, |b| {
            b.iter(|| validate_normalized_data_set(black_box(&linked), black_box(&data)).unwrap())
        });
    }
    group.finish();
}

criterion_group!(benches, validation);
criterion_main!(benches);
