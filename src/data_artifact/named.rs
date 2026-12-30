// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::cell::Cell;

use serde::{
    Serialize, Serializer,
    ser::{Error, SerializeMap, SerializeSeq},
};

use super::{
    ExportedTablePayload, build_exported_table_payload, model::ExportedTableMeta,
    payload::collection_row,
};
use crate::{
    ConfigForgeError, Result,
    data::{
        ArrayElementValue, DataRow, DataValue, ExportTableView, ResolvedRow, ResolvedStruct,
        ResolvedValue,
    },
    meta::{LinkedField, LinkedTableMeta, TableKind},
};

/// JSON and named MessagePack share the same collection envelope and key order.
#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum NamedTable<'a> {
    Collection {
        meta: ExportedTableMeta,
        rows: Rows<'a>,
    },
    Object(ExportedTablePayload),
}

pub(crate) struct Rows<'a> {
    meta: &'a LinkedTableMeta<'a>,
    values: RowValues<'a>,
    error: &'a Cell<Option<ConfigForgeError>>,
}

enum RowValues<'a> {
    Resolved(&'a [ResolvedRow]),
    Verified(&'a ExportTableView<'a, 'a>),
}

pub(crate) fn write_named_table<T>(
    view: &ExportTableView<'_, '_>,
    write: impl FnOnce(&NamedTable<'_>) -> Result<T>,
) -> Result<T> {
    if view.meta.meta.kind == TableKind::Object {
        return write(&NamedTable::Object(build_exported_table_payload(view)?));
    }
    // Preserve structured payload errors across Serde's format-specific error boundary.
    let error = Cell::new(None);
    let result = write(&NamedTable::Collection {
        meta: ExportedTableMeta {
            name: view.meta.meta.name.clone(),
        },
        rows: Rows {
            meta: view.meta,
            values: if view.has_verified_scalars() {
                RowValues::Verified(view)
            } else {
                RowValues::Resolved(view.resolved_row_slice()?)
            },
            error: &error,
        },
    });
    match error.into_inner() {
        Some(error) => Err(error),
        None => result,
    }
}

impl Serialize for Rows<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let values = match self.values {
            RowValues::Verified(view) => {
                return serializer.collect_seq(
                    view.visible_rows
                        .iter()
                        .map(|row| VerifiedScalars(&view.table.rows[row.row_index])),
                );
            }
            RowValues::Resolved(values) => values,
        };
        let mut seq = serializer.serialize_seq(Some(values.len()))?;
        for row in values {
            if row.iter().all(|(key, value)| match &value.value {
                DataValue::Scalar(_) => true,
                DataValue::Struct(members) => self
                    .meta
                    .field(key)
                    .is_some_and(|field| scalar_members(members, &field.linked_field)),
                DataValue::Array(elements) => {
                    let Some(LinkedField::List(ty)) =
                        self.meta.field(key).map(|field| &field.linked_field)
                    else {
                        return false;
                    };
                    elements.iter().all(|element| match &element.value {
                        DataValue::Scalar(_) => true,
                        DataValue::Struct(members) => scalar_members(members, ty),
                        _ => false,
                    })
                }
                _ => false,
            }) {
                seq.serialize_element(&ScalarFields(row))?;
            } else {
                let fields = named_row(self.meta, row).map_err(|error| {
                    self.error.set(Some(error));
                    S::Error::custom("could not build collection row")
                })?;
                seq.serialize_element(&fields)?;
            }
        }
        seq.end()
    }
}

/// Share nested field selection and structured fallback with block writers.
pub(crate) fn named_row<'a>(
    meta: &LinkedTableMeta<'_>,
    row: &'a ResolvedRow,
) -> Result<impl Serialize + 'a> {
    #[derive(Serialize)]
    #[serde(untagged)]
    enum Row<'a> {
        Direct(BorrowedRow<'a>),
        Converted(std::collections::BTreeMap<String, super::ExportedValue>),
    }
    if can_borrow_row(meta, row) {
        Ok(Row::Direct(BorrowedRow(row)))
    } else {
        Ok(Row::Converted(collection_row(meta, row)?))
    }
}

pub(crate) fn can_borrow_row(meta: &LinkedTableMeta<'_>, row: &ResolvedRow) -> bool {
    row.iter().all(|(key, value)| {
        matches!(value.value, DataValue::Scalar(_))
            || meta
                .field(key)
                .is_some_and(|field| can_borrow(&value.value, &field.linked_field))
    })
}

// Resolved rows already contain only present, visible fields in lexical order.
struct ScalarFields<'a>(&'a ResolvedRow);

impl Serialize for ScalarFields<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in self.0 {
            if let DataValue::Struct(members) = &value.value {
                map.serialize_entry(key, &ScalarMembers(members))?;
            } else if let DataValue::Array(elements) = &value.value {
                map.serialize_entry(key, &ScalarList(elements))?;
            } else {
                let text = value.scalar_export_text().expect("scalar field");
                map.serialize_entry(key, text.as_ref())?;
            }
        }
        map.end()
    }
}

fn scalar_members(members: &ResolvedStruct, ty: &LinkedField<'_>) -> bool {
    matches!(ty, LinkedField::Struct(schema) if members.iter().all(|(name, member)| {
        matches!(member.value, DataValue::Scalar(_)) && schema.field(name).is_some()
    }))
}

struct ScalarList<'a>(&'a [ArrayElementValue]);

impl Serialize for ScalarList<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for element in self.0 {
            if let DataValue::Struct(members) = &element.value {
                seq.serialize_element(&ScalarMembers(members))?;
            } else if let Some(raw) = &element.raw_value {
                seq.serialize_element(raw)?;
            } else {
                seq.serialize_element(&element.scalar_export_string().expect("scalar element"))?;
            }
        }
        seq.end()
    }
}

struct ScalarMembers<'a>(&'a ResolvedStruct);

impl Serialize for ScalarMembers<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_map(
            self.0
                .iter()
                .map(|(name, member)| (name, member.scalar_export_text().expect("scalar member"))),
        )
    }
}

// Verify the whole row before starting a streaming serializer. Unknown
// members, fragments and builtins need the original schema-aware conversion.
fn can_borrow(value: &DataValue, ty: &LinkedField<'_>) -> bool {
    match (value, ty) {
        (DataValue::Scalar(_), _) => true,
        (DataValue::Struct(members), LinkedField::Struct(schema)) => {
            members.iter().all(|(name, member)| {
                schema
                    .field(name)
                    .is_some_and(|field| can_borrow(&member.value, &field.linked_field))
            })
        }
        (DataValue::Array(elements), LinkedField::List(element)) => {
            elements.iter().all(|item| can_borrow(&item.value, element))
        }
        _ => false,
    }
}

// Resolved rows and struct members are already in lexical order.
struct BorrowedRow<'a>(&'a ResolvedRow);

impl Serialize for BorrowedRow<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_map(
            self.0
                .iter()
                .map(|(key, value)| (key, BorrowedValue::Field(value))),
        )
    }
}

enum BorrowedValue<'a> {
    Field(&'a ResolvedValue),
    Element(&'a ArrayElementValue),
}

impl Serialize for BorrowedValue<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let value = match self {
            Self::Field(field) => &field.value,
            Self::Element(item) => &item.value,
        };
        match value {
            DataValue::Struct(members) => serializer.collect_map(
                members
                    .iter()
                    .map(|(key, member)| (key, BorrowedValue::Field(member))),
            ),
            DataValue::Array(elements) => {
                serializer.collect_seq(elements.iter().map(BorrowedValue::Element))
            }
            DataValue::Scalar(_) => match self {
                Self::Field(field) => field
                    .scalar_export_text()
                    .expect("scalar field")
                    .serialize(serializer),
                Self::Element(item) => match &item.raw_value {
                    Some(raw) => raw.serialize(serializer),
                    None => item
                        .scalar_export_string()
                        .expect("scalar element")
                        .serialize(serializer),
                },
            },
            _ => unreachable!("checked by can_borrow"),
        }
    }
}

struct VerifiedScalars<'a>(&'a DataRow);

impl Serialize for VerifiedScalars<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter())
    }
}
