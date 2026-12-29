// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod conditions;
mod linked;
mod raw;
mod types;

pub(crate) use conditions::normalize_tag;
pub use conditions::{ExportCondition, RowExportPolicy, TagMatchMode, TargetTags};
pub use linked::{
    LinkedField, LinkedFieldMeta, LinkedForeignKeyMeta, LinkedFragmentMeta, LinkedFragmentPayload,
    LinkedIndexMeta, LinkedMetaModel, LinkedStructMeta, LinkedStructType, LinkedTableMeta,
};
pub use raw::{
    AssetExtensionPolicy, AssetInputKind, AssetKindMeta, AssetPathStyle, AssetRegexRuleMeta,
    AssetRegexTarget, AssetSearchPathConfig, AssetsConfig, ColorAlphaPolicy, ColorChannel,
    ColorFormat, ColorSpace, EnumMeta, EnumValueMeta, FieldForeignKeyMeta, FieldMeta,
    ForeignKeyDeclarationSite, ForeignKeyMeta, FragmentMeta, IndexMeta, IndexOrder, IndexValue,
    MetaModel, OrderDirection, ResolvedForeignKeyMeta, SourceRef, StructForeignKeyMeta, StructMeta,
    TableMeta, ValidatorMeta, ValidatorReportMeta, VectorFormat, list_element_type_name,
};
pub use types::{PrimitiveFieldType, TableKind, ValidationSeverity, ValueLayout};
