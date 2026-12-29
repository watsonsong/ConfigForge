// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Shared value vocabulary for defaults, validator arguments and export options.
//! Keep the existing Rust type identity, integer precision, date/time support and
//! option deserializer. Frontends construct these values directly without a
//! text or JSON round trip. Changing the storage type is a public API change.
pub(crate) use toml::de::Error as ConfigValueError;
pub use toml::{Table as ConfigTable, Value as ConfigValue};
