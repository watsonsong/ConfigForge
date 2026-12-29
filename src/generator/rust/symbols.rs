// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    Result,
    code_artifact::{
        CodeFragmentPayload, CodeModel, CodeTableKind, GeneratedSymbol,
        ensure_unique_generated_symbols,
    },
};

use super::types::RustNames;

pub(super) fn validate_generated_symbols(
    model: &CodeModel,
    names: &RustNames<'_>,
    reverse: &[super::reverse::Reverse],
) -> Result<()> {
    let mut type_symbols = vec![
        GeneratedSymbol::new(
            "runtime interface",
            "RuntimeDataReader",
            "RuntimeDataReader",
        ),
        GeneratedSymbol::new(
            "runtime interface",
            "RuntimeDataLoader",
            "RuntimeDataLoader",
        ),
        GeneratedSymbol::new("runtime interface", "RuntimeDataError", "RuntimeDataError"),
        GeneratedSymbol::new(
            "runtime interface",
            "RuntimeDataErrorKind",
            "RuntimeDataErrorKind",
        ),
        GeneratedSymbol::new(
            "runtime interface",
            "RuntimeDataResult",
            "RuntimeDataResult",
        ),
        GeneratedSymbol::new("builtin struct", "ConfigForgeColor", "ConfigForgeColor"),
        GeneratedSymbol::new("builtin struct", "ConfigForgeVector2", "ConfigForgeVector2"),
        GeneratedSymbol::new("builtin struct", "ConfigForgeVector3", "ConfigForgeVector3"),
        GeneratedSymbol::new("builtin struct", "ConfigForgeVector4", "ConfigForgeVector4"),
        GeneratedSymbol::new(
            "builtin struct",
            "ConfigForgeVector2Int",
            "ConfigForgeVector2Int",
        ),
        GeneratedSymbol::new(
            "builtin struct",
            "ConfigForgeVector3Int",
            "ConfigForgeVector3Int",
        ),
        GeneratedSymbol::new(
            "builtin struct",
            "ConfigForgeVector4Int",
            "ConfigForgeVector4Int",
        ),
        GeneratedSymbol::new("runtime interface", "GameDataAccess", "GameDataAccess"),
        GeneratedSymbol::new("facade", "GameData", "GameData"),
        GeneratedSymbol::new("facade", "LazyGameData", "LazyGameData"),
    ];
    for code_enum in &model.enums {
        type_symbols.push(GeneratedSymbol::new(
            "enum",
            &code_enum.name,
            names.type_name(&code_enum.name)?,
        ));
    }
    for code_struct in &model.structs {
        for lookup in code_struct
            .lookups
            .iter()
            .filter(|l| l.discriminator.is_some())
        {
            let result = lookup.result_name(&code_struct.name);
            type_symbols.push(GeneratedSymbol::new(
                "dispatch result",
                &result,
                names.type_name(&result)?,
            ));
        }
        code_struct.validate_lookup_names(
            "rust",
            |f| names.field_name(&f.name),
            |name| names.lookup_name(name),
        )?;
        type_symbols.push(GeneratedSymbol::new(
            "struct",
            &code_struct.name,
            names.type_name(&code_struct.name)?,
        ));
        validate_named_symbols(
            "rust",
            &format!("struct `{}` fields", code_struct.name),
            code_struct.fields.iter().map(|field| {
                Ok(GeneratedSymbol::new(
                    "field",
                    &field.name,
                    names.field_name(&field.name)?,
                ))
            }),
        )?;
    }
    for table in &model.tables {
        type_symbols.push(GeneratedSymbol::new(
            "table row",
            format!("{}_row", table.name),
            names.row_type_name(&table.name)?,
        ));
        if table.kind == CodeTableKind::Collection {
            type_symbols.push(GeneratedSymbol::new(
                "table repository",
                format!("{}_table", table.name),
                names.repository_type_name(&table.name)?,
            ));
        }

        validate_named_symbols(
            "rust",
            &format!("table `{}` row fields", table.name),
            table
                .fields
                .iter()
                .map(|field| {
                    Ok(GeneratedSymbol::new(
                        "field",
                        &field.name,
                        names.field_name(&field.name)?,
                    ))
                })
                .chain(table.fragments.iter().map(|fragment| {
                    Ok(GeneratedSymbol::new(
                        "fragment field",
                        &fragment.name,
                        names.field_name(&fragment.name)?,
                    ))
                }))
                .chain(reverse.iter().filter(|r| r.target == table.name).map(|r| {
                    Ok(GeneratedSymbol::new(
                        "reverse relation",
                        &r.method,
                        r.method.clone(),
                    ))
                }))
                .chain(table.relations().map(|relation| {
                    Ok(GeneratedSymbol::new(
                        "relation function",
                        relation.name,
                        names.relation_function_name(relation.foreign_key)?,
                    ))
                }))
                .chain(table.relations().map(|relation| {
                    let foreign_key = relation.foreign_key;
                    Ok(GeneratedSymbol::new(
                        "relation cache",
                        &foreign_key.name,
                        names.relation_cache_field_name(foreign_key)?,
                    ))
                })),
        )?;

        validate_named_symbols(
            "rust",
            &format!("table `{}` row relation caches", table.name),
            table.relations().map(|relation| {
                let foreign_key = relation.foreign_key;
                Ok(GeneratedSymbol::new(
                    "relation cache",
                    &foreign_key.name,
                    names.relation_cache_field_name(foreign_key)?,
                ))
            }),
        )?;

        for fragment in &table.fragments {
            if matches!(fragment.payload, CodeFragmentPayload::InlineFields) {
                type_symbols.push(GeneratedSymbol::new(
                    "fragment",
                    format!("{}_{}", table.name, fragment.name),
                    names.fragment_type_name(&table.name, &fragment.name)?,
                ));
                validate_named_symbols(
                    "rust",
                    &format!("table `{}` fragment `{}` fields", table.name, fragment.name),
                    fragment.fields.iter().map(|field| {
                        Ok(GeneratedSymbol::new(
                            "field",
                            &field.name,
                            names.field_name(&field.name)?,
                        ))
                    }),
                )?;
            }
        }

        if table.kind == CodeTableKind::Object {
            continue;
        }

        let mut storage_symbols = vec![GeneratedSymbol::new("field", "rows", "rows")];
        for index in &table.indexes {
            if index.prefix_sum && index.prefix_owner.is_none() {
                storage_symbols.push(GeneratedSymbol::new(
                    "prefix sums",
                    &index.name,
                    super::storage::prefix_name(index, names)?,
                ));
            }
            if index.storage_owner.is_some() {
                continue;
            }
            if index.ordered {
                storage_symbols.push(GeneratedSymbol::new(
                    "sorted index",
                    &index.name,
                    format!("sorted_{}", names.index_storage_name(index)?),
                ));
            }
            storage_symbols.push(GeneratedSymbol::new(
                "index storage",
                &index.name,
                names.index_storage_name(index)?,
            ));
        }
        ensure_unique_generated_symbols(
            "rust",
            &format!("table `{}` repository fields", table.name),
            storage_symbols,
        )?;

        let mut method_symbols = vec![
            GeneratedSymbol::new("method", "load", "load"),
            GeneratedSymbol::new("method", "from_rows", "from_rows"),
            GeneratedSymbol::new("private method", "row_by_handle", "row_by_handle"),
        ];
        if table.preserve_source_order {
            method_symbols.push(GeneratedSymbol::new("method", "len", "len"));
            method_symbols.push(GeneratedSymbol::new("method", "is_empty", "is_empty"));
            method_symbols.push(GeneratedSymbol::new("method", "rows", "rows"));
            method_symbols.push(GeneratedSymbol::new("method", "row_at", "row_at"));
        }
        for index in &table.indexes {
            for prefix in super::queries::prefixes(index) {
                method_symbols.push(GeneratedSymbol::new(
                    "index query",
                    &index.name,
                    names.query_name(index, prefix)?,
                ));
            }
            if index.fields.is_empty() {
                continue;
            }
            method_symbols.push(GeneratedSymbol::new(
                "index function",
                &index.name,
                names.index_function_name(index)?,
            ));
            if index.unique {
                method_symbols.push(GeneratedSymbol::new(
                    "private index helper",
                    &index.name,
                    row_handle_function_name(index, names)?,
                ));
            } else {
                if index.weight.is_some() {
                    for method in names.weighted_names(index)? {
                        method_symbols.push(GeneratedSymbol::new(
                            "weighted index",
                            &index.name,
                            method,
                        ));
                    }
                }
                method_symbols.push(GeneratedSymbol::new(
                    "index iterator",
                    &index.name,
                    names.index_iter_name(index)?,
                ));
            }
        }
        if table.has_relations() {
            method_symbols.push(GeneratedSymbol::new("method", "link", "link"));
        }
        ensure_unique_generated_symbols(
            "rust",
            &format!("table `{}` methods", table.name),
            method_symbols,
        )?;
    }
    ensure_unique_generated_symbols("rust", "top-level types", type_symbols)?;

    let game_data_fields = model.tables.iter().map(|table| {
        Ok(GeneratedSymbol::new(
            "table field",
            &table.name,
            names.field_name(&table.name)?,
        ))
    });
    validate_named_symbols("rust", "GameData fields", game_data_fields)?;

    let mut lazy_game_data_members = vec![GeneratedSymbol::new("loader field", "loader", "loader")];
    for table in &model.tables {
        lazy_game_data_members.push(GeneratedSymbol::new(
            "table cache field",
            &table.name,
            names.field_name(&table.name)?,
        ));
    }
    validate_named_symbols(
        "rust",
        "LazyGameData fields",
        lazy_game_data_members.into_iter().map(Ok),
    )?;

    Ok(())
}

fn validate_named_symbols(
    language: &str,
    scope: &str,
    symbols: impl Iterator<Item = Result<GeneratedSymbol>>,
) -> Result<()> {
    ensure_unique_generated_symbols(language, scope, symbols.collect::<Result<Vec<_>>>()?)
}

fn row_handle_function_name(
    index: &crate::code_artifact::CodeIndex,
    names: &RustNames<'_>,
) -> Result<String> {
    Ok(names
        .index_of_function_name(index)?
        .replacen("index_of_by_", "row_handle_by_", 1))
}
