// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{CodeField, CodeFragment, CodeTable, CodeTypeRef, CodeVectorElementType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReaderShapePlan<'a> {
    fields: &'a [CodeField],
    pub(crate) fragments: &'a [CodeFragment],
    pub(crate) optional_slot_count: usize,
}

impl<'a> ReaderShapePlan<'a> {
    pub(crate) fn for_fields(fields: &'a [CodeField]) -> Self {
        Self::new(fields, &[])
    }

    pub(crate) fn for_table(table: &'a CodeTable) -> Self {
        Self::new(&table.fields, &table.fragments)
    }

    fn new(fields: &'a [CodeField], fragments: &'a [CodeFragment]) -> Self {
        Self {
            fields,
            fragments,
            optional_slot_count: fields.iter().filter(|field| !field.required).count()
                + fragments.len(),
        }
    }
}

// Slots are consumed sequentially by the runtime reader. Fragments follow all fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldPresence {
    Required,
    Optional(usize),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct FieldReadPlan<'a> {
    pub(crate) field: &'a CodeField,
    pub(crate) presence: FieldPresence,
}

impl<'a> ReaderShapePlan<'a> {
    pub(crate) fn field_reads(&self) -> impl Iterator<Item = FieldReadPlan<'a>> {
        let mut slot = 0;
        self.fields.iter().map(move |field| {
            let presence = if field.required {
                FieldPresence::Required
            } else {
                let current = slot;
                slot += 1;
                FieldPresence::Optional(current)
            };
            FieldReadPlan { field, presence }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadOperation<'a> {
    Int,
    Integer(&'a CodeTypeRef),
    Float,
    Bool,
    String,
    Color,
    Vector {
        dimension: usize,
        element: CodeVectorElementType,
        components: &'a [String],
    },
    Named(&'a str),
    List(&'a CodeTypeRef),
}

impl<'a> FieldReadPlan<'a> {
    pub(crate) fn required(self) -> bool {
        matches!(self.presence, FieldPresence::Required)
    }

    pub(crate) fn operation(self) -> ReadOperation<'a> {
        ReadOperation::from(&self.field.code_type)
    }
}

impl<'a> From<&'a CodeTypeRef> for ReadOperation<'a> {
    fn from(ty: &'a CodeTypeRef) -> Self {
        match ty {
            CodeTypeRef::Int32
            | CodeTypeRef::UInt32
            | CodeTypeRef::Int64
            | CodeTypeRef::UInt64
            | CodeTypeRef::UInt => ReadOperation::Integer(ty),
            CodeTypeRef::Int => ReadOperation::Int,
            CodeTypeRef::Float => ReadOperation::Float,
            CodeTypeRef::Bool => ReadOperation::Bool,
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => ReadOperation::String,
            CodeTypeRef::Color => ReadOperation::Color,
            CodeTypeRef::Vector {
                dimension,
                element,
                components,
            } => ReadOperation::Vector {
                dimension: *dimension,
                element: *element,
                components,
            },
            CodeTypeRef::Enum { name } | CodeTypeRef::Struct { name } => ReadOperation::Named(name),
            CodeTypeRef::List(element) => ReadOperation::List(element),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code_artifact::CodeFragmentPayload;

    #[test]
    fn slots_skip_required_fields_and_reserve_trailing_fragments() {
        let fields = [false, true, false].map(|required| CodeField {
            name: String::new(),
            code_type: CodeTypeRef::Int,
            builtin_options: None,
            desc: None,
            required,
        });
        let fragments = [CodeFragment {
            name: "extra".into(),
            desc: None,
            fields: vec![],
            payload: CodeFragmentPayload::InlineFields,
        }];
        let plan = ReaderShapePlan::new(&fields, &fragments);
        assert_eq!(plan.optional_slot_count, 3);
        assert_eq!(
            plan.field_reads()
                .map(|read| read.presence)
                .collect::<Vec<_>>(),
            [
                FieldPresence::Optional(0),
                FieldPresence::Required,
                FieldPresence::Optional(1)
            ]
        );
        assert_eq!(ReaderShapePlan::for_fields(&[]).optional_slot_count, 0);
    }

    #[test]
    fn nested_lists_preserve_named_elements_and_string_like_types_share_reads() {
        for ty in [CodeTypeRef::Text, CodeTypeRef::Asset, CodeTypeRef::String] {
            assert_eq!(ReadOperation::from(&ty), ReadOperation::String);
        }
        let ty = CodeTypeRef::List(Box::new(CodeTypeRef::List(Box::new(CodeTypeRef::Struct {
            name: "Reward".into(),
        }))));
        let ReadOperation::List(inner) = ReadOperation::from(&ty) else {
            panic!("outer list")
        };
        let ReadOperation::List(item) = ReadOperation::from(inner) else {
            panic!("inner list")
        };
        assert_eq!(ReadOperation::from(item), ReadOperation::Named("Reward"));
    }
}
