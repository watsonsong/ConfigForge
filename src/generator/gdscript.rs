// SPDX-License-Identifier: Apache-2.0
use super::*;
use crate::code_artifact::CodeVectorElementType;
use crate::{Result, artifact::ArtifactSink, code_artifact::naming::pascal_case};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Unsigned64Policy {
    #[default]
    String,
    Int,
}
#[derive(Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum OptionalPolicy {
    #[default]
    PresenceFlag,
    Nullable,
}
#[derive(Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum EnumPolicy {
    #[default]
    Integer,
    String,
}
#[derive(Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum BuiltinPolicy {
    #[default]
    Native,
    Components,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Options {
    unsigned_64_policy: Unsigned64Policy,
    optional_policy: OptionalPolicy,
    enum_policy: EnumPolicy,
    builtin_policy: BuiltinPolicy,
}
pub(crate) struct GdScript;
fn path(input: &CodeExportInput<'_>) -> PathBuf {
    input
        .target
        .out_dir
        .join(input.target.single_file_name("game_config", "gd"))
}
impl ArtifactGenerator for GdScript {
    fn type_id(&self) -> &'static str {
        "gdscript"
    }
    fn requirements(&self) -> GeneratorRequirements {
        GeneratorRequirements::meta_only()
    }
    fn plan_artifacts(&self, input: &GeneratorCommonInput<'_>) -> Result<Vec<PathBuf>> {
        let code = input.code_export_input(self)?;
        code.target
            .options
            .language_options::<Options>(self.language())?;
        if path(&code).extension().and_then(|s| s.to_str()) != Some("gd") {
            return Err(invalid("file_name"));
        }
        if code.target.options.naming != self.default_naming() {
            return Err(invalid("naming"));
        }
        if code.target.options.i18n.mode != I18nMode::Generic {
            return Err(invalid("i18n.mode"));
        }
        let model = build_code_model(code.meta, &code.target_tags, &code.runtime_data_files)?;
        validate(&model, code.target.options.keyword_conflict)?;
        Ok(vec![path(&code)])
    }
    fn generate(&self, input: &GeneratorTaskInput<'_, '_>, sink: &ArtifactSink) -> Result<()> {
        super::generate_code_artifact_to_sink(self, &input.common, sink)
    }
}
impl CodeGenerator for GdScript {
    fn language(&self) -> &'static str {
        "gdscript"
    }
    fn line_comment_prefix(&self) -> &'static str {
        "#"
    }
    fn default_naming(&self) -> NamingConfig {
        NamingConfig {
            type_name: CaseStyle::PascalCase,
            enum_value: CaseStyle::ScreamingSnakeCase,
            field: CaseStyle::SnakeCase,
            function: CaseStyle::SnakeCase,
            constant: CaseStyle::ScreamingSnakeCase,
        }
    }
    fn generate_to_sink(&self, input: &CodeExportInput<'_>, sink: &ArtifactSink) -> Result<()> {
        let options = input
            .target
            .options
            .language_options::<Options>(self.language())?;
        let model = build_code_model(input.meta, &input.target_tags, &input.runtime_data_files)?;
        validate(&model, input.target.options.keyword_conflict)?;
        write_code_to_sink(sink, path(input), input.target.options.formatting, |out| {
            write_file_header(self, out, input);
            out.line("extends RefCounted");
            out.line(format!(
                "const UNSIGNED_AS_INT = {}",
                options.unsigned_64_policy == Unsigned64Policy::Int
            ));
            render(out, &model, &options);
            Ok(())
        })
    }
}
fn field_type(t: &CodeTypeRef, o: &Options) -> String {
    use CodeTypeRef as T;
    match t {
        T::Color | T::Vector { .. } if o.builtin_policy == BuiltinPolicy::Components => {
            "Dictionary".into()
        }
        T::Enum { .. } if o.enum_policy == EnumPolicy::String => "String".into(),
        T::UInt | T::UInt64 if o.unsigned_64_policy == Unsigned64Policy::String => "String".into(),
        T::Int | T::Int32 | T::Int64 | T::UInt | T::UInt32 | T::UInt64 | T::Enum { .. } => {
            "int".into()
        }
        T::String | T::Text | T::Asset => "String".into(),
        T::Bool => "bool".into(),
        T::Float => "float".into(),
        T::Color => "Color".into(),
        T::Vector {
            dimension, element, ..
        } => format!(
            "Vector{dimension}{}",
            if *element == CodeVectorElementType::Int {
                "i"
            } else {
                ""
            }
        ),
        T::Struct { name } => pascal_case(name),
        T::List(inner) => format!("Array[{}]", field_type(inner, o)),
    }
}
fn descriptor(f: &CodeField, t: &CodeTypeRef, o: &Options) -> String {
    use CodeTypeRef as T;
    match t {
        T::List(inner) => format!("[\"list\", {}]", descriptor(f, inner, o)),
        T::Struct { name } => format!("[\"record\", {}]", pascal_case(name)),
        T::Enum { name } if o.enum_policy == EnumPolicy::String => {
            format!("[\"enum_name\", {name:?}]")
        }
        T::Vector { components, .. } if o.builtin_policy == BuiltinPolicy::Components => {
            format!("[\"components\", {components:?}]")
        }
        T::Color if o.builtin_policy == BuiltinPolicy::Components => {
            r#"["components", ["r", "g", "b", "a"]]"#.into()
        }
        T::Enum { name } => format!("[\"enum\", {:?}]", name),
        T::Vector { components, .. } => format!(
            "[{:?}, {:?}]",
            field_type(t, &Options::default()),
            components
        ),
        T::Color => {
            let byte = matches!(&f.builtin_options, Some(ir::CodeBuiltinFieldOptions::Color(c)) if c.channel.as_str()=="byte");
            format!("[\"Color\", {}]", if byte { 255 } else { 1 })
        }
        _ => format!("[\"{t:?}\"]"),
    }
}
fn record(
    out: &mut impl CodeWriterLike,
    name: &str,
    fields: &[CodeField],
    frags: &[(String, String)],
    o: &Options,
) {
    out.line(format!("class {name}:"));
    out.line("    var present: Dictionary = {}");
    for f in fields {
        out.line(format!(
            "    var {}: {}",
            member(&f.name),
            if !f.required && o.optional_policy == OptionalPolicy::Nullable {
                "Variant".into()
            } else {
                field_type(&f.code_type, o)
            }
        ));
    }
    for (field, ty) in frags {
        out.line(format!("    var {}: {ty}", member(field)));
    }
    out.line("    static func layout() -> Array:");
    out.line("        return [");
    for f in fields {
        out.line(format!(
            "            [{:?}, {}, {}{}],",
            f.name,
            f.required,
            descriptor(f, &f.code_type, o),
            alias(&f.name)
        ));
    }
    for (field, ty) in frags {
        out.line(format!(
            "            [{field:?}, false, [\"record\", {ty}]{}],",
            alias(field)
        ));
    }
    out.line("        ]");
}
fn render(out: &mut impl CodeWriterLike, m: &CodeModel, o: &Options) {
    out.line("const READER_CONTRACT = \"1.0\"");
    for e in &m.enums {
        let values = e.values.iter().map(|v| v.name.as_str()).collect::<Vec<_>>();
        out.line(format!(
            "const {} = {:?}",
            pascal_case(&e.name).to_uppercase(),
            values
        ));
    }
    for s in &m.structs {
        record(out, &pascal_case(&s.name), &s.fields, &[], o);
    }
    for t in &m.tables {
        let base = pascal_case(&t.name);
        let mut fragments = vec![];
        for f in &t.fragments {
            let ty = match &f.payload {
                CodeFragmentPayload::Struct { name } => pascal_case(name),
                CodeFragmentPayload::InlineFields => {
                    let ty = format!("{base}{}Fragment", pascal_case(&f.name));
                    record(out, &ty, &f.fields, &[], o);
                    ty
                }
            };
            fragments.push((f.name.clone(), ty));
        }
        record(out, &format!("{base}Row"), &t.fields, &fragments, o);
        if t.kind == CodeTableKind::Object {
            continue;
        }
        out.line(format!("class {base}Table:"));
        out.line(format!("    var rows: Array[{base}Row] = []"));
        out.line("    var indexes: Dictionary = {}");
        for i in &t.indexes {
            if i.interval.is_some() || i.inverted || !i.filter.is_empty() || i.fields.is_empty() {
                continue;
            }
            let args = i
                .fields
                .iter()
                .enumerate()
                .map(|(n, f)| format!("k{n}: {}", field_type(&f.code_type, o)))
                .collect::<Vec<_>>()
                .join(", ");
            let keys = (0..i.fields.len())
                .map(|n| format!("k{n}"))
                .collect::<Vec<_>>()
                .join(", ");
            let (prefix, ty, empty) = if i.unique {
                ("get", format!("{base}Row"), "null")
            } else {
                ("find", "Array".into(), "[]")
            };
            out.line(format!("    func {prefix}_{}({args}) -> {ty}:", i.name));
            out.line(format!(
                "        return indexes[{:?}].get([{keys}], {empty})",
                i.name
            ));
        }
    }
    out.line("class GameData:");
    out.line("    var source");
    out.line("    var error = null");
    for t in &m.tables {
        let suffix = if t.kind == CodeTableKind::Object {
            "Row"
        } else {
            "Table"
        };
        out.line(format!(
            "    var {}: {}{}",
            member(&t.name),
            pascal_case(&t.name),
            suffix
        ));
    }
    let facade = concat!(include_str!("gdscript/facade.gd.in"), "\n");
    let aliases = m
        .tables
        .iter()
        .filter(|t| reserved(&t.name))
        .map(|t| format!("{:?}: {:?}", t.name, member(&t.name)))
        .collect::<Vec<_>>();
    let (binding, property) = if aliases.is_empty() {
        (String::new(), "table")
    } else {
        (
            format!(
                "        var property_name = {{{}}}.get(table, table)\n",
                aliases.join(", ")
            ),
            "property_name",
        )
    };
    out.raw(
        facade
            .replace("#BINDING#", &binding)
            .replace("#PROPERTY#", property),
    );
    out.line("    static func schema() -> Dictionary:");
    out.line("        return {");
    for t in &m.tables {
        let base = pascal_case(&t.name);
        let table = if t.kind == CodeTableKind::Object {
            "null".into()
        } else {
            format!("{base}Table")
        };
        let rev = t.schema_revision.unwrap_or_default().to_le_bytes();
        out.line(format!(
            "            {:?}: [{base}Row, {table}, {rev:?}, [",
            t.name
        ));
        for i in &t.indexes {
            if i.interval.is_some() || i.inverted || !i.filter.is_empty() || i.fields.is_empty() {
                continue;
            }
            let keys = i.fields.iter().map(|f| member(&f.name)).collect::<Vec<_>>();
            let optional = i
                .fields
                .iter()
                .filter(|f| !f.required)
                .map(|f| &f.name)
                .collect::<Vec<_>>();
            let presence = if optional.is_empty() {
                String::new()
            } else {
                format!(", {optional:?}")
            };
            out.line(format!(
                "                [{:?}, {}, {keys:?}{presence}],",
                i.name, i.unique
            ));
        }
        out.line("            ]],");
    }
    out.line("        }");
    out.line("    static func variants() -> Dictionary:");
    out.line("        return {");
    for e in &m.enums {
        out.line(format!(
            "            {:?}: {},",
            e.name,
            pascal_case(&e.name).to_uppercase()
        ));
    }
    out.line("        }");
    for t in &m.tables {
        for fk in &t.foreign_keys {
            if let Some(link) = &fk.linked_field {
                let args = fk
                    .fields
                    .iter()
                    .map(|f| format!("row.{}", member(&f.name)))
                    .collect::<Vec<_>>();
                out.line(format!(
                    "    func {}_{}(row: {}Row):",
                    t.name,
                    link.name,
                    pascal_case(&t.name)
                ));
                for field in fk.fields.iter().filter(|f| !f.required) {
                    let missing = if matches!(field.code_type, CodeTypeRef::List(_)) {
                        "[]"
                    } else {
                        "null"
                    };
                    out.line(format!(
                        "        if not row.present.has({:?}): return {missing}",
                        field.name
                    ));
                }
                out.line(format!("        var target = fetch({:?})", fk.target_table));
                out.line("        if target == null: return null");
                if fk.fields.len() == 1 && matches!(fk.fields[0].code_type, CodeTypeRef::List(_)) {
                    out.line("        var result = []");
                    out.line(format!(
                        "        for key in {}: result.append(target.get_{}(key))",
                        args[0], fk.target_index
                    ));
                    out.line("        return result");
                } else {
                    out.line(format!(
                        "        return target.get_{}({})",
                        fk.target_index,
                        args.join(", ")
                    ));
                }
            }
        }
    }
}

fn invalid(name: &str) -> crate::ConfigForgeError {
    crate::code_artifact::generator_option_error(
        crate::diagnostic::code::CF_GENERATOR_INVALID_OPTION,
        "generator.gdscript",
        format!("unsupported GDScript option or conflicting identifier: {name}"),
        name,
        "a unique GDScript identifier or supported option",
        "Rename the symbol or remove the unsupported option.",
    )
}

const RESERVED: &str = "class class_name extends func var const static enum signal pass return if else elif for while break continue match when as await and or not in is null true false self super preload load assert breakpoint void namespace trait get set new _init free get_class get_script call connect emit_signal to_string int float bool String Array Dictionary RefCounted Object Node Vector2 Vector3 Vector4 Vector2i Vector3i Vector4i Color";
fn reserved(name: &str) -> bool {
    RESERVED.split_whitespace().any(|w| w == name)
}
fn member(name: &str) -> String {
    if reserved(name) {
        format!("{name}_")
    } else {
        name.to_owned()
    }
}
fn alias(name: &str) -> String {
    if reserved(name) {
        format!(", {:?}", member(name))
    } else {
        String::new()
    }
}
fn validate(model: &CodeModel, policy: crate::code_artifact::KeywordConflictPolicy) -> Result<()> {
    use std::collections::HashSet;
    fn symbol(names: &mut HashSet<String>, name: &str) -> Result<()> {
        if name.is_empty()
            || name.starts_with(|c: char| c.is_ascii_digit())
            || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
            || RESERVED.split_whitespace().any(|w| w == name)
            || !names.insert(name.into())
        {
            return Err(invalid(name));
        }
        Ok(())
    }
    fn check(
        names: &mut HashSet<String>,
        name: &str,
        policy: crate::code_artifact::KeywordConflictPolicy,
    ) -> Result<()> {
        let escaped = crate::code_artifact::naming::resolve_keyword_conflict(
            name.to_owned(),
            policy,
            reserved,
            |_| None,
        )
        .map_err(|_| invalid(name))?;
        symbol(names, &escaped)
    }
    fn fields(
        fields: &[CodeField],
        policy: crate::code_artifact::KeywordConflictPolicy,
    ) -> Result<HashSet<String>> {
        let mut names = HashSet::from(["present".to_owned(), "layout".to_owned()]);
        for f in fields {
            check(&mut names, &f.name, policy)?;
        }
        Ok(names)
    }
    let mut types = HashSet::from([
        "GameData".to_owned(),
        "READER_CONTRACT".into(),
        "UNSIGNED_AS_INT".into(),
    ]);
    let mut members = HashSet::from(
        [
            "source",
            "error",
            "fetch",
            "schema",
            "variants",
            "lazy",
            "load_all",
            "preload_all",
        ]
        .map(String::from),
    );
    for e in &model.enums {
        symbol(&mut types, &pascal_case(&e.name).to_uppercase())?;
    }
    for s in &model.structs {
        symbol(&mut types, &pascal_case(&s.name))?;
        fields(&s.fields, policy)?;
    }
    for t in &model.tables {
        check(&mut members, &t.name, policy)?;
        let base = pascal_case(&t.name);
        symbol(&mut types, &format!("{base}Row"))?;
        if t.kind == CodeTableKind::Collection {
            symbol(&mut types, &format!("{base}Table"))?;
        }
        let mut names = fields(&t.fields, policy)?;
        for f in &t.fragments {
            check(&mut names, &f.name, policy)?;
            if matches!(f.payload, CodeFragmentPayload::InlineFields) {
                symbol(
                    &mut types,
                    &format!("{base}{}Fragment", pascal_case(&f.name)),
                )?;
                fields(&f.fields, policy)?;
            }
        }
        let mut queries = HashSet::new();
        for i in &t.indexes {
            symbol(&mut queries, &format!("query_{}", i.name))?;
        }
        for fk in &t.foreign_keys {
            if let Some(link) = &fk.linked_field {
                symbol(&mut members, &format!("{}_{}", t.name, link.name))?;
            }
        }
    }
    Ok(())
}
