// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod config;
mod model;
mod named;
mod payload;
mod registry;
mod runtime;

#[cfg(test)]
mod tests;

pub(crate) use config::TargetDataConfig;
pub use model::{ExportedTable, ExportedTablePayload, ExportedValue};
pub(crate) use named::{can_borrow_row, named_row, write_named_table};
pub(crate) use payload::{build_exported_table_payload, collection_row};
pub(crate) use registry::RuntimeTableFormat;
pub use runtime::RuntimeArtifactPlan;

pub(crate) use runtime::{export_runtime_data_to_sink, runtime_table_artifacts};
