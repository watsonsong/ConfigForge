// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::options::JavaCodegenOptions;
use super::types::JavaNames;
use crate::Result;
use crate::code_artifact::IndexBuildPlan;
use crate::generator::{CodeIndex, CodeTable, CodeWriterLike};

pub(super) fn render_java_table(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    names: &JavaNames,
    options: &JavaCodegenOptions,
) -> Result<()> {
    let final_modifier = if options.emit_final { " final" } else { "" };
    let table_type = names.repository_type_name(&table.name)?;
    let row_type = names.row_type_name(&table.name)?;
    content.raw_fmt(format_args!(
        "    public static{} class {} {{\n",
        final_modifier, table_type
    ));
    content.raw_fmt(format_args!(
        "        public static final String DATA_FILE = \"{}\";\n",
        table.data_file
    ));
    if let Some(revision) = table.schema_revision {
        content.raw_fmt(format_args!(
            "        public static final long EXPECTED_SCHEMA_REVISION = Long.parseUnsignedLong(\"{revision}\");\n"
        ));
    }
    content.raw_fmt(format_args!(
        "        private final {}[] rows;\n\n",
        row_type
    ));
    for index in &table.indexes {
        let key_type = names.index_key_type(&table.name, index)?;
        let storage = names.index_storage_name(index)?;
        match index.build_plan() {
            IndexBuildPlan::Ordered { .. } => {
                let entry_type = names.ordered_entry_type_name(&table.name, index)?;
                content.raw_fmt(format_args!(
                    "        private final {entry_type}[] {storage};\n"
                ));
            }
            IndexBuildPlan::InsertUnique => {
                content.raw_fmt(format_args!(
                    "        private final Map<{key_type}, Integer> {storage};\n"
                ));
            }
            IndexBuildPlan::GroupRows => {
                content.raw_fmt(format_args!(
                    "        private final Map<{key_type}, int[]> {storage};\n"
                ));
            }
        }
    }
    if !table.indexes.is_empty() {
        content.raw("\n");
    }
    content.raw_fmt(format_args!(
        "        private {}({}[] rows",
        table_type, row_type
    ));
    for index in &table.indexes {
        let key_type = names.index_key_type(&table.name, index)?;
        let storage = names.index_storage_name(index)?;
        match index.build_plan() {
            IndexBuildPlan::Ordered { .. } => {
                let entry_type = names.ordered_entry_type_name(&table.name, index)?;
                content.raw_fmt(format_args!(", {entry_type}[] {storage}"));
            }
            IndexBuildPlan::InsertUnique => {
                content.raw_fmt(format_args!(", Map<{key_type}, Integer> {storage}"));
            }
            IndexBuildPlan::GroupRows => {
                content.raw_fmt(format_args!(", Map<{key_type}, int[]> {storage}"));
            }
        }
    }
    content.raw(") {\n            this.rows = rows;\n");
    for index in &table.indexes {
        let storage = names.index_storage_name(index)?;
        content.raw_fmt(format_args!("            this.{storage} = {storage};\n"));
    }
    content.raw("        }\n\n");
    content.raw_fmt(format_args!(
        "        public static {table_type} load(ConfigForgeRuntimeDataLoader loader) {{\n"
    ));
    content.raw("            ConfigForgeRuntimeDataReader reader = loader.open(DATA_FILE);\n");
    content.raw("            try {\n");
    if table.schema_revision.is_some() {
        content.raw("                Long schemaRevision = reader.schemaRevision();\n                if (schemaRevision != null && schemaRevision.longValue() != EXPECTED_SCHEMA_REVISION) {\n                    throw new ConfigForgeRuntimeException(\"Schema revision mismatch for '\" + DATA_FILE + \"': expected \" + EXPECTED_SCHEMA_REVISION + \", got \" + schemaRevision);\n                }\n");
    }
    content.raw("                int rowCount = reader.readRowCount();\n");
    content.raw_fmt(format_args!(
        "                {row_type}[] rows = new {row_type}[rowCount];\n"
    ));
    content.raw("                for (int rowIndex = 0; rowIndex < rowCount; rowIndex++) {\n");
    content.raw("                    reader.enterRow(rowIndex);\n");
    content.raw("                    try {\n");
    content.raw_fmt(format_args!(
        "                        rows[rowIndex] = {}(reader);\n",
        names.read_type_function_name(&format!("{}_row", table.name))?
    ));
    content.raw("                    } finally {\n");
    content.raw("                        reader.exitRow();\n");
    content.raw("                    }\n");
    content.raw("                }\n");
    content.raw("                reader.ensureExhausted();\n");
    content.raw_fmt(format_args!("                return fromRows(rows);\n"));
    content.raw("            } catch (RuntimeException error) {\n");
    content.raw("                throw new ConfigForgeRuntimeException(\"Failed to load table '\" + DATA_FILE + \"'\", error);\n");
    content.raw("            }\n");
    content.raw("        }\n\n");
    content.raw("        public int size() { return rows.length; }\n");
    content.raw_fmt(format_args!(
        "        public {} rowAt(int index) {{ return rows[index]; }}\n",
        row_type
    ));
    render_table_from_rows_method(content, table, names)?;
    render_index_lookup_methods(content, table, names)?;
    render_table_link_method(content, table, names)?;
    content.raw("    }\n\n");
    Ok(())
}

fn render_table_link_method(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    names: &JavaNames,
) -> Result<()> {
    if !table.has_relations() {
        return Ok(());
    }
    content.raw("\n        public void link(GameDataAccess data) {\n");
    for relation in table.relations() {
        let foreign_key = relation.foreign_key;
        let method = names.relation_function_name(foreign_key)?;
        content.raw_fmt(format_args!(
            "            for ({} row : rows) {{\n                row.{method}(data);\n            }}\n",
            names.row_type_name(&table.name)?
        ));
    }
    content.raw("        }\n");
    Ok(())
}

pub(super) fn render_compound_key_type(
    content: &mut impl CodeWriterLike,
    table_name: &str,
    index: &CodeIndex,
    names: &JavaNames,
    options: &JavaCodegenOptions,
) -> Result<()> {
    let final_modifier = if options.emit_final { " final" } else { "" };
    let key_type = names.compound_key_type_name(table_name, index)?;
    content.raw_fmt(format_args!(
        "    private static{} class {key_type} implements Comparable<{key_type}> {{\n",
        final_modifier
    ));
    for field in &index.fields {
        content.raw_fmt(format_args!(
            "        private final {} {};\n",
            names.java_type_ref(&field.code_type, true)?,
            names.field_name(&field.name)?
        ));
    }
    content.raw_fmt(format_args!(
        "\n        private {key_type}({}) {{\n",
        names.index_parameters(index)?
    ));
    for field in &index.fields {
        let field_name = names.field_name(&field.name)?;
        let local_name = names.local_name(&field.name)?;
        content.raw_fmt(format_args!(
            "            this.{field_name} = {local_name};\n"
        ));
    }
    content.raw("        }\n\n");
    content.raw("        @Override\n");
    content.raw("        public boolean equals(Object other) {\n");
    content.raw_fmt(format_args!(
        "            if (!(other instanceof {key_type})) {{ return false; }}\n"
    ));
    content.raw_fmt(format_args!(
        "            {key_type} key = ({key_type}) other;\n"
    ));
    let equals_expr = index
        .fields
        .iter()
        .map(|field| {
            let field_name = names.field_name(&field.name)?;
            Ok(format!("Objects.equals({field_name}, key.{field_name})"))
        })
        .collect::<Result<Vec<_>>>()?
        .join(" && ");
    content.raw_fmt(format_args!("            return {equals_expr};\n"));
    content.raw("        }\n\n");
    content.raw("        @Override\n");
    content.raw("        public int hashCode() {\n");
    content.raw_fmt(format_args!(
        "            return Objects.hash({});\n",
        index
            .fields
            .iter()
            .map(|field| names.field_name(&field.name))
            .collect::<Result<Vec<_>>>()?
            .join(", ")
    ));
    content.raw("        }\n");
    content.raw("\n        @Override\n");
    content.raw_fmt(format_args!(
        "        public int compareTo({key_type} other) {{\n"
    ));
    for field in &index.fields {
        let field_name = names.field_name(&field.name)?;
        let local_name = names.local_name(&field.name)?;
        content.raw_fmt(format_args!(
            "            int {local_name}Comparison = ConfigForgeRuntimeReader.compareValues({field_name}, other.{field_name});\n"
        ));
        content.raw_fmt(format_args!(
            "            if ({local_name}Comparison != 0) {{ return {local_name}Comparison; }}\n"
        ));
    }
    content.raw("            return 0;\n");
    content.raw("        }\n");
    content.raw("    }\n\n");
    Ok(())
}

pub(super) fn render_ordered_entry_type(
    content: &mut impl CodeWriterLike,
    table_name: &str,
    index: &CodeIndex,
    names: &JavaNames,
    options: &JavaCodegenOptions,
) -> Result<()> {
    let final_modifier = if options.emit_final { " final" } else { "" };
    let entry_type = names.ordered_entry_type_name(table_name, index)?;
    let key_type = names.index_key_type(table_name, index)?;
    content.raw_fmt(format_args!(
        "    private static{} class {entry_type} {{\n",
        final_modifier
    ));
    content.raw_fmt(format_args!("        private final {key_type} key;\n"));
    content.raw("        private final int rowIndex;\n\n");
    content.raw_fmt(format_args!(
        "        private {entry_type}({key_type} key, int rowIndex) {{\n"
    ));
    content.raw("            this.key = key;\n");
    content.raw("            this.rowIndex = rowIndex;\n");
    content.raw("        }\n");
    content.raw("    }\n\n");
    Ok(())
}

fn render_table_from_rows_method(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    names: &JavaNames,
) -> Result<()> {
    let table_type = names.repository_type_name(&table.name)?;
    let row_type = names.row_type_name(&table.name)?;
    content.raw_fmt(format_args!(
        "\n        private static {table_type} fromRows({row_type}[] rows) {{\n"
    ));
    for index in &table.indexes {
        let key_type = names.index_key_type(&table.name, index)?;
        let storage = names.index_storage_name(index)?;
        match index.build_plan() {
            IndexBuildPlan::Ordered { .. } => {
                let entry_type = names.ordered_entry_type_name(&table.name, index)?;
                content.raw_fmt(format_args!(
                    "            {entry_type}[] {storage} = new {entry_type}[rows.length];\n"
                ));
            }
            IndexBuildPlan::InsertUnique => {
                content.raw_fmt(format_args!(
                    "            Map<{key_type}, Integer> {storage} = new HashMap<>();\n"
                ));
            }
            IndexBuildPlan::GroupRows => {
                content.raw_fmt(format_args!(
                "            Map<{key_type}, List<Integer>> {storage}Builder = new HashMap<>();\n"
            ));
            }
        }
    }
    if !table.indexes.is_empty() {
        content.raw("            for (int rowIndex = 0; rowIndex < rows.length; rowIndex++) {\n");
        content.raw("                ");
        content.raw_fmt(format_args!("{} row = rows[rowIndex];\n", row_type));
        for index in &table.indexes {
            let key_expr = names.index_key_from_row(&table.name, index, "row")?;
            let storage = names.index_storage_name(index)?;
            match index.build_plan() {
                IndexBuildPlan::Ordered { .. } => {
                    let entry_type = names.ordered_entry_type_name(&table.name, index)?;
                    content.raw_fmt(format_args!(
                    "                {storage}[rowIndex] = new {entry_type}({key_expr}, rowIndex);\n"
                ));
                }
                IndexBuildPlan::InsertUnique => {
                    content.raw_fmt(format_args!(
                        "                {} {storage}Key = {key_expr};\n",
                        names.index_key_type(&table.name, index)?
                    ));
                    content.raw_fmt(format_args!(
                    "                if ({storage}.containsKey({storage}Key)) {{\n                    throw new ConfigForgeRuntimeException(\"Duplicate unique index key for {table_type}.{index_name}\");\n                }}\n",
                    index_name = index.name
                ));
                    content.raw_fmt(format_args!(
                        "                {storage}.put({storage}Key, rowIndex);\n"
                    ));
                }
                IndexBuildPlan::GroupRows => {
                    content.raw_fmt(format_args!(
                        "                {} {storage}Key = {key_expr};\n",
                        names.index_key_type(&table.name, index)?
                    ));
                    content.raw_fmt(format_args!(
                    "                List<Integer> {storage}Rows = {storage}Builder.get({storage}Key);\n"
                ));
                    content.raw_fmt(format_args!(
                    "                if ({storage}Rows == null) {{\n                    {storage}Rows = new ArrayList<>();\n                    {storage}Builder.put({storage}Key, {storage}Rows);\n                }}\n"
                ));
                    content.raw_fmt(format_args!(
                        "                {storage}Rows.add(rowIndex);\n"
                    ));
                }
            }
        }
        content.raw("            }\n");
    }
    for (index, check_duplicates) in crate::code_artifact::ordered_builds(&table.indexes) {
        let storage = names.index_storage_name(index)?;
        content.raw_fmt(format_args!(
            "            Arrays.sort({storage}, (left, right) -> ConfigForgeRuntimeReader.compareValues(left.key, right.key));\n"
        ));
        if check_duplicates {
            content.raw_fmt(format_args!(
                "            for (int index = 1; index < {storage}.length; index++) {{\n                if (ConfigForgeRuntimeReader.compareValues({storage}[index - 1].key, {storage}[index].key) == 0) {{\n                    throw new ConfigForgeRuntimeException(\"Duplicate unique index key for {table_type}.{index_name}\");\n                }}\n            }}\n",
                index_name = index.name
            ));
        }
    }
    for index in crate::code_artifact::grouped_builds(&table.indexes) {
        let key_type = names.index_key_type(&table.name, index)?;
        let storage = names.index_storage_name(index)?;
        content.raw_fmt(format_args!(
            "            Map<{key_type}, int[]> {storage} = new HashMap<>();\n"
        ));
        content.raw_fmt(format_args!(
            "            for (Map.Entry<{key_type}, List<Integer>> entry : {storage}Builder.entrySet()) {{\n"
        ));
        content.raw("                int[] rowIndexes = new int[entry.getValue().size()];\n");
        content.raw("                for (int index = 0; index < rowIndexes.length; index++) {\n");
        content.raw("                    rowIndexes[index] = entry.getValue().get(index);\n");
        content.raw("                }\n");
        content.raw_fmt(format_args!(
            "                {storage}.put(entry.getKey(), rowIndexes);\n"
        ));
        content.raw("            }\n");
    }
    content.raw_fmt(format_args!("            return new {table_type}(rows"));
    for index in &table.indexes {
        content.raw_fmt(format_args!(", {}", names.index_storage_name(index)?));
    }
    content.raw(");\n");
    content.raw("        }\n");
    Ok(())
}

fn render_index_lookup_methods(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    names: &JavaNames,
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
            let entry_type = names.ordered_entry_type_name(&table.name, index)?;
            if index.unique {
                let row_index_method = names.index_row_index_function_name(index)?;
                content.raw_fmt(format_args!(
                    "\n        private int {row_index_method}({parameters}) {{\n            {key_type} key = {key};\n            int index = lowerBound{entry_type}({storage}, key);\n            if (index < {storage}.length && ConfigForgeRuntimeReader.compareValues({storage}[index].key, key) == 0) {{\n                return {storage}[index].rowIndex;\n            }}\n            return -1;\n        }}\n\n        public {row_type} {method}({parameters}) {{\n            int rowIndex = {row_index_method}({args});\n            return rowIndex >= 0 ? rows[rowIndex] : null;\n        }}\n",
                    args = index
                        .fields
                        .iter()
                        .map(|field| names.local_name(&field.name))
                        .collect::<Result<Vec<_>>>()?
                        .join(", "),
                    key_type = names.index_key_type(&table.name, index)?
                ));
            } else {
                content.raw_fmt(format_args!(
                    "\n        public List<{row_type}> {method}({parameters}) {{\n            {key_type} key = {key};\n            int start = lowerBound{entry_type}({storage}, key);\n            int end = upperBound{entry_type}({storage}, key);\n            return rowsFrom{entry_type}Range({storage}, start, end);\n        }}\n",
                    key_type = names.index_key_type(&table.name, index)?
                ));
            }
            content.raw_fmt(format_args!(
                "\n        public int {lower_method}({parameters}) {{\n            return lowerBound{entry_type}({storage}, {key});\n        }}\n\n        public int {upper_method}({parameters}) {{\n            return upperBound{entry_type}({storage}, {key});\n        }}\n\n        public List<{row_type}> {range_method}({min_parameters}, {max_parameters}) {{\n            int start = lowerBound{entry_type}({storage}, {key_min});\n            int end = upperBound{entry_type}({storage}, {key_max});\n            return rowsFrom{entry_type}Range({storage}, start, end);\n        }}\n",
                min_parameters = names.index_parameters_with_suffix(index, "Min")?,
                max_parameters = names.index_parameters_with_suffix(index, "Max")?,
                key_min = names.index_key_from_parameter_suffix(&table.name, index, "Min")?,
                key_max = names.index_key_from_parameter_suffix(&table.name, index, "Max")?
            ));
            render_ordered_search_helpers(
                content,
                &row_type,
                &entry_type,
                &names.index_key_type(&table.name, index)?,
                &storage,
            )?;
        } else if index.unique {
            let row_index_method = names.index_row_index_function_name(index)?;
            content.raw_fmt(format_args!(
                "\n        private int {row_index_method}({parameters}) {{\n            Integer rowIndex = {storage}.get({key});\n            return rowIndex != null ? rowIndex : -1;\n        }}\n\n        public {row_type} {method}({parameters}) {{\n            int rowIndex = {row_index_method}({args});\n            return rowIndex >= 0 ? rows[rowIndex] : null;\n        }}\n",
                args = index
                    .fields
                    .iter()
                    .map(|field| names.local_name(&field.name))
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ));
        } else {
            content.raw_fmt(format_args!(
                "\n        public List<{row_type}> {method}({parameters}) {{\n            int[] rowIndexes = {storage}.get({key});\n            if (rowIndexes == null) {{\n                return Collections.emptyList();\n            }}\n            List<{row_type}> result = new ArrayList<>(rowIndexes.length);\n            for (int rowIndex : rowIndexes) {{\n                result.add(rows[rowIndex]);\n            }}\n            return Collections.unmodifiableList(result);\n        }}\n"
            ));
        }
    }
    Ok(())
}

fn render_ordered_search_helpers(
    content: &mut impl CodeWriterLike,
    row_type: &str,
    entry_type: &str,
    key_type: &str,
    storage: &str,
) -> Result<()> {
    content.raw_fmt(format_args!(
        "\n        private static int lowerBound{entry_type}({entry_type}[] entries, {key_type} key) {{\n            int low = 0;\n            int high = entries.length;\n            while (low < high) {{\n                int mid = low + ((high - low) / 2);\n                if (entries[mid].key.compareTo(key) < 0) {{\n                    low = mid + 1;\n                }} else {{\n                    high = mid;\n                }}\n            }}\n            return low;\n        }}\n\n        private static int upperBound{entry_type}({entry_type}[] entries, {key_type} key) {{\n            int low = 0;\n            int high = entries.length;\n            while (low < high) {{\n                int mid = low + ((high - low) / 2);\n                if (entries[mid].key.compareTo(key) <= 0) {{\n                    low = mid + 1;\n                }} else {{\n                    high = mid;\n                }}\n            }}\n            return low;\n        }}\n\n        private List<{row_type}> rowsFrom{entry_type}Range({entry_type}[] {storage}, int start, int end) {{\n            int length = Math.max(0, end - start);\n            List<{row_type}> result = new ArrayList<>(length);\n            for (int offset = 0; offset < length; offset++) {{\n                result.add(rows[{storage}[start + offset].rowIndex]);\n            }}\n            return Collections.unmodifiableList(result);\n        }}\n"
    ));
    Ok(())
}
