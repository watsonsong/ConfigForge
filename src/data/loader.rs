// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use rayon::prelude::*;

use crate::{
    ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity, Result,
    diagnostic::code::{
        CF_DATA_DUPLICATE_KEY, CF_DATA_SOURCE_PATH_ESCAPE, CF_DATA_SOURCE_SCHEMA_INVALID,
    },
    path_util::{
        filesystem_aware_path_key, filesystem_path_is_within_root, lexical_normalize_path,
    },
};

use super::{
    CellSourceRow, CsvDataReader, DataLoadPlan, DataProvider, DataRow, DataSet, DataSourceLayout,
    DataSourcePlan, DataTable, RawSourceData, RowSource, RowSourceMetadata, SourceReadPlan,
    SourceRole,
};

#[derive(Debug, Clone)]
pub struct DataLoader {
    data_root: PathBuf,
}

impl DataLoader {
    pub fn new(data_root: impl Into<PathBuf>) -> Self {
        Self {
            data_root: data_root.into(),
        }
    }

    pub fn load(&self, plan: &DataLoadPlan) -> Result<DataSet> {
        Ok(self.read_sources(plan.source_read_plan())?.into_data_set())
    }

    pub fn load_with_pool(&self, plan: &DataLoadPlan, pool: &rayon::ThreadPool) -> Result<DataSet> {
        Ok(self
            .read_sources_with_pool(plan.source_read_plan(), pool)?
            .into_data_set())
    }

    pub fn read_sources(&self, plan: &SourceReadPlan) -> Result<RawSourceData> {
        let cache = super::xlsx::WorkbookCache::default();
        self.read_sources_with_reader(plan, |source| self.load_source_with_cache(source, &cache))
    }

    pub fn read_sources_with_pool(
        &self,
        plan: &SourceReadPlan,
        pool: &rayon::ThreadPool,
    ) -> Result<RawSourceData> {
        let cache = super::xlsx::WorkbookCache::default();
        self.read_sources_with_reader_and_pool(plan, pool, |source| {
            self.load_source_with_cache(source, &cache)
        })
    }

    pub(crate) fn read_sources_with_reader(
        &self,
        plan: &SourceReadPlan,
        mut reader: impl FnMut(&DataSourcePlan) -> Result<DataTable>,
    ) -> Result<RawSourceData> {
        let mut loaded = Vec::new();
        for (source_index, source) in plan.sources().iter().enumerate() {
            loaded.push((source_index, source, reader(source)?));
        }
        Ok(RawSourceData::new(merge_loaded_sources(loaded)?))
    }

    pub(crate) fn read_sources_with_reader_and_pool(
        &self,
        plan: &SourceReadPlan,
        pool: &rayon::ThreadPool,
        reader: impl Fn(&DataSourcePlan) -> Result<DataTable> + Sync,
    ) -> Result<RawSourceData> {
        let loaded = pool.install(|| {
            plan.sources()
                .par_iter()
                .enumerate()
                .map(|(index, source)| (index, source, reader(source)))
                .collect::<Vec<_>>()
        });

        let mut resolved = Vec::with_capacity(loaded.len());
        for (source_index, source, table) in loaded {
            resolved.push((source_index, source, table?));
        }
        Ok(RawSourceData::new(merge_loaded_sources(resolved)?))
    }

    // One root and workbook cache per build. Merge overrides only after selecting
    // each target's own ordered sources, preserving its source indices.
    pub(crate) fn read_shared<F: Fn(&DataSourcePlan, &[u8]) -> bool + Sync>(
        &self,
        plans: Vec<Option<SourceReadPlan>>,
        pool: &rayon::ThreadPool,
        probe: Option<F>,
        snapshot: &(dyn Fn(&DataSourcePlan) -> Option<Result<DataTable>> + Sync),
    ) -> Result<impl Iterator<Item = Result<Option<RawSourceData>>> + use<F>> {
        let cache = super::xlsx::WorkbookCache::default();
        let limit = (32 * 1024 * 1024).min(128 * 1024 * 1024 / pool.current_num_threads() as u64);
        Self::read_shared_with_reader(plans, pool, &|source| match &probe {
            Some(probe) => self.load_snapshot(source, limit, |bytes| probe(source, bytes)),
            None => snapshot(source).unwrap_or_else(|| self.load_source_with_cache(source, &cache)),
        })
    }

    pub(super) fn read_shared_with_reader(
        plans: Vec<Option<SourceReadPlan>>,
        pool: &rayon::ThreadPool,
        reader: &(dyn Fn(&DataSourcePlan) -> Result<DataTable> + Sync),
    ) -> Result<impl Iterator<Item = Result<Option<RawSourceData>>> + use<>> {
        let mut indices = std::collections::HashMap::new();
        let mut unique = Vec::new();
        for source in plans.iter().flatten().flat_map(SourceReadPlan::sources) {
            let (_, uses) = indices.entry(source.clone()).or_insert_with(|| {
                unique.push(source);
                (unique.len() - 1, 0usize)
            });
            *uses += 1;
        }
        let tables = pool.install(|| {
            unique
                .par_iter()
                .map(|source| reader(source))
                .collect::<Vec<_>>()
        });
        let tables = tables.into_iter().collect::<Result<Vec<_>>>()?;
        // Materialize just one target at a time. Move the table on its last use.
        let mut tables = tables.into_iter().map(Some).collect::<Vec<_>>();
        Ok(plans.into_iter().map(move |plan| {
            plan.map(|plan| {
                let loaded = plan
                    .sources()
                    .iter()
                    .enumerate()
                    .map(|(i, source)| {
                        let (index, remaining) = indices.get_mut(source).expect("planned source");
                        *remaining -= 1;
                        let table = &mut tables[*index];
                        let data = if *remaining == 0 {
                            table.take().expect("last source use")
                        } else {
                            table.as_ref().expect("shared source").clone()
                        };
                        (i, source, data)
                    })
                    .collect();
                merge_loaded_sources(loaded).map(RawSourceData::new)
            })
            .transpose()
        }))
    }

    /// CSV snapshot readers already attach the planned path and record
    /// numbers. A sole plain base source also has the final ordinal (zero).
    pub(crate) fn read_independent(
        &self,
        plan: &SourceReadPlan,
        pool: &rayon::ThreadPool,
        limit: u64,
        reuse: impl Fn(&str, &[u8]) -> bool + Sync,
    ) -> Result<RawSourceData> {
        if let [source] = plan.sources()
            && source.provider == DataProvider::Csv
            && source.sheet.is_none()
            && source.fragments.is_empty()
            && source.primary_key_fields.is_empty()
            && source.role == SourceRole::Base
            && source.layout == DataSourceLayout::CollectionRecords
        {
            let table = match self.snapshot(source, limit) {
                Some((_, bytes)) if reuse(&source.table_name, &bytes) => {
                    DataTable::new(&source.table_name, Vec::<DataRow>::new())
                }
                Some((path, bytes)) => Self::parse_snapshot(source, &path, &bytes)?,
                None => {
                    // Oversized inputs can use the same final row metadata
                    // without keeping an input snapshot or claiming a hit.
                    let path = resolve_source_path(&self.data_root, source)?;
                    CsvDataReader::planned(source, &path)?
                }
            };
            return DataSet::try_new(vec![table]).map(RawSourceData::new);
        }
        self.read_sources_with_reader_and_pool(plan, pool, |source| {
            self.load_snapshot(source, limit, |bytes| reuse(&source.table_name, bytes))
        })
    }

    // The build has checked that every source names the same XLSX.
    // Keep a single bounded package alive and open it once on a miss.
    pub(crate) fn read_workbook(
        &self,
        plan: &SourceReadPlan,
        pool: &rayon::ThreadPool,
        reuse: impl FnOnce(&[u8]) -> bool,
    ) -> Result<RawSourceData> {
        let first = &plan.sources()[0];
        let Some((path, bytes)) = self.snapshot(first, 32 * 1024 * 1024) else {
            return self.read_sources_with_pool(plan, pool);
        };
        if reuse(&bytes) {
            return self.read_sources_with_reader(plan, |source| {
                Ok(DataTable::new(&source.table_name, Vec::<DataRow>::new()))
            });
        }
        let mut read = super::xlsx::workbook_reader(first, &path, &bytes)?;
        self.read_sources_with_reader(plan, &mut read)
    }

    /// The bytes used for incremental identity must be the same ones parsed
    /// on a miss. Limit the extra allocation, including when a file grows.
    pub(crate) fn load_snapshot(
        &self,
        source: &DataSourcePlan,
        limit: u64,
        reuse: impl FnOnce(&[u8]) -> bool,
    ) -> Result<DataTable> {
        let Some((path, bytes)) = self.snapshot(source, limit) else {
            return self.load_source(source);
        };
        if reuse(&bytes) {
            return Ok(DataTable::new(&source.table_name, Vec::<DataRow>::new()));
        }
        Self::parse_snapshot(source, &path, &bytes)
    }

    pub(crate) fn snapshot(
        &self,
        source: &DataSourcePlan,
        limit: u64,
    ) -> Option<(PathBuf, Vec<u8>)> {
        let path = resolve_source_path(&self.data_root, source).ok()?;
        let bytes = Self::snapshot_bytes(&path, limit)?;
        Some((path, bytes))
    }

    // Scope the root to one batch of existing files. Resolve every leaf,
    // including symlinks, before opening its checked canonical spelling.
    // Ambiguous paths and errors use the ordinary diagnostic-producing loader.
    pub(crate) fn snapshot_batch(
        &self,
        limit: u64,
    ) -> Option<impl Fn(&DataSourcePlan) -> Option<(PathBuf, Vec<u8>)> + Sync> {
        let root = lexical_normalize_path(&self.data_root);
        let boundary = root.canonicalize().ok()?;
        Some(move |source: &DataSourcePlan| {
            let path = lexical_normalize_path(&root.join(&source.path));
            if !path.starts_with(&root) {
                return None;
            }
            let canonical = path.canonicalize().ok()?;
            if !canonical.starts_with(&boundary) {
                return None;
            }
            let bytes = Self::snapshot_bytes(&canonical, limit)?;
            Some((path, bytes))
        })
    }

    fn snapshot_bytes(path: &Path, limit: u64) -> Option<Vec<u8>> {
        use std::{fs::File, io::Read};
        let meta = path.metadata().ok()?;
        if !meta.is_file() || meta.len() > limit {
            return None;
        }
        let mut bytes = Vec::with_capacity(meta.len() as usize + 1);
        File::open(path)
            .ok()?
            .take(meta.len() + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() as u64 == meta.len()).then_some(bytes)
    }

    pub(crate) fn parse_snapshot(
        source: &DataSourcePlan,
        path: &Path,
        bytes: &[u8],
    ) -> Result<DataTable> {
        match source.provider {
            DataProvider::Csv => CsvDataReader::snapshot(source, path, bytes),
            DataProvider::Xlsx => super::xlsx::snapshot(source, path, bytes),
        }
    }

    pub fn load_source(&self, source: &DataSourcePlan) -> Result<DataTable> {
        self.load_source_with_cache(source, &super::xlsx::WorkbookCache::default())
    }

    fn load_source_with_cache(
        &self,
        source: &DataSourcePlan,
        cache: &super::xlsx::WorkbookCache,
    ) -> Result<DataTable> {
        let source_path = resolve_source_path(&self.data_root, source)?;
        match source.provider {
            DataProvider::Xlsx => cache.read(source, &source_path),
            DataProvider::Csv => match source.layout {
                DataSourceLayout::CollectionRecords => CsvDataReader::read_table_with_layout(
                    &source.table_name,
                    &source_path,
                    source.header_row,
                    source.data_start_row,
                ),
                DataSourceLayout::ObjectKeyValueRows => {
                    CsvDataReader::read_object_table_with_layout(
                        &source.table_name,
                        &source_path,
                        &source.fields,
                        source.header_row,
                        source.data_start_row,
                    )
                }
            },
        }
    }
}

pub(crate) fn resolve_source_path(data_root: &Path, source: &DataSourcePlan) -> Result<PathBuf> {
    let root = lexical_normalize_path(data_root);
    let joined = if source.path.is_absolute() {
        lexical_normalize_path(&source.path)
    } else {
        lexical_normalize_path(&root.join(&source.path))
    };
    if !(joined == root
        || joined.starts_with(&root)
        || filesystem_path_is_within_root(&joined, &root))
    {
        return Err(source_path_escape_error(
            source,
            &root,
            format!(
                "table `{}` source `{}` escapes data root `{}`",
                source.table_name,
                source.path.display(),
                root.display()
            ),
            "path within data root",
        ));
    }
    let root_key = filesystem_aware_path_key(&root).unwrap_or_else(|| root.clone());
    let source_key = filesystem_aware_path_key(&joined).unwrap_or_else(|| joined.clone());
    if !(source_key == root_key || source_key.starts_with(&root_key)) {
        return Err(source_path_escape_error(
            source,
            &root,
            format!(
                "table `{}` source `{}` escapes data root `{}` through filesystem alias",
                source.table_name,
                source.path.display(),
                root.display()
            ),
            "filesystem path within data root without alias escape",
        ));
    }
    Ok(joined)
}

pub(crate) fn merge_loaded_sources(
    loaded: Vec<(usize, &DataSourcePlan, DataTable)>,
) -> Result<DataSet> {
    let mut table_order = Vec::new();
    let mut merged: BTreeMap<String, PendingTable> = BTreeMap::new();
    for (source_index, source, table) in loaded {
        if !merged.contains_key(&source.table_name) {
            table_order.push(source.table_name.clone());
        }
        let pending = merged.entry(source.table_name.clone()).or_default();
        pending.apply_source(source_index, source, table)?;
    }

    let mut tables = Vec::with_capacity(table_order.len());
    for table_name in table_order {
        if let Some(pending) = merged.remove(&table_name) {
            tables.push(DataTable::from_source_rows(
                table_name,
                pending.rows,
                pending.row_sources,
                pending.cell_sources,
            )?);
        }
    }
    DataSet::try_new(tables)
}

#[derive(Default)]
struct PendingTable {
    rows: Vec<DataRow>,
    row_sources: Vec<RowSource>,
    cell_sources: Vec<CellSourceRow>,
    primary_key_index: BTreeMap<Vec<String>, usize>,
}

impl PendingTable {
    fn apply_source(
        &mut self,
        source_index: usize,
        source: &DataSourcePlan,
        table: DataTable,
    ) -> Result<()> {
        let mut source = source.clone();
        source.sheet = table
            .row_sources
            .first()
            .and_then(|row| row.source_sheet.clone())
            .or(source.sheet);
        let source = &source;
        match (source.layout, source.role) {
            (DataSourceLayout::CollectionRecords, SourceRole::Base) => {
                self.append_base_rows(source_index, source, table)
            }
            (DataSourceLayout::CollectionRecords, SourceRole::Override) => {
                self.apply_override_rows(source_index, source, table)
            }
            (DataSourceLayout::ObjectKeyValueRows, SourceRole::Base) => {
                self.merge_object_base(source_index, source, table)
            }
            (DataSourceLayout::ObjectKeyValueRows, SourceRole::Override) => {
                self.apply_object_override(source_index, source, table)
            }
        }
    }

    fn append_base_rows(
        &mut self,
        source_index: usize,
        source: &DataSourcePlan,
        mut table: DataTable,
    ) -> Result<()> {
        let mut header = None;
        let metadata = RowSourceMetadata::planned(source_index, source);
        let count = table.rows.len();
        table
            .cell_sources
            .resize_with(count, CellSourceRow::default);
        table.row_sources.truncate(count);
        for (row_index, row) in table.rows.iter().enumerate() {
            table.cell_sources[row_index].retag(&source.path, &mut header);
            let source_row_number = if let Some(info) = table.row_sources.get_mut(row_index) {
                *info = metadata.row(info.source_row_number);
                info.source_row_number
            } else {
                table.row_sources.push(metadata.row(row_index + 1));
                row_index + 1
            };
            let key = primary_key_for_row(source, source_row_number, row)?;
            if let Some(key) = key {
                if self.primary_key_index.contains_key(&key) {
                    return Err(source_duplicate_key_error(
                        source,
                        source_row_number,
                        format!(
                            "table `{}` source `{}` row {} duplicates primary key `{}` before override_sources can be applied",
                            source.table_name,
                            source.path.display(),
                            source_row_number,
                            format_key(&key)
                        ),
                        format_key(&key),
                    ));
                }
                self.primary_key_index
                    .insert(key, self.rows.len() + row_index);
            }
        }
        // Reuse all three aligned buffers from the first nonempty source.
        if self.rows.is_empty() {
            self.rows = table.rows;
            self.row_sources = table.row_sources;
            self.cell_sources = table.cell_sources;
        } else {
            self.rows.append(&mut table.rows);
            self.row_sources.append(&mut table.row_sources);
            self.cell_sources.append(&mut table.cell_sources);
        }
        Ok(())
    }

    fn apply_override_rows(
        &mut self,
        source_index: usize,
        source: &DataSourcePlan,
        table: DataTable,
    ) -> Result<()> {
        let mut header = None;
        let metadata = RowSourceMetadata::planned(source_index, source);
        let mut cells = table.cell_sources.into_iter();
        for (row_index, row) in table.rows.into_iter().enumerate() {
            let mut cell_sources = cells.next().unwrap_or_default();
            cell_sources.retag(&source.path, &mut header);
            let source_row_number = table
                .row_sources
                .get(row_index)
                .map(|source| source.source_row_number)
                .unwrap_or(row_index + 1);
            let key = primary_key_for_row(source, source_row_number, &row)?.ok_or_else(|| {
                source_schema_error(
                    source,
                    Some(source_row_number),
                    format!(
                        "table `{}` override source `{}` row {} cannot be applied because no primary key fields were configured",
                        source.table_name,
                        source.path.display(),
                        source_row_number
                    ),
                    "<missing primary key fields>",
                    "primary index fields for override_sources",
                )
            })?;
            let target_row = self.primary_key_index.get(&key).copied().ok_or_else(|| {
                source_schema_error(
                    source,
                    Some(source_row_number),
                    format!(
                        "table `{}` override source `{}` row {} references missing base primary key `{}`",
                        source.table_name,
                        source.path.display(),
                        source_row_number,
                        format_key(&key)
                    ),
                    format_key(&key),
                    "existing base primary key",
                )
            })?;
            let replaces = self.row_sources[target_row].trace();
            self.rows[target_row] = row;
            self.cell_sources[target_row] = cell_sources;
            let mut replacement = metadata.row(source_row_number);
            replacement.replaces = Some(Box::new(replaces));
            self.row_sources[target_row] = replacement;
        }
        Ok(())
    }

    fn merge_object_base(
        &mut self,
        source_index: usize,
        source: &DataSourcePlan,
        table: DataTable,
    ) -> Result<()> {
        let (row, source_row_number, cell_sources) = object_singleton_parts(table, source)?;
        let cell_sources = retag_cell_sources(cell_sources, source);
        if self.rows.is_empty() {
            self.rows.push(DataRow::new());
            self.cell_sources.push(CellSourceRow::default());
            self.row_sources
                .push(RowSourceMetadata::planned(source_index, source).row(source_row_number));
        }

        for (field_path, value) in row {
            if self.rows[0].contains_key(&field_path) {
                let duplicate_row_number = cell_sources
                    .get(&field_path)
                    .map(|cell| cell.source_row_number)
                    .unwrap_or(source_row_number);
                return Err(object_duplicate_key_error(
                    source,
                    duplicate_row_number,
                    &field_path,
                ));
            }
            if let Some(cell_source) = cell_sources.get(&field_path).cloned() {
                self.cell_sources[0].insert(field_path.clone(), cell_source);
            }
            self.rows[0].insert(field_path, value);
        }
        Ok(())
    }

    fn apply_object_override(
        &mut self,
        source_index: usize,
        source: &DataSourcePlan,
        table: DataTable,
    ) -> Result<()> {
        let (row, source_row_number, cell_sources) = object_singleton_parts(table, source)?;
        let cell_sources = retag_cell_sources(cell_sources, source);
        if self.rows.is_empty() {
            self.rows.push(DataRow::new());
            self.cell_sources.push(CellSourceRow::default());
            self.row_sources
                .push(RowSourceMetadata::planned(source_index, source).row(source_row_number));
        }

        for (field_path, value) in row {
            if !self.rows[0].contains_key(&field_path) {
                let missing_row_number = cell_sources
                    .get(&field_path)
                    .map(|cell| cell.source_row_number)
                    .unwrap_or(source_row_number);
                return Err(object_source_schema_error(
                    source,
                    Some(missing_row_number),
                    format!(
                        "table `{}` override source `{}` field path `{}` cannot be applied because the base ObjectTable does not contain that field path",
                        source.table_name,
                        source.path.display(),
                        field_path
                    ),
                    field_path,
                    "existing base ObjectTable field path",
                    "Move new ObjectTable keys to base sources, or add an explicit upsert policy before using override_sources to add keys.",
                ));
            }
            if let Some(cell_source) = cell_sources.get(&field_path).cloned() {
                self.cell_sources[0].insert(field_path.clone(), cell_source);
            }
            self.rows[0].insert(field_path, value);
        }
        Ok(())
    }
}

fn object_singleton_parts(
    table: DataTable,
    source: &DataSourcePlan,
) -> Result<(DataRow, usize, CellSourceRow)> {
    let DataTable {
        rows,
        row_sources,
        cell_sources,
        ..
    } = table;
    let row_count = rows.len();
    let mut rows = rows.into_iter();
    let row = rows.next().ok_or_else(|| {
        object_source_schema_error(
            source,
            None,
            format!(
                "table `{}` source `{}` produced no ObjectTable singleton row",
                source.table_name,
                source.path.display()
            ),
            "0 rows",
            "one ObjectTable singleton row",
            "Check ObjectTable CSV reader output.",
        )
    })?;
    if row_count != 1 {
        return Err(object_source_schema_error(
            source,
            None,
            format!(
                "table `{}` source `{}` produced {} rows for ObjectTable key/value layout",
                source.table_name,
                source.path.display(),
                row_count
            ),
            format!("{row_count} rows"),
            "one ObjectTable singleton row",
            "Check ObjectTable source layout and reader output.",
        ));
    }
    let source_row_number = row_sources
        .first()
        .map(|source| source.source_row_number)
        .unwrap_or(source.data_start_row);
    let cell_sources = cell_sources.into_iter().next().unwrap_or_default();
    Ok((row, source_row_number, cell_sources))
}

fn retag_cell_sources(mut cell_sources: CellSourceRow, source: &DataSourcePlan) -> CellSourceRow {
    for cell_source in cell_sources.values_mut() {
        cell_source.source_path.clone_from(&source.path);
    }
    cell_sources
}

fn primary_key_for_row(
    source: &DataSourcePlan,
    source_row_number: usize,
    row: &DataRow,
) -> Result<Option<Vec<String>>> {
    if source.primary_key_fields.is_empty() {
        return Ok(None);
    }
    let mut key = Vec::with_capacity(source.primary_key_fields.len());
    for field in &source.primary_key_fields {
        let value = row.get(field).ok_or_else(|| {
            source_schema_error(
                source,
                Some(source_row_number),
                format!(
                    "table `{}` source `{}` row {} is missing primary index field `{}`",
                    source.table_name,
                    source.path.display(),
                    source_row_number,
                    field
                ),
                "<missing>",
                format!("primary index field `{field}`"),
            )
        })?;
        if value.trim().is_empty() {
            return Err(source_schema_error(
                source,
                Some(source_row_number),
                format!(
                    "table `{}` source `{}` row {} has empty primary index field `{}`",
                    source.table_name,
                    source.path.display(),
                    source_row_number,
                    field
                ),
                "<empty>",
                format!("non-empty primary index field `{field}`"),
            ));
        }
        key.push(value.clone());
    }
    Ok(Some(key))
}

fn format_key(key: &[String]) -> String {
    key.join(",")
}

fn source_path_escape_error(
    source: &DataSourcePlan,
    root: &Path,
    message: String,
    expected: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_DATA_SOURCE_PATH_ESCAPE,
            DiagnosticSeverity::Error,
            message,
            DiagnosticLocation {
                source_path: Some(source.path.clone()),
                source_sheet: source.sheet.clone(),
                table: Some(source.table_name.clone()),
                ..DiagnosticLocation::default()
            },
        )
        .with_source("data.loader")
        .with_domain("data")
        .with_current_value(source.path.display().to_string())
        .with_expected(expected)
        .with_hint(format!(
            "Use a source path under data root `{}`.",
            root.display()
        )),
    )
}

fn source_schema_error(
    source: &DataSourcePlan,
    source_row_number: Option<usize>,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_DATA_SOURCE_SCHEMA_INVALID,
            DiagnosticSeverity::Error,
            message,
            DiagnosticLocation {
                source_path: Some(source.path.clone()),
                source_sheet: source.sheet.clone(),
                table: Some(source.table_name.clone()),
                source_row_number,
                ..DiagnosticLocation::default()
            },
        )
        .with_source("data.loader")
        .with_domain("data")
        .with_current_value(current_value)
        .with_expected(expected)
        .with_hint("Check source primary key and override source configuration."),
    )
}

fn object_source_schema_error(
    source: &DataSourcePlan,
    source_row_number: Option<usize>,
    message: String,
    current_value: impl Into<String>,
    expected: impl Into<String>,
    hint: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_DATA_SOURCE_SCHEMA_INVALID,
            DiagnosticSeverity::Error,
            message,
            DiagnosticLocation {
                source_path: Some(source.path.clone()),
                source_sheet: source.sheet.clone(),
                table: Some(source.table_name.clone()),
                source_row_number,
                ..DiagnosticLocation::default()
            },
        )
        .with_source("data.loader")
        .with_domain("data")
        .with_current_value(current_value)
        .with_expected(expected)
        .with_hint(hint),
    )
}

fn source_duplicate_key_error(
    source: &DataSourcePlan,
    source_row_number: usize,
    message: String,
    current_value: impl Into<String>,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_DATA_DUPLICATE_KEY,
            DiagnosticSeverity::Error,
            message,
            DiagnosticLocation {
                source_path: Some(source.path.clone()),
                source_sheet: source.sheet.clone(),
                table: Some(source.table_name.clone()),
                source_row_number: Some(source_row_number),
                ..DiagnosticLocation::default()
            },
        )
        .with_source("data.loader")
        .with_domain("data")
        .with_current_value(current_value)
        .with_expected("unique base primary key before override_sources")
        .with_hint("Remove duplicate base rows or adjust the primary index."),
    )
}

fn object_duplicate_key_error(
    source: &DataSourcePlan,
    source_row_number: usize,
    field_path: &str,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_DATA_DUPLICATE_KEY,
            DiagnosticSeverity::Error,
            format!(
                "table `{}` source `{}` row {} duplicates ObjectTable field path `{}` from an earlier base source",
                source.table_name,
                source.path.display(),
                source_row_number,
                field_path
            ),
            DiagnosticLocation {
                source_path: Some(source.path.clone()),
                source_sheet: source.sheet.clone(),
                table: Some(source.table_name.clone()),
                source_row_number: Some(source_row_number),
                ..DiagnosticLocation::default()
            },
        )
        .with_source("data.loader")
        .with_domain("data")
        .with_current_value(field_path)
        .with_expected("unique ObjectTable field path across base sources")
        .with_hint("Move replacement values to override_sources instead of duplicating base ObjectTable keys."),
    )
}
