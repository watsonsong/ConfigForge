// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod indent;
mod parallel;

use crate::{
    Result,
    artifact::{ArtifactSink, ArtifactWriteStream},
    data::ExportTableView,
    data_artifact::{
        RuntimeTableFormat, export_runtime_data_to_sink, runtime_table_artifacts, write_named_table,
    },
    meta::TargetTags,
};

use super::{ArtifactGenerator, GeneratorCommonInput, GeneratorRequirements};

pub const FORMAT: &str = "json";

pub(crate) struct JsonDataExporter;

impl RuntimeTableFormat for JsonDataExporter {
    fn name(&self) -> &'static str {
        FORMAT
    }

    fn extension(&self) -> &'static str {
        "json"
    }

    fn serialize_table_to_stream(
        &self,
        table: &ExportTableView<'_, '_>,
        _target_tags: &TargetTags,
        stream: &mut ArtifactWriteStream,
        workers: usize,
    ) -> Result<()> {
        if workers > 1 && table.meta.meta.kind == crate::TableKind::Collection {
            let count = table.visible_rows.len();
            let large = if table.has_verified_scalars() {
                count.saturating_mul(table.visible_fields.len()) >= 131_072
            } else {
                count >= 4096 && table.resolved_table().is_some()
            };
            if large {
                return parallel::write_collection(table, stream, workers);
            }
        }
        write_named_table(table, |payload| {
            serde::Serialize::serialize(
                payload,
                &mut serde_json::Serializer::with_formatter(stream, indent::Indented::default()),
            )?;
            Ok(())
        })
    }
}

impl ArtifactGenerator for JsonDataExporter {
    fn type_id(&self) -> &'static str {
        FORMAT
    }

    fn requirements(&self) -> GeneratorRequirements {
        GeneratorRequirements::batched_data()
    }

    fn plan_artifacts(&self, input: &GeneratorCommonInput<'_>) -> Result<Vec<std::path::PathBuf>> {
        input.reject_options("generator.json")?;
        runtime_table_artifacts(&input.output, input.meta, &input.target_tags, self)
    }

    fn generate(
        &self,
        input: &crate::generator::GeneratorTaskInput<'_, '_>,
        sink: &ArtifactSink,
    ) -> Result<()> {
        input.common.reject_options("generator.json")?;
        let input = input.data_input(self.type_id())?;
        export_runtime_data_to_sink(
            &input.common.output,
            input.common.meta,
            &input.common.target_tags,
            input.view,
            self,
            input.pool,
            sink,
        )
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::{
        data::DataTable,
        data_artifact::RuntimeTableFormat,
        meta::{MetaModel, TargetTags},
    };

    use super::JsonDataExporter;

    #[test]
    fn exports_struct_json_cell_as_nested_object_and_filters_children() {
        let meta = MetaModel::from_toml_str(
            r#"
                [[structs]]
                name = "Reward"

                [[structs.fields]]
                name = "item_id"
                type = "string"

                [[structs.fields]]
                name = "count"
                type = "int"

                [[structs.fields]]
                name = "internal_note"
                type = "string"
                export = false

                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]

                [[tables.fields]]
                name = "id"
                type = "int"

                [[tables.fields]]
                name = "reward"
                type = "Reward"
            "#,
        )
        .expect("meta should load");
        let linked = meta.link().expect("meta should link");
        let table_meta = linked.table("items").expect("linked table");
        let table = DataTable::new(
            "items",
            vec![BTreeMap::from([
                ("id".to_owned(), "1".to_owned()),
                (
                    "reward".to_owned(),
                    r#"{"item_id":"coin","count":100,"internal_note":"hidden"}"#.to_owned(),
                ),
            ])],
        );

        let bytes = JsonDataExporter
            .test_bytes(
                &crate::data::ExportTableView::for_target(table_meta, &table, &TargetTags::empty()),
                &TargetTags::empty(),
            )
            .expect("json should serialize");
        let value: serde_json::Value = serde_json::from_slice(&bytes).expect("json should decode");

        assert_eq!(value["rows"][0]["id"], "1");
        assert_eq!(value["rows"][0]["reward"]["item_id"], "coin");
        assert_eq!(value["rows"][0]["reward"]["count"], "100");
        assert!(value["rows"][0]["reward"].get("internal_note").is_none());
    }

    #[test]
    fn verified_batches_match_full_json_and_messagepack_with_original_spellings() {
        use super::{ExportTableView, write_named_table};
        use crate::validation::{
            TargetValidation, validate_batched_export, validate_target_for_export,
        };

        let meta = MetaModel::from_toml_str(
            r#"
        [[tables]]
        name = "items"
        sources = [{ path = "items.csv" }]
        [[tables.fields]]
        name = "z"
        type = "int"
        required = true
        [[tables.fields]]
        name = "a"
        type = "string"
    "#,
        )
        .unwrap();
        let linked = meta.link().unwrap();
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .unwrap();
        let tags = TargetTags::empty();
        let rows = (0..4101)
            .map(|i| {
                crate::DataRow::from([
                    ("z".into(), format!("{i:06}")),
                    ("a".into(), format!("道具 {i}")),
                ])
            })
            .collect::<Vec<_>>();
        let data = crate::DataSet::new(vec![DataTable::new("items", rows)]);
        let assets = Default::default();
        let TargetValidation::Valid(full) =
            validate_target_for_export(&linked, &assets, &tags, &data, &pool).unwrap()
        else {
            panic!("invalid reference")
        };
        let TargetValidation::Valid(compact) =
            validate_batched_export(&linked, &assets, &tags, &data, &pool).unwrap()
        else {
            panic!("invalid batches")
        };
        let full = full.view().table("items").unwrap();
        let compact = compact.view().table("items").unwrap();
        assert!(!full.has_verified_scalars());
        assert!(compact.has_verified_scalars());
        assert!(compact.resolved_table().is_none());
        let encode = |view: &ExportTableView<'_, '_>| {
            write_named_table(view, |table| {
                Ok((
                    serde_json::to_vec_pretty(table)?,
                    rmp_serde::to_vec_named(table).unwrap(),
                ))
            })
            .unwrap()
        };
        assert_eq!(encode(compact), encode(full));
    }
}
