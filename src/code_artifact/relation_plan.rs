// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{
    CodeIndex, CodeModel, CodeTable,
    ir::{CodeForeignKey, CodeRelationCardinality, RelationKeyPlan, relation_key_plan},
};

#[derive(Clone, Copy, Debug)]
pub(crate) struct RelationPlan<'a> {
    pub(crate) foreign_key: &'a CodeForeignKey,
    pub(crate) name: &'a str,
    pub(crate) cardinality: CodeRelationCardinality,
}

impl CodeTable {
    pub(crate) fn relations(&self) -> impl Iterator<Item = RelationPlan<'_>> {
        self.foreign_keys.iter().filter_map(|foreign_key| {
            let linked = foreign_key.linked_field.as_ref()?;
            Some(RelationPlan {
                foreign_key,
                name: &linked.name,
                cardinality: linked.cardinality,
            })
        })
    }

    pub(crate) fn has_relations(&self) -> bool {
        self.relations().next().is_some()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MissingTarget<'a> {
    Table(&'a str),
    Index { table: &'a str, name: &'a str },
}

impl MissingTarget<'_> {
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Table(name) => format!("missing target table `{name}`"),
            Self::Index { name, .. } => format!("missing target index `{name}`"),
        }
    }

    pub(crate) fn diagnostic(
        self,
        source: &'static str,
        prefix: &str,
        language: &str,
    ) -> crate::ConfigForgeError {
        let (kind, current) = match self {
            Self::Table(name) => ("table", name.to_owned()),
            Self::Index { table, name } => ("index", format!("{table}.{name}")),
        };
        super::generator_option_error(
            crate::diagnostic::code::CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
            source,
            format!("{prefix}codegen foreign key references unknown target {kind} `{current}`"),
            current,
            format!("target {kind} present in code model"),
            format!("Check foreign key target {kind} visibility before {language} codegen."),
        )
    }
}

impl<'a> RelationPlan<'a> {
    pub(crate) fn key_plan(self) -> RelationKeyPlan<'a> {
        relation_key_plan(self.foreign_key)
    }

    pub(crate) fn target_table<'m>(
        self,
        model: &'m CodeModel,
    ) -> Result<&'m CodeTable, MissingTarget<'a>> {
        let name = &self.foreign_key.target_table;
        model
            .tables
            .iter()
            .find(|table| table.name == *name)
            .ok_or(MissingTarget::Table(name))
    }

    pub(crate) fn resolve<'m>(
        self,
        model: &'m CodeModel,
    ) -> Result<(&'m CodeTable, &'m CodeIndex), MissingTarget<'a>> {
        let table = self.target_table(model)?;
        let name = &self.foreign_key.target_index;
        let index = table
            .indexes
            .iter()
            .find(|index| index.name == *name)
            .ok_or(MissingTarget::Index {
                table: &self.foreign_key.target_table,
                name,
            })?;
        Ok((table, index))
    }
}
