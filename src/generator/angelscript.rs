// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! AngelScript declarations, exact lookups and SDK JSON loading.
mod index;
mod json;
use super::*;
use crate::{
    Result,
    artifact::ArtifactSink,
    code_artifact::{CodeVectorElementType, KeywordConflictPolicy, naming::pascal_case},
};
use serde::Deserialize;
use std::{collections::HashSet, path::PathBuf};

const LANGUAGE: &str = "angelscript_unreal";
pub(crate) struct AngelScript;

#[derive(Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Profile {
    #[default]
    Unreal,
    Sdk,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Options {
    profile: Profile,
    type_name_prefix: String,
}

fn invalid(name: &str) -> crate::ConfigForgeError {
    crate::code_artifact::generator_option_error(
        crate::diagnostic::code::CF_GENERATOR_INVALID_OPTION,
        "generator.angelscript_unreal",
        format!("Unsupported AngelScript option or invalid/conflicting symbol: {name}"),
        name,
        "unique AngelScript identifier or supported option",
        "Check the profile, type_name_prefix, file name and PascalCase names.",
    )
}

fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn reserve(names: &mut HashSet<String>, name: &str) -> Result<()> {
    if !identifier(name) || !names.insert(name.to_ascii_lowercase()) {
        return Err(invalid(name));
    }
    Ok(())
}

impl ArtifactGenerator for AngelScript {
    fn type_id(&self) -> &'static str {
        LANGUAGE
    }
    fn requirements(&self) -> GeneratorRequirements {
        GeneratorRequirements::meta_only()
    }
    fn plan_artifacts(&self, input: &GeneratorCommonInput<'_>) -> Result<Vec<PathBuf>> {
        let code = input.code_export_input(self)?;
        Ok(vec![plan(&code)?.0])
    }
    fn generate(&self, input: &GeneratorTaskInput<'_, '_>, sink: &ArtifactSink) -> Result<()> {
        super::generate_code_artifact_to_sink(self, &input.common, sink)
    }
}

impl CodeGenerator for AngelScript {
    fn language(&self) -> &'static str {
        LANGUAGE
    }
    fn default_naming(&self) -> NamingConfig {
        NamingConfig {
            type_name: CaseStyle::PascalCase,
            enum_value: CaseStyle::PascalCase,
            field: CaseStyle::PascalCase,
            function: CaseStyle::PascalCase,
            constant: CaseStyle::PascalCase,
        }
    }
    fn generate_to_sink(&self, input: &CodeExportInput<'_>, sink: &ArtifactSink) -> Result<()> {
        let (path, lines) = plan(input)?;
        write_code_to_sink(sink, path, input.target.options.formatting, |w| {
            write_file_header(self, w, input);
            for line in lines {
                w.line(line);
            }
            Ok(())
        })
    }
}

fn plan(input: &CodeExportInput<'_>) -> Result<(PathBuf, Vec<String>)> {
    let target = &input.target;
    let options = target.options.language_options::<Options>(LANGUAGE)?;
    let file = target.single_file_name("GameConfig", "as");
    if !file.strip_suffix(".as").is_some_and(identifier) {
        return Err(invalid(&file));
    }
    if !options.type_name_prefix.is_empty() && !identifier(&options.type_name_prefix) {
        return Err(invalid(&options.type_name_prefix));
    }
    if target.namespace.is_some()
        || target.module_name != AngelScript.default_module_name()
        || target.options.naming != AngelScript.default_naming()
        || target.options.keyword_conflict == KeywordConflictPolicy::RawIdentifier
        || target.options.i18n.mode != I18nMode::Generic
    {
        return Err(invalid(
            "namespace/module_name/naming/keyword_conflict/i18n",
        ));
    }
    let model = build_code_model(input.meta, &input.target_tags, &input.runtime_data_files)?;
    let mut output = Source {
        options,
        names: HashSet::new(),
        lines: Vec::new(),
    };
    for e in &model.enums {
        let ty = format!(
            "E{}{}",
            output.options.type_name_prefix,
            pascal_case(&e.name)
        );
        reserve(&mut output.names, &ty)?;
        let mut variants = HashSet::new();
        output.lines.push(format!("enum {ty} {{"));
        for v in &e.values {
            let key = pascal_case(&v.name);
            reserve(&mut variants, &key)?;
            output.lines.push(format!("    {key},"));
        }
        output.lines.push("}".into());
    }
    for s in &model.structs {
        output.record(&pascal_case(&s.name), &s.fields, vec![])?;
    }
    for t in &model.tables {
        output.table(t)?;
    }
    if output.sdk() {
        output.json_loader(&model)?;
    }
    Ok((target.out_dir.join(file), output.lines))
}

struct Source {
    options: Options,
    names: HashSet<String>,
    lines: Vec<String>,
}

impl Source {
    fn sdk(&self) -> bool {
        self.options.profile == Profile::Sdk
    }
    fn array(&self, ty: &str) -> String {
        if self.sdk() {
            format!("array<{ty}>")
        } else {
            format!("TArray<{ty}>")
        }
    }
    fn ty(&self, field: &CodeTypeRef) -> String {
        use CodeTypeRef as T;
        let prefix = &self.options.type_name_prefix;
        match field {
            T::Int | T::Int64 => "int64",
            T::UInt | T::UInt64 => "uint64",
            T::Int32 => "int",
            T::UInt32 => "uint",
            T::Float => {
                if self.sdk() {
                    "double"
                } else {
                    "float64"
                }
            }
            T::Bool => "bool",
            T::String | T::Text | T::Asset => {
                if self.sdk() {
                    "string"
                } else {
                    "FString"
                }
            }
            T::Struct { name } => return format!("F{prefix}{}", pascal_case(name)),
            T::Enum { name } => return format!("E{prefix}{}", pascal_case(name)),
            T::List(inner) => return self.array(&self.ty(inner)),
            T::Color
            | T::Vector {
                element: CodeVectorElementType::Float,
                ..
            } => return self.array(&self.ty(&T::Float)),
            T::Vector { .. } => return self.array("int"),
        }
        .into()
    }

    fn begin(&mut self, name: &str) -> Result<String> {
        let ty = format!("F{}{name}", self.options.type_name_prefix);
        reserve(&mut self.names, &ty)?;
        let keyword = if self.sdk() { "class" } else { "struct" };
        self.lines.push(format!("{keyword} {ty} {{"));
        Ok(ty)
    }

    fn record(
        &mut self,
        name: &str,
        fields: &[CodeField],
        mut extra: Vec<(String, String, bool)>,
    ) -> Result<String> {
        let ty = self.begin(name)?;
        let mut seen = HashSet::from([ty.to_ascii_lowercase()]);
        let mut members = fields
            .iter()
            .map(|f| (pascal_case(&f.name), self.ty(&f.code_type), f.required))
            .collect::<Vec<_>>();
        members.append(&mut extra);
        for (key, kind, required) in members {
            reserve(&mut seen, &key)?;
            if !required {
                reserve(&mut seen, &format!("Has{key}"))?;
                self.lines.push(format!("    bool Has{key} = false;"));
            }
            self.lines.push(format!("    {kind} {key};"));
        }
        self.lines.push("}".into());
        Ok(ty)
    }

    fn table(&mut self, t: &CodeTable) -> Result<()> {
        let name = pascal_case(&t.name);
        let mut extra = Vec::new();
        for f in &t.fragments {
            let key = pascal_case(&f.name);
            let ty = match &f.payload {
                CodeFragmentPayload::Struct { name } => {
                    format!("F{}{}", self.options.type_name_prefix, pascal_case(name))
                }
                CodeFragmentPayload::InlineFields => {
                    self.record(&format!("{name}{key}Fragment"), &f.fields, vec![])?
                }
            };
            extra.push((key, ty, false));
        }
        if t.kind == CodeTableKind::Object {
            self.record(&format!("{name}Object"), &t.fields, extra)?;
            return Ok(());
        }
        let row = self.record(&format!("{name}Row"), &t.fields, extra)?;
        self.begin(&format!("{name}Table"))?;
        if self.sdk() {
            return self.indexed_table(t, &row);
        }
        self.lines.push(format!("    {} Rows;", self.array(&row)));
        let mut methods = HashSet::new();
        for index in t.indexes.iter().filter(|i| i.unique) {
            let method = format!("TryGet{}", pascal_case(&index.name));
            reserve(&mut methods, &method)?;
            let mut args = Vec::new();
            let mut checks = Vec::new();
            for (i, field) in index.fields.iter().enumerate() {
                let key = pascal_case(&field.name);
                args.push(format!("{} Key{i}", self.ty(&field.code_type)));
                if !field.required {
                    checks.push(format!("Rows[I].Has{key}"));
                }
                checks.push(format!("Rows[I].{key} == Key{i}"));
            }
            if checks.is_empty() {
                return Err(invalid(&index.name));
            }
            args.push(format!("{row}&out Item"));
            let len = "Num";
            self.lines.extend([
                format!("    bool {method}({}) const {{", args.join(", ")),
                format!("        for (int I = 0; I < int(Rows.{len}()); ++I) {{"),
                format!("            if ({}) {{", checks.join(" && ")),
                "                Item = Rows[I];".into(),
                "                return true;".into(),
                "            }".into(),
                "        }".into(),
                format!("        Item = {row}();"),
                "        return false;".into(),
                "    }".into(),
            ]);
        }
        self.lines.push("}".into());
        Ok(())
    }
}
