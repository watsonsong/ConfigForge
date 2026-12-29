// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;

use super::{
    AssetKindMeta, EnumMeta, ExportCondition, FieldMeta, ForeignKeyDeclarationSite, FragmentMeta,
    IndexMeta, MetaModel, PrimitiveFieldType, StructMeta, TableMeta, TargetTags,
};

#[derive(Debug, Clone, PartialEq)]
pub enum LinkedField<'meta> {
    Primitive(PrimitiveFieldType),
    Enum(&'meta EnumMeta),
    Struct(LinkedStructType<'meta>),
    List(Box<LinkedField<'meta>>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct LinkedStructType<'meta> {
    pub meta: &'meta StructMeta,
    pub fields: Vec<LinkedFieldMeta<'meta>>,
}

impl<'meta> LinkedStructType<'meta> {
    pub(crate) fn field(&self, name: &str) -> Option<&LinkedFieldMeta<'meta>> {
        self.fields.iter().find(|child| child.meta.name == name)
    }

    pub(crate) fn visible_fields<'a>(
        &'a self,
        tags: Option<&'a TargetTags>,
    ) -> impl Iterator<Item = &'a LinkedFieldMeta<'meta>> {
        self.fields
            .iter()
            .filter(move |child| tags.is_none_or(|tags| child.meta.is_exported_for(tags)))
    }
}

pub struct LinkedMetaModel<'meta> {
    pub model: &'meta MetaModel,
    pub tables: Vec<LinkedTableMeta<'meta>>,
    pub structs: Vec<LinkedStructMeta<'meta>>,
    enum_index: HashMap<&'meta str, &'meta EnumMeta>,
    struct_meta_index: HashMap<&'meta str, &'meta StructMeta>,
    asset_kind_index: HashMap<&'meta str, &'meta AssetKindMeta>,
    table_index: HashMap<&'meta str, usize>,
    struct_index: HashMap<&'meta str, usize>,
}

pub struct LinkedTableMeta<'meta> {
    pub meta: &'meta TableMeta,
    pub fields: Vec<LinkedFieldMeta<'meta>>,
    pub fragments: Vec<LinkedFragmentMeta<'meta>>,
    pub indexes: Vec<LinkedIndexMeta<'meta>>,
    pub foreign_keys: Vec<LinkedForeignKeyMeta<'meta>>,
    pub(crate) fragment_references: Vec<(String, super::ValidatorMeta)>,
    pub(crate) nested_validators: Vec<(String, &'meta super::ValidatorMeta)>,
    primary_index: Option<usize>,
    field_index: HashMap<&'meta str, usize>,
    index_index: HashMap<&'meta str, usize>,
    fragment_index: HashMap<&'meta str, usize>,
    foreign_key_index: HashMap<&'meta str, usize>,
}

pub struct LinkedFragmentMeta<'meta> {
    pub meta: &'meta FragmentMeta,
    pub fields: Vec<LinkedFieldMeta<'meta>>,
    pub payload: LinkedFragmentPayload<'meta>,
    field_index: HashMap<&'meta str, usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LinkedFragmentPayload<'meta> {
    InlineFields,
    Struct(LinkedStructType<'meta>),
}

pub struct LinkedStructMeta<'meta> {
    pub meta: &'meta StructMeta,
    pub fields: Vec<LinkedFieldMeta<'meta>>,
    field_index: HashMap<&'meta str, usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LinkedIndexMeta<'meta> {
    pub meta: &'meta IndexMeta,
    pub fields: Vec<LinkedFieldMeta<'meta>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LinkedForeignKeyMeta<'meta> {
    pub name: &'meta str,
    pub desc: Option<&'meta str>,
    pub export: bool,
    pub export_when: &'meta ExportCondition,
    pub allow_empty: bool,
    pub declared_at: ForeignKeyDeclarationSite<'meta>,
    pub fields: Vec<LinkedFieldMeta<'meta>>,
    pub target_table_name: &'meta str,
    pub target_index_name: &'meta str,
    pub linked_field: Option<&'meta str>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LinkedFieldMeta<'meta> {
    pub meta: &'meta FieldMeta,
    pub linked_field: LinkedField<'meta>,
}

impl<'meta> LinkedMetaModel<'meta> {
    pub fn new(
        model: &'meta MetaModel,
        tables: Vec<LinkedTableMeta<'meta>>,
        structs: Vec<LinkedStructMeta<'meta>>,
    ) -> Self {
        let enum_index = model
            .enums
            .iter()
            .map(|enum_meta| (enum_meta.name.as_str(), enum_meta))
            .collect();
        let struct_meta_index = model
            .structs
            .iter()
            .map(|struct_meta| (struct_meta.name.as_str(), struct_meta))
            .collect();
        let asset_kind_index = model
            .asset_kinds
            .iter()
            .map(|asset_kind| (asset_kind.name.as_str(), asset_kind))
            .collect();
        let table_index = tables
            .iter()
            .enumerate()
            .map(|(index, table)| (table.meta.name.as_str(), index))
            .collect();
        let struct_index = structs
            .iter()
            .enumerate()
            .map(|(index, struct_meta)| (struct_meta.meta.name.as_str(), index))
            .collect();
        Self {
            model,
            tables,
            structs,
            enum_index,
            struct_meta_index,
            asset_kind_index,
            table_index,
            struct_index,
        }
    }

    pub fn enum_meta(&self, name: &str) -> Option<&'meta EnumMeta> {
        self.enum_index.get(name).copied()
    }

    pub fn raw_struct_meta(&self, name: &str) -> Option<&'meta StructMeta> {
        self.struct_meta_index.get(name).copied()
    }

    pub fn asset_kind(&self, name: &str) -> Option<&'meta AssetKindMeta> {
        self.asset_kind_index.get(name).copied()
    }

    pub fn table(&self, name: &str) -> Option<&LinkedTableMeta<'meta>> {
        self.table_index
            .get(name)
            .and_then(|index| self.tables.get(*index))
    }

    pub fn struct_meta(&self, name: &str) -> Option<&LinkedStructMeta<'meta>> {
        self.struct_index
            .get(name)
            .and_then(|index| self.structs.get(*index))
    }
}

// Keep instance paths alive for compiled validators borrowing the linked model.
fn collect_reference(
    fk: &super::FieldForeignKeyMeta,
    path: &str,
    fragment_references: &mut Vec<(String, super::ValidatorMeta)>,
) {
    let mut params = std::collections::BTreeMap::from([(
        "target_table".into(),
        crate::ConfigValue::String(fk.target_table.clone()),
    )]);
    if let Some(index) = &fk.target_index {
        params.insert("target_index".into(), index.clone().into());
    }
    if let Some(allow_empty) = fk.allow_empty {
        params.insert("allow_empty".into(), allow_empty.into());
    }
    fragment_references.push((
        path.to_owned(),
        super::ValidatorMeta {
            report: None,
            kind: "foreign_key".into(),
            name: fk.name.clone(),
            desc: fk.desc.clone(),
            severity: super::ValidationSeverity::Error,
            export_when: fk.export_when.clone(),
            message: None,
            params,
        },
    ));
}
fn collect_nested_validators<'meta>(
    references: &mut Vec<(String, super::ValidatorMeta)>,
    field: &LinkedFieldMeta<'meta>,
    path: &str,
    out: &mut Vec<(String, &'meta super::ValidatorMeta)>,
) {
    let (ty, suffix) = match &field.linked_field {
        LinkedField::List(t) => (t.as_ref(), "[]"),
        t => (t, ""),
    };
    if let LinkedField::Struct(structure) = ty {
        let path = format!("{path}{suffix}");
        for fk in &structure.meta.foreign_keys {
            if !fk.export {
                continue;
            }
            let Some(first) = fk.fields.first() else {
                continue;
            };
            references.push((format!("{path}.{first}"), fk.validator()));
        }
        for child in &structure.fields {
            let path = format!("{path}.{}", child.meta.name);
            for validator in &child.meta.validators {
                out.push((path.clone(), validator));
            }
            if path.contains("[]")
                && let Some(fk) = &child.meta.foreign_key
            {
                collect_reference(fk, &path, references);
            }
            collect_nested_validators(references, child, &path, out);
        }
    }
}

impl<'meta> LinkedTableMeta<'meta> {
    pub fn new(
        meta: &'meta TableMeta,
        fields: Vec<LinkedFieldMeta<'meta>>,
        fragments: Vec<LinkedFragmentMeta<'meta>>,
        indexes: Vec<LinkedIndexMeta<'meta>>,
        foreign_keys: Vec<LinkedForeignKeyMeta<'meta>>,
    ) -> Self {
        let field_index = fields
            .iter()
            .enumerate()
            .map(|(index, field)| (field.meta.name.as_str(), index))
            .collect();
        let index_index = indexes
            .iter()
            .enumerate()
            .map(|(index, index_meta)| (index_meta.meta.name.as_str(), index))
            .collect::<HashMap<_, _>>();
        let primary_index = meta
            .primary_index()
            .and_then(|index| index_index.get(index.name.as_str()).copied());
        let fragment_index = fragments
            .iter()
            .enumerate()
            .map(|(index, fragment)| (fragment.meta.name.as_str(), index))
            .collect();
        let foreign_key_index = foreign_keys
            .iter()
            .enumerate()
            .map(|(index, foreign_key)| (foreign_key.name, index))
            .collect();
        let mut fragment_references = Vec::new();
        let mut nested_validators = Vec::new();
        for field in &fields {
            collect_nested_validators(
                &mut fragment_references,
                field,
                &field.meta.name,
                &mut nested_validators,
            );
        }
        for fragment in &fragments {
            for field in &fragment.fields {
                let path = format!("{}.{}", fragment.meta.name, field.meta.name);
                // Fragment references validate active payloads only. They do not
                // introduce a relation helper on the containing table.
                if let Some(fk) = &field.meta.foreign_key {
                    collect_reference(fk, &path, &mut fragment_references);
                }
                for validator in &field.meta.validators {
                    nested_validators.push((path.clone(), validator));
                }
                collect_nested_validators(
                    &mut fragment_references,
                    field,
                    &path,
                    &mut nested_validators,
                );
            }
        }
        Self {
            nested_validators,
            fragment_references,
            meta,
            fields,
            fragments,
            indexes,
            foreign_keys,
            primary_index,
            field_index,
            index_index,
            fragment_index,
            foreign_key_index,
        }
    }

    pub fn field(&self, name: &str) -> Option<&LinkedFieldMeta<'meta>> {
        self.field_index
            .get(name)
            .and_then(|index| self.fields.get(*index))
    }

    pub fn index(&self, name: &str) -> Option<&LinkedIndexMeta<'meta>> {
        self.index_index
            .get(name)
            .and_then(|index| self.indexes.get(*index))
    }

    pub fn primary_index(&self) -> Option<&LinkedIndexMeta<'meta>> {
        self.primary_index.and_then(|index| self.indexes.get(index))
    }

    pub(crate) fn field_validators(&self) -> impl Iterator<Item = (&str, &super::ValidatorMeta)> {
        self.fields
            .iter()
            .flat_map(|field| {
                field
                    .meta
                    .validators
                    .iter()
                    .map(move |v| (field.meta.name.as_str(), v))
            })
            .chain(self.nested_validators.iter().map(|(p, v)| (p.as_str(), *v)))
            .chain(
                self.fragment_references
                    .iter()
                    .map(|(p, v)| (p.as_str(), v)),
            )
    }

    pub fn fragment(&self, name: &str) -> Option<&LinkedFragmentMeta<'meta>> {
        self.fragment_index
            .get(name)
            .and_then(|index| self.fragments.get(*index))
    }

    pub fn foreign_key(&self, name: &str) -> Option<&LinkedForeignKeyMeta<'meta>> {
        self.foreign_key_index
            .get(name)
            .and_then(|index| self.foreign_keys.get(*index))
    }
}

impl LinkedForeignKeyMeta<'_> {
    pub fn is_exported_for(&self, target: &TargetTags) -> bool {
        self.export && self.export_when.matches(target)
    }

    pub fn is_field_level(&self) -> bool {
        matches!(self.declared_at, ForeignKeyDeclarationSite::Field(_, _))
    }
}

impl<'meta> LinkedFragmentMeta<'meta> {
    pub fn new(
        meta: &'meta FragmentMeta,
        fields: Vec<LinkedFieldMeta<'meta>>,
        payload: LinkedFragmentPayload<'meta>,
    ) -> Self {
        let field_index = fields
            .iter()
            .enumerate()
            .map(|(index, field)| (field.meta.name.as_str(), index))
            .collect();
        Self {
            meta,
            fields,
            payload,
            field_index,
        }
    }

    pub fn struct_type(&self) -> Option<&LinkedStructType<'meta>> {
        match &self.payload {
            LinkedFragmentPayload::Struct(struct_type) => Some(struct_type),
            LinkedFragmentPayload::InlineFields => None,
        }
    }

    pub fn field(&self, name: &str) -> Option<&LinkedFieldMeta<'meta>> {
        self.field_index
            .get(name)
            .and_then(|index| self.fields.get(*index))
    }
}

impl<'meta> LinkedStructMeta<'meta> {
    pub fn new(meta: &'meta StructMeta, fields: Vec<LinkedFieldMeta<'meta>>) -> Self {
        let field_index = fields
            .iter()
            .enumerate()
            .map(|(index, field)| (field.meta.name.as_str(), index))
            .collect();
        Self {
            meta,
            fields,
            field_index,
        }
    }

    pub fn field(&self, name: &str) -> Option<&LinkedFieldMeta<'meta>> {
        self.field_index
            .get(name)
            .and_then(|index| self.fields.get(*index))
    }
}

impl<'meta> LinkedFieldMeta<'meta> {
    pub fn primitive_type(&self) -> Option<PrimitiveFieldType> {
        match &self.linked_field {
            LinkedField::Primitive(primitive) => Some(*primitive),
            _ => None,
        }
    }

    pub fn foreign_key_primitive_type(&self) -> Option<PrimitiveFieldType> {
        self.foreign_key_scalar_field()
            .and_then(LinkedField::primitive_type)
    }

    pub fn foreign_key_enum_name(&self) -> Option<&'meta str> {
        self.foreign_key_scalar_field()
            .and_then(LinkedField::enum_name)
    }

    pub fn foreign_key_scalar_field(&self) -> Option<&LinkedField<'meta>> {
        match &self.linked_field {
            LinkedField::Primitive(_) | LinkedField::Enum(_) => Some(&self.linked_field),
            LinkedField::List(element) => match element.as_ref() {
                LinkedField::Primitive(_) | LinkedField::Enum(_) => Some(element.as_ref()),
                _ => None,
            },
            LinkedField::Struct(_) => None,
        }
    }
}

impl<'meta> LinkedField<'meta> {
    pub fn primitive_type(&self) -> Option<PrimitiveFieldType> {
        match self {
            LinkedField::Primitive(primitive) => Some(*primitive),
            _ => None,
        }
    }

    pub fn enum_name(&self) -> Option<&'meta str> {
        match self {
            LinkedField::Enum(enum_meta) => Some(enum_meta.name.as_str()),
            _ => None,
        }
    }
}
