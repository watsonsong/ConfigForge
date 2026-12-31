// SPDX-License-Identifier: Apache-2.0
use super::*;
use crate::{
    Result,
    artifact::ArtifactSink,
    code_artifact::{
        CodeVectorElementType, KeywordConflictPolicy as Policy,
        naming::{pascal_case, snake_case},
    },
};
use std::{collections::HashSet, path::PathBuf};

pub(crate) struct Python;
fn invalid(s: &str) -> crate::ConfigForgeError {
    crate::code_artifact::generator_option_error(
        crate::diagnostic::code::CF_GENERATOR_INVALID_OPTION,
        "generator.python",
        format!("invalid Python option or conflicting identifier: {s}"),
        s,
        "supported option or unique Python identifier",
        "Rename the symbol or remove the option.",
    )
}
const KEYWORDS: &str = "False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield";
fn ident(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !KEYWORDS.split_whitespace().any(|k| k == s)
}
fn reserve(names: &mut HashSet<String>, s: &str) -> Result<()> {
    if !ident(s) || !names.insert(s.into()) {
        return Err(invalid(s));
    }
    Ok(())
}
fn member(s: &str, p: Policy) -> Result<String> {
    let mut name = snake_case(s);
    if KEYWORDS.split_whitespace().any(|k| k == name) && p == Policy::SuffixUnderscore {
        name.push('_')
    }
    if !ident(&name) {
        return Err(invalid(s));
    }
    Ok(name)
}
fn path(input: &CodeExportInput<'_>) -> Result<PathBuf> {
    let module = &input.target.module_name;
    let file = input.target.single_file_name(module, "py");
    if module != Python.default_module_name() && file.strip_suffix(".py") != Some(module.as_str()) {
        return Err(invalid(module));
    }
    let stem = file.strip_suffix(".py").ok_or_else(|| invalid(&file))?;
    const IMPORTS: &str = "config_forge_runtime json dataclasses enum typing pathlib re math types collections sys os keyword inspect ast";
    if !ident(stem)
        || IMPORTS
            .split_whitespace()
            .any(|s| stem.eq_ignore_ascii_case(s))
    {
        return Err(invalid(&file));
    }
    Ok(input.target.out_dir.join(file))
}
impl ArtifactGenerator for Python {
    fn type_id(&self) -> &'static str {
        "python"
    }
    fn requirements(&self) -> GeneratorRequirements {
        GeneratorRequirements::meta_only()
    }
    fn plan_artifacts(&self, input: &GeneratorCommonInput<'_>) -> Result<Vec<PathBuf>> {
        let code = input.code_export_input(self)?;
        let file = path(&code)?;
        render(&code)?;
        Ok(vec![file])
    }
    fn generate(&self, input: &GeneratorTaskInput<'_, '_>, sink: &ArtifactSink) -> Result<()> {
        super::generate_code_artifact_to_sink(self, &input.common, sink)
    }
}
impl CodeGenerator for Python {
    fn language(&self) -> &'static str {
        "python"
    }
    fn default_module_name(&self) -> &'static str {
        "game_config"
    }
    fn line_comment_prefix(&self) -> &'static str {
        "#"
    }
    fn default_naming(&self) -> NamingConfig {
        NamingConfig {
            type_name: CaseStyle::PascalCase,
            enum_value: CaseStyle::PascalCase,
            field: CaseStyle::SnakeCase,
            function: CaseStyle::SnakeCase,
            constant: CaseStyle::ScreamingSnakeCase,
        }
    }
    fn generate_to_sink(&self, input: &CodeExportInput<'_>, sink: &ArtifactSink) -> Result<()> {
        let lines = render(input)?;
        write_code_to_sink(sink, path(input)?, input.target.options.formatting, |w| {
            write_file_header(self, w, input);
            for line in lines {
                w.line(line)
            }
            Ok(())
        })
    }
}

// Python annotation and decoder expression. Resolve record references after all classes exist.
fn shape(t: &CodeTypeRef) -> (String, String) {
    use CodeTypeRef as T;
    let (ty, kind) = match t {
        T::Int => ("int", "int"),
        T::Int32 => ("int", "i32"),
        T::UInt32 => ("int", "u32"),
        T::Int64 => ("int", "i64"),
        T::UInt | T::UInt64 => ("int", "u64"),
        T::Float => ("float", "number"),
        T::Bool => ("bool", "boolean"),
        T::Asset | T::String | T::Text => ("str", "text"),
        T::Enum { name } | T::Struct { name } => return (pascal_case(name), pascal_case(name)),
        T::List(inner) => {
            let (a, d) = shape(inner);
            return (format!("tuple[{a}, ...]"), format!("[{d}]"));
        }
        T::Color => {
            return (
                "tuple[float, ...]".into(),
                "('number', 'r', 'g', 'b', 'a')".into(),
            );
        }
        T::Vector {
            components,
            element,
            ..
        } => {
            let (a, d) = if *element == CodeVectorElementType::Int {
                ("int", "i32")
            } else {
                ("float", "number")
            };
            return (
                format!("tuple[{a}, ...]"),
                format!(
                    "('{d}', {})",
                    components
                        .iter()
                        .map(|v| format!("{v:?}"))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            );
        }
    };
    (ty.into(), format!("'{kind}'"))
}
#[derive(Default)]
struct Source {
    lines: Vec<String>,
    types: HashSet<String>,
    schema: Vec<String>,
}
impl Source {
    fn record(
        &mut self,
        n: &str,
        fields: &[CodeField],
        extra: Vec<(String, String)>,
        p: Policy,
    ) -> Result<()> {
        reserve(&mut self.types, n)?;
        self.lines
            .push(format!("@_cf.dataclass(frozen=True)\nclass {n}:"));
        let mut seen = HashSet::new();
        let mut specs = vec![];
        for (raw, (a, d), req) in fields
            .iter()
            .map(|f| (f.name.clone(), shape(&f.code_type), f.required))
            .chain(extra.into_iter().map(|(k, v)| (k, (v.clone(), v), false)))
        {
            let key = member(&raw, p)?;
            reserve(&mut seen, &key)?;
            let ann = if req { a } else { format!("_Optional[{a}]") };
            self.lines.push(format!("    {key}: {ann}"));
            specs.push(format!(
                "({raw:?}, '{key}', {d}, {})",
                if req { "True" } else { "False" }
            ));
        }
        if seen.is_empty() {
            self.lines.push("    pass".into())
        }
        self.schema
            .push(format!("    {n}: [{}],", specs.join(", ")));
        Ok(())
    }
    fn table(&mut self, t: &CodeTable, n: &str, row: &str, p: Policy) -> Result<String> {
        let table = format!("{n}Table");
        reserve(&mut self.types, &table)?;
        self.lines.push(format!("class {table}(_cf.Table[{row}]):"));
        let mut indexes = vec![];
        let mut seen = HashSet::new();
        if t.preserve_source_order {
            self.lines.push(format!(
                "    @property\n    def rows(self) -> tuple[{row}, ...]:\n        return self._rows"
            ))
        }
        for i in t.indexes.iter().filter(|i| {
            i.interval.is_none() && !i.inverted && i.filter.is_empty() && !i.fields.is_empty()
        }) {
            let method = format!("get_{}", snake_case(&i.name));
            reserve(&mut seen, &method)?;
            let mut args = vec![];
            let mut keys = vec![];
            let mut fields = vec![];
            for (j, f) in i.fields.iter().enumerate() {
                args.push(format!("k{j}: {}", shape(&f.code_type).0));
                keys.push(format!("k{j}"));
                fields.push(member(&f.name, p)?);
            }
            let (kind, ret) = if i.unique {
                ("True", format!("_Optional[{row}]"))
            } else {
                ("False", format!("tuple[{row}, ...]"))
            };
            indexes.push(format!("({:?}, {fields:?}, {kind})", i.name));
            self.lines.push(format!(
                "    def {method}(self, {}) -> {ret}:\n        return self._lookup({:?}, ({},))",
                args.join(", "),
                i.name,
                keys.join(", ")
            ));
        }
        self.lines
            .push(format!("    _indexes = [{}]", indexes.join(", ")));
        Ok(table)
    }
}
fn render(input: &CodeExportInput<'_>) -> Result<Vec<String>> {
    let o = &input.target.options;
    let p = o.keyword_conflict;
    #[derive(Default, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Options {}
    o.language_options::<Options>("python")?;
    if o.naming != Python.default_naming()
        || o.i18n.mode != I18nMode::Generic
        || p == Policy::RawIdentifier
        || input.target.namespace.is_some()
    {
        return Err(invalid("python options"));
    }
    let m = build_code_model(input.meta, &input.target_tags, &input.runtime_data_files)?;
    let mut out = Source::default();
    reserve(&mut out.types, "GameData")?;
    reserve(&mut out.types, "LazyGameData")?;
    out.lines.push("from __future__ import annotations\nfrom functools import cached_property as _cached_property\nfrom typing import Optional as _Optional\nimport config_forge_runtime as _cf\nREADER_CONTRACT = '1.0'".into());
    for e in &m.enums {
        let n = pascal_case(&e.name);
        reserve(&mut out.types, &n)?;
        out.lines.push(format!("class {n}(_cf.Enum):\n    pass"));
        let mut seen = HashSet::new();
        for v in &e.values {
            let key = pascal_case(&v.name);
            reserve(&mut seen, &key)?;
            out.lines.push(format!("    {key} = {:?}", v.name))
        }
    }
    for s in &m.structs {
        out.record(&pascal_case(&s.name), &s.fields, vec![], p)?
    }
    let mut attrs = vec![];
    let mut loads = vec![];
    let mut lazy = vec![];
    let mut preload = vec![];
    let mut revisions = vec![];
    let mut seen = HashSet::from(["load".into(), "preload_all".into()]);
    for t in &m.tables {
        let n = pascal_case(&t.name);
        let row = format!("{n}Row");
        let k = member(&t.name, p)?;
        reserve(&mut seen, &k)?;
        let mut extra = vec![];
        for f in &t.fragments {
            let ty = if let CodeFragmentPayload::Struct { name } = &f.payload {
                pascal_case(name)
            } else {
                let ty = format!("{n}{}Fragment", pascal_case(&f.name));
                out.record(&ty, &f.fields, vec![], p)?;
                ty
            };
            extra.push((f.name.clone(), ty))
        }
        out.record(&row, &t.fields, extra, p)?;
        let (ty, expr) = if t.kind == CodeTableKind::Object {
            (row.clone(), format!("reader.object({:?}, {row})", t.name))
        } else {
            let table = out.table(t, &n, &row, p)?;
            (
                table.clone(),
                format!("{table}({:?}, reader.rows({:?}, {row}))", t.name, t.name),
            )
        };
        attrs.push(format!("    {k}: {ty}"));
        let revision = t.schema_revision.ok_or_else(|| invalid(&t.name))?;
        revisions.push(format!("    {:?}: {revision},", t.name));
        loads.push(format!("            {k}=data.{k},"));
        lazy.push(format!("    @_cached_property\n    def {k}(self) -> {ty}:\n        reader = self._reader\n        return {expr}"));
        preload.push(format!("        _ = self.{k}"));
    }
    out.lines.push("_SCHEMA = {".into());
    out.lines.extend(out.schema);
    out.lines.push("}\n_REVISIONS = {".into());
    out.lines.extend(revisions);
    out.lines
        .push("}\n@_cf.dataclass(frozen=True)\nclass GameData:".into());
    out.lines.extend(attrs);
    out.lines.push("    @classmethod\n    def load(cls, loader: _cf.Loader) -> GameData:\n        data = LazyGameData(loader)\n        return cls(".into());
    out.lines.extend(loads);
    out.lines.push("        )".into());
    let relation_start = out.lines.len();
    for t in &m.tables {
        for fk in &t.foreign_keys {
            let Some(link) = &fk.linked_field else {
                continue;
            };
            if !m.tables.iter().any(|d| {
                d.name == fk.target_table
                    && d.indexes.iter().any(|i| {
                        i.name == fk.target_index
                            && i.unique
                            && i.filter.is_empty()
                            && i.interval.is_none()
                            && !i.inverted
                    })
            }) {
                continue;
            }
            let method = format!("{}_{}", member(&t.name, p)?, member(&link.name, p)?);
            reserve(&mut seen, &method)?;
            let lookup = format!(
                "self.{}.get_{}",
                member(&fk.target_table, p)?,
                snake_case(&fk.target_index)
            );
            let list =
                fk.fields.len() == 1 && matches!(fk.fields[0].code_type, CodeTypeRef::List(_));
            let dst = format!("{}Row", pascal_case(&fk.target_table));
            let ret = if list {
                format!("tuple[{dst}, ...]")
            } else {
                dst
            };
            out.lines.push(format!(
                "    def {method}(self, row: {}Row) -> _Optional[{ret}]:",
                pascal_case(&t.name)
            ));
            let mut args = vec![];
            for f in &fk.fields {
                let a = format!("row.{}", member(&f.name, p)?);
                if !f.required {
                    out.lines
                        .push(format!("        if {a} is None:\n            return None"))
                }
                args.push(a)
            }
            let args = args.join(", ");
            out.lines.push(if list {
                format!("        return _cf.link_many({lookup}, {args})")
            } else {
                format!("        return {lookup}({args})")
            });
        }
    }
    let relation_end = out.lines.len();
    out.lines.push("class LazyGameData:\n    def __init__(self, loader: _cf.Loader):\n        self._reader = _cf.Reader(loader, _SCHEMA, _REVISIONS)\n    def preload_all(self) -> None:\n        pass".into());
    out.lines.extend(preload);
    out.lines.extend(lazy);
    out.lines.extend_from_within(relation_start..relation_end);
    Ok(out.lines)
}
