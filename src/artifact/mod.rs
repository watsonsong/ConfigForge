// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod model;
mod path;
mod publication;
mod writer;
pub(crate) use publication::{FragmentIndexes, Publication, hex};

#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub use model::{
    Artifact, ArtifactContent, ArtifactPlan, ArtifactWriteEntry, ArtifactWriteMode,
    ArtifactWriteResult, ArtifactWriter, PublicationSummary,
};
pub(crate) use writer::Reservation;
#[allow(unused_imports)]
pub use writer::{ArtifactProducer, ArtifactSink, ArtifactWriteStream};
