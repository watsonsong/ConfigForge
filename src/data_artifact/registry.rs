// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::path::PathBuf;

use crate::{
    Result,
    artifact::ArtifactWriteStream,
    data::ExportTableView,
    meta::{LinkedTableMeta, TargetTags},
};

use super::RuntimeArtifactPlan;

/// Runtime table serialization format.
///
/// Implementations may be shared across worker threads. `plan_table_artifact` and
/// `serialize_table_to_stream` must therefore be thread-safe and reentrant;
/// plugins with internal mutable state must synchronize it themselves or use
/// per-task factory instances in a future registry model.
pub trait RuntimeTableFormat: Send + Sync {
    fn name(&self) -> &'static str;

    #[allow(dead_code)]
    fn aliases(&self) -> &'static [&'static str] {
        &[]
    }

    fn extension(&self) -> &'static str;

    fn plan_table_artifact(&self, table_meta: &LinkedTableMeta<'_>) -> Result<RuntimeArtifactPlan> {
        Ok(RuntimeArtifactPlan {
            table_name: table_meta.meta.name.clone(),
            path: PathBuf::from(format!("{}.{}", table_meta.meta.name, self.extension())),
        })
    }

    /// Primary artifact serialization API. Runtime table export uses this path
    /// directly after reserving the output path in `ArtifactSink`.
    fn serialize_table_to_stream(
        &self,
        table: &ExportTableView<'_, '_>,
        target_tags: &TargetTags,
        stream: &mut ArtifactWriteStream,
        workers: usize,
    ) -> Result<()>;

    #[cfg(test)]
    fn test_bytes(&self, table: &ExportTableView<'_, '_>, tags: &TargetTags) -> Result<Vec<u8>> {
        use crate::artifact::{ArtifactWriteMode, ArtifactWriter};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("table");
        let sink = ArtifactWriter::new(ArtifactWriteMode::Direct).open_sink();
        let mut stream = sink.create(&path)?;
        self.serialize_table_to_stream(table, tags, &mut stream, 1)?;
        stream.finish()?;
        sink.finish()?;
        Ok(std::fs::read(path).unwrap())
    }

    #[allow(dead_code)]
    fn matches(&self, format: &str) -> bool {
        self.name() == format || self.aliases().contains(&format)
    }
}
