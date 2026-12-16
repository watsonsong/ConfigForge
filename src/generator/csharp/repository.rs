// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::types::CSharpNames;
use crate::Result;
use crate::code_artifact::{IndexBuildPlan, LazyLoadStep};
use crate::generator::{CodeIndex, CodeModel, CodeTable, CodeTableKind, CodeWriterLike};

pub(super) fn csharp_table_data_type(table: &CodeTable, names: &CSharpNames) -> Result<String> {
    match table.kind {
        CodeTableKind::Object => names.row_type_name(&table.name),
        CodeTableKind::Collection => names.repository_type_name(&table.name),
    }
}

pub(super) fn render_lazy_game_data_class(
    content: &mut impl CodeWriterLike,
    model: &CodeModel,
    access_modifier: &str,
    partial: &str,
    names: &CSharpNames,
) -> Result<()> {
    content.raw_fmt(format_args!(
        "    {access_modifier}{partial} class {} : IGameDataAccess\n    {{\n        private readonly IConfigForgeRuntimeDataLoader _loader;\n",
        names.lazy_game_data_class_name()
    ));
    let loading = model.loading_plan();
    for table in loading.tables() {
        content.raw_fmt(format_args!(
            "        private {}? _{};\n",
            csharp_table_data_type(table, names)?,
            names.local_name(&table.name)?
        ));
    }
    content.raw_fmt(format_args!(
        "\n        public {}(IConfigForgeRuntimeDataLoader loader)\n        {{\n            _loader = loader;\n        }}\n",
        names.lazy_game_data_class_name()
    ));
    for table in loading.tables() {
        let data_type = csharp_table_data_type(table, names)?;
        let property = names.property_name(&table.name)?;
        let cache = format!("_{}", names.local_name(&table.name)?);
        let load_expr = format!("{data_type}.Load(_loader)");
        content.raw_fmt(format_args!("\n        public {data_type} {property}\n        {{\n            get\n            {{\n                if ({cache} is not null)\n                {{\n                    return {cache};\n                }}\n"));
        for step in LazyLoadStep::ON_MISS {
            match step {
                LazyLoadStep::LoadAndValidate => {
                    content.raw_fmt(format_args!("                var loaded = {load_expr};\n"))
                }
                LazyLoadStep::Publish => {
                    content.raw_fmt(format_args!("                {cache} = loaded;\n"))
                }
            }
        }
        content.raw("                return loaded;\n            }\n        }\n");
    }
    content.raw_fmt(format_args!(
        "\n        public {} PreloadAll()\n        {{\n            return {}.FromLoaded(\n",
        names.game_data_class_name(),
        names.game_data_class_name()
    ));
    for (table, last) in loading.arguments() {
        let comma = if last { "" } else { "," };
        content.raw_fmt(format_args!(
            "                {}{}\n",
            names.property_name(&table.name)?,
            comma
        ));
    }
    content.raw("            );\n        }\n    }\n");
    Ok(())
}

pub(super) fn render_game_data_access_interface(
    content: &mut impl CodeWriterLike,
    model: &CodeModel,
    access_modifier: &str,
    names: &CSharpNames,
) -> Result<()> {
    content.raw_fmt(format_args!(
        "    {access_modifier} interface IGameDataAccess\n    {{\n"
    ));
    for table in &model.tables {
        content.raw_fmt(format_args!(
            "        {} {} {{ get; }}\n",
            match table.kind {
                CodeTableKind::Object => names.row_type_name(&table.name)?,
                CodeTableKind::Collection => names.repository_type_name(&table.name)?,
            },
            names.property_name(&table.name)?
        ));
    }
    content.raw("    }\n\n");
    Ok(())
}

pub(super) fn render_table_class(
    content: &mut impl CodeWriterLike,
    access_modifier: &str,
    partial: &str,
    table: &CodeTable,
    names: &CSharpNames,
) -> Result<()> {
    let table_type = names.repository_type_name(&table.name)?;
    let row_type = names.row_type_name(&table.name)?;
    content.raw_fmt(format_args!(
        "    {access_modifier}{partial} class {table_type}\n    {{\n"
    ));
    content.raw_fmt(format_args!(
        "        public const string DataFile = {:?};\n",
        table.data_file
    ));
    if let Some(revision) = table.schema_revision {
        content.raw_fmt(format_args!(
            "        public const ulong ExpectedSchemaRevision = {revision}UL;\n"
        ));
    }
    content.raw_fmt(format_args!(
        "        private readonly {}[] _rows;\n",
        row_type
    ));
    for index in &table.indexes {
        let key_type = names.index_key_type(&table.name, index)?;
        let storage = names.index_storage_name(index)?;
        match index.build_plan() {
            IndexBuildPlan::Ordered { .. } => {
                content.raw_fmt(format_args!(
                    "        private readonly ({key_type} Key, int RowIndex)[] {storage};\n"
                ));
            }
            IndexBuildPlan::InsertUnique => {
                content.raw_fmt(format_args!(
                    "        private readonly Dictionary<{key_type}, int> {storage};\n"
                ));
            }
            IndexBuildPlan::GroupRows => {
                content.raw_fmt(format_args!(
                    "        private readonly Dictionary<{key_type}, int[]> {storage};\n"
                ));
            }
        }
    }
    content.raw("\n");
    content.raw_fmt(format_args!(
        "        private {table_type}({row_type}[] rows"
    ));
    for index in &table.indexes {
        let key_type = names.index_key_type(&table.name, index)?;
        let storage = names.index_storage_name(index)?;
        match index.build_plan() {
            IndexBuildPlan::Ordered { .. } => {
                content.raw_fmt(format_args!(", ({key_type} Key, int RowIndex)[] {storage}"));
            }
            IndexBuildPlan::InsertUnique => {
                content.raw_fmt(format_args!(", Dictionary<{key_type}, int> {storage}"));
            }
            IndexBuildPlan::GroupRows => {
                content.raw_fmt(format_args!(", Dictionary<{key_type}, int[]> {storage}"));
            }
        }
    }
    content.raw(")\n        {\n            _rows = rows;\n");
    for index in &table.indexes {
        let storage = names.index_storage_name(index)?;
        content.raw_fmt(format_args!("            this.{storage} = {storage};\n"));
    }
    content.raw("        }\n\n");
    content.raw_fmt(format_args!(
        "        internal static {table_type} Load(IConfigForgeRuntimeDataLoader loader)\n        {{\n            var reader = loader.Open(DataFile);\n"
    ));
    if table.schema_revision.is_some() {
        content.raw(
            "            var schemaRevision = reader.SchemaRevision();\n            if (schemaRevision.HasValue && schemaRevision.Value != ExpectedSchemaRevision)\n            {\n                throw new ConfigForgeRuntimeException($\"Schema revision mismatch for '{DataFile}': expected {ExpectedSchemaRevision}, got {schemaRevision.Value}\");\n            }\n",
        );
    }
    content.raw_fmt(format_args!(
        "            var rowCount = reader.ReadRowCount();\n            var rows = new {row_type}[rowCount];\n            for (var rowIndex = 0; rowIndex < rowCount; rowIndex++)\n            {{\n                reader.EnterRow(rowIndex);\n                try\n                {{\n                    rows[rowIndex] = {row_type}Reader.Read(reader);\n                }}\n                finally\n                {{\n                    reader.ExitRow();\n                }}\n            }}\n            reader.EnsureExhausted();\n            return FromRows(rows);\n        }}\n"
    ));
    content.raw_fmt(format_args!(
        "\n        public int Count => _rows.Length;\n\n        public {row_type}? RowAt(int rowIndex)\n        {{\n            return rowIndex >= 0 && rowIndex < _rows.Length ? _rows[rowIndex] : null;\n        }}\n"
    ));
    render_table_from_rows_method(content, table, names)?;
    render_index_lookup_methods(content, table, names)?;
    if table.has_relations() {
        content.raw("\n        public void Link(IGameDataAccess data)\n        {\n");
        for relation in table.relations() {
            let foreign_key = relation.foreign_key;
            let method = names.relation_function_name(foreign_key)?;
            content.raw_fmt(format_args!(
                "            foreach (var row in _rows)\n            {{\n                _ = row.{method}(data);\n            }}\n"
            ));
        }
        content.raw("        }\n");
    }
    content.raw("    }\n\n");
    Ok(())
}

pub(super) fn render_compound_key_type(
    content: &mut impl CodeWriterLike,
    table_name: &str,
    index: &CodeIndex,
    access_modifier: &str,
    names: &CSharpNames,
) -> Result<()> {
    let key_type = names.compound_key_type_name(table_name, index)?;
    content.raw_fmt(format_args!(
        "    {access_modifier} readonly struct {key_type} : IEquatable<{key_type}>, IComparable<{key_type}>\n    {{\n"
    ));
    for field in &index.fields {
        content.raw_fmt(format_args!(
            "        public {} {} {{ get; }}\n",
            names.csharp_type(&field.code_type)?,
            names.property_name(&field.name)?
        ));
    }
    content.raw_fmt(format_args!("\n        public {key_type}("));
    content.raw_fmt(format_args!("{}", names.index_parameters(index)?));
    content.raw(")\n        {\n");
    for field in &index.fields {
        content.raw_fmt(format_args!(
            "            {} = {};\n",
            names.property_name(&field.name)?,
            names.local_name(&field.name)?
        ));
    }
    content.raw("        }\n\n");
    content.raw_fmt(format_args!(
        "        public bool Equals({key_type} other)\n        {{\n            return "
    ));
    content.raw_fmt(format_args!(
        "{}",
        index
            .fields
            .iter()
            .map(|field| {
                Ok(format!(
                    "EqualityComparer<{}>.Default.Equals({}, other.{})",
                    names.csharp_type(&field.code_type)?,
                    names.property_name(&field.name)?,
                    names.property_name(&field.name)?
                ))
            })
            .collect::<Result<Vec<_>>>()?
            .join(" && ")
    ));
    content.raw(";\n        }\n\n");
    content.raw_fmt(format_args!(
        "        public int CompareTo({key_type} other)\n        {{\n"
    ));
    for field in &index.fields {
        content.raw_fmt(format_args!(
            "            var {}Comparison = Comparer<{}>.Default.Compare({}, other.{});\n            if ({}Comparison != 0)\n            {{\n                return {}Comparison;\n            }}\n",
            names.local_name(&field.name)?,
            names.csharp_type(&field.code_type)?,
            names.property_name(&field.name)?,
            names.property_name(&field.name)?,
            names.local_name(&field.name)?,
            names.local_name(&field.name)?
        ));
    }
    content.raw("            return 0;\n        }\n\n");
    content.raw_fmt(format_args!(
        "        public override bool Equals(object? obj) => obj is {key_type} other && Equals(other);\n"
    ));
    content.raw("        public override int GetHashCode() => HashCode.Combine(");
    content.raw_fmt(format_args!(
        "{}",
        index
            .fields
            .iter()
            .map(|field| names.property_name(&field.name))
            .collect::<Result<Vec<_>>>()?
            .join(", ")
    ));
    content.raw(");\n    }\n\n");
    Ok(())
}

fn render_table_from_rows_method(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    names: &CSharpNames,
) -> Result<()> {
    let table_type = names.repository_type_name(&table.name)?;
    let row_type = names.row_type_name(&table.name)?;
    content.raw_fmt(format_args!(
        "\n        private static {table_type} FromRows({row_type}[] rows)\n        {{\n"
    ));
    for index in &table.indexes {
        let key_type = names.index_key_type(&table.name, index)?;
        let storage = names.index_storage_name(index)?;
        match index.build_plan() {
            IndexBuildPlan::Ordered { .. } => {
                content.raw_fmt(format_args!(
                    "            var {storage} = new ({key_type} Key, int RowIndex)[rows.Length];\n"
                ));
            }
            IndexBuildPlan::InsertUnique => {
                content.raw_fmt(format_args!(
                    "            var {storage} = new Dictionary<{key_type}, int>();\n"
                ));
            }
            IndexBuildPlan::GroupRows => {
                content.raw_fmt(format_args!(
                    "            var {storage}Builder = new Dictionary<{key_type}, List<int>>();\n"
                ));
            }
        }
    }
    if !table.indexes.is_empty() {
        content.raw("            for (var rowIndex = 0; rowIndex < rows.Length; rowIndex++)\n            {\n                var row = rows[rowIndex];\n");
        for index in &table.indexes {
            let key_expr = names.index_key_from_row(&table.name, index, "row")?;
            let storage = names.index_storage_name(index)?;
            match index.build_plan() {
                IndexBuildPlan::Ordered { .. } => {
                    content.raw_fmt(format_args!(
                        "                {storage}[rowIndex] = ({key_expr}, rowIndex);\n"
                    ));
                }
                IndexBuildPlan::InsertUnique => {
                    content.raw_fmt(format_args!(
                    "                var {storage}Key = {key_expr};\n                if ({storage}.ContainsKey({storage}Key))\n                {{\n                    throw new ConfigForgeRuntimeException(\"Duplicate unique index key for {table_type}.{index_name}\");\n                }}\n                {storage}.Add({storage}Key, rowIndex);\n",
                    index_name = index.name
                ));
                }
                IndexBuildPlan::GroupRows => {
                    content.raw_fmt(format_args!(
                    "                var {storage}Key = {key_expr};\n                if (!{storage}Builder.TryGetValue({storage}Key, out var {storage}Rows))\n                {{\n                    {storage}Rows = new List<int>();\n                    {storage}Builder.Add({storage}Key, {storage}Rows);\n                }}\n                {storage}Rows.Add(rowIndex);\n"
                ));
                }
            }
        }
        content.raw("            }\n");
    }
    for (index, check_duplicates) in crate::code_artifact::ordered_builds(&table.indexes) {
        let key_type = names.index_key_type(&table.name, index)?;
        let storage = names.index_storage_name(index)?;
        content.raw_fmt(format_args!(
            "            Array.Sort({storage}, (left, right) => Comparer<{key_type}>.Default.Compare(left.Key, right.Key));\n"
        ));
        if check_duplicates {
            content.raw_fmt(format_args!(
                "            for (var index = 1; index < {storage}.Length; index++)\n            {{\n                if (Comparer<{key_type}>.Default.Compare({storage}[index - 1].Key, {storage}[index].Key) == 0)\n                {{\n                    throw new ConfigForgeRuntimeException(\"Duplicate unique index key for {table_type}.{index_name}\");\n                }}\n            }}\n",
                index_name = index.name
            ));
        }
    }
    for index in crate::code_artifact::grouped_builds(&table.indexes) {
        let key_type = names.index_key_type(&table.name, index)?;
        let storage = names.index_storage_name(index)?;
        content.raw_fmt(format_args!(
            "            var {storage} = new Dictionary<{key_type}, int[]>();\n            foreach (var entry in {storage}Builder)\n            {{\n                {storage}.Add(entry.Key, entry.Value.ToArray());\n            }}\n"
        ));
    }
    content.raw_fmt(format_args!("            return new {table_type}(rows"));
    for index in &table.indexes {
        content.raw_fmt(format_args!(", {}", names.index_storage_name(index)?));
    }
    content.raw(");\n        }\n");
    Ok(())
}

fn render_index_lookup_methods(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    names: &CSharpNames,
) -> Result<()> {
    let row_type = names.row_type_name(&table.name)?;
    for index in &table.indexes {
        let method = names.index_function_name(index)?;
        let parameters = names.index_parameters(index)?;
        let key = names.index_key_from_parameters(&table.name, index)?;
        let storage = names.index_storage_name(index)?;
        if index.ordered {
            let lower_method = names.ordered_lower_bound_function_name(index)?;
            let upper_method = names.ordered_upper_bound_function_name(index)?;
            let range_method = names.ordered_range_function_name(index)?;
            if index.unique {
                content.raw_fmt(format_args!(
                    "\n        public {row_type}? {method}({parameters})\n        {{\n            var key = {key};\n            var index = ConfigForgeRuntimeReader.LowerBound({storage}, key);\n            if (index < {storage}.Length && Comparer<{}>.Default.Compare({storage}[index].Key, key) == 0)\n            {{\n                return _rows[{storage}[index].RowIndex];\n            }}\n            return null;\n        }}\n",
                    names.index_key_type(&table.name, index)?
                ));
            } else {
                content.raw_fmt(format_args!(
                    "\n        public IReadOnlyList<{row_type}> {method}({parameters})\n        {{\n            var key = {key};\n            var start = ConfigForgeRuntimeReader.LowerBound({storage}, key);\n            var end = ConfigForgeRuntimeReader.UpperBound({storage}, key);\n            return RowsFromOrderedRange({storage}, start, end);\n        }}\n"
                ));
            }
            content.raw_fmt(format_args!(
                "\n        public int {lower_method}({parameters})\n        {{\n            return ConfigForgeRuntimeReader.LowerBound({storage}, {key});\n        }}\n\n        public int {upper_method}({parameters})\n        {{\n            return ConfigForgeRuntimeReader.UpperBound({storage}, {key});\n        }}\n\n        public IReadOnlyList<{row_type}> {range_method}({min_parameters}, {max_parameters})\n        {{\n            var start = ConfigForgeRuntimeReader.LowerBound({storage}, {key_min});\n            var end = ConfigForgeRuntimeReader.UpperBound({storage}, {key_max});\n            return RowsFromOrderedRange({storage}, start, end);\n        }}\n",
                min_parameters = names.index_parameters_with_suffix(index, "Min")?,
                max_parameters = names.index_parameters_with_suffix(index, "Max")?,
                key_min = names.index_key_from_parameter_suffix(&table.name, index, "Min")?,
                key_max = names.index_key_from_parameter_suffix(&table.name, index, "Max")?
            ));
        } else if index.unique {
            content.raw_fmt(format_args!(
                "\n        public {row_type}? {method}({parameters})\n        {{\n            return {storage}.TryGetValue({key}, out var rowIndex) ? _rows[rowIndex] : null;\n        }}\n"
            ));
        } else {
            content.raw_fmt(format_args!(
                "\n        public IReadOnlyList<{row_type}> {method}({parameters})\n        {{\n            if (!{storage}.TryGetValue({key}, out var rowIndexes))\n            {{\n                return Array.Empty<{row_type}>();\n            }}\n            var rows = new {row_type}[rowIndexes.Length];\n            for (var index = 0; index < rowIndexes.Length; index++)\n            {{\n                rows[index] = _rows[rowIndexes[index]];\n            }}\n            return rows;\n        }}\n"
            ));
        }
    }
    if table.indexes.iter().any(|index| index.ordered) {
        content.raw_fmt(format_args!(
            "\n        private {row_type}[] RowsFromOrderedRange<TKey>((TKey Key, int RowIndex)[] entries, int start, int end)\n        {{\n            var length = Math.Max(0, end - start);\n            var rows = new {row_type}[length];\n            for (var offset = 0; offset < length; offset++)\n            {{\n                rows[offset] = _rows[entries[start + offset].RowIndex];\n            }}\n            return rows;\n        }}\n"
        ));
    }
    Ok(())
}
