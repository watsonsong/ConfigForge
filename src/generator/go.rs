// SPDX-License-Identifier: Apache-2.0
use super::*;
use crate::code_artifact::CodeVectorElementType;
use crate::{Result, artifact::ArtifactSink, code_artifact::naming::pascal_case};

use std::path::PathBuf;

pub(crate) struct Go;
fn path(input: &CodeExportInput<'_>) -> PathBuf {
    input
        .target
        .out_dir
        .join(input.target.single_file_name("config_gen", "go"))
}
impl ArtifactGenerator for Go {
    fn type_id(&self) -> &'static str {
        "go"
    }
    fn requirements(&self) -> GeneratorRequirements {
        GeneratorRequirements::meta_only()
    }
    fn plan_artifacts(&self, input: &GeneratorCommonInput<'_>) -> Result<Vec<PathBuf>> {
        let code = input.code_export_input(self)?;
        let package = &code.target.module_name;
        let file = path(&code);
        let stem = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        const RESERVED: &str = "break default func interface select case defer go map struct chan else goto package switch const fallthrough if range type continue for import return var main";
        if !package.starts_with(|c: char| c.is_ascii_alphabetic())
            || !package
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
            || RESERVED.split_whitespace().any(|k| k == package)
        {
            return Err(invalid(package));
        }
        if !code.target.options.language_options.is_empty() {
            return Err(invalid("language options"));
        }
        if stem.is_empty() || !stem.chars().all(|c|c.is_ascii_alphanumeric() || c=='_') || stem.starts_with(['.', '_'])
            || "test windows linux darwin amd64 arm64 386 arm android ios freebsd wasm netbsd openbsd solaris illumos aix dragonfly plan9 js wasip1 ppc64 ppc64le s390x riscv64 loong64 mips mipsle mips64 mips64le"
                .split_whitespace()
                .any(|k| stem.ends_with(&format!("_{k}")))
        {
            return Err(invalid(stem));
        }
        if path(&code).extension().and_then(|s| s.to_str()) != Some("go") {
            return Err(invalid("file_name"));
        }
        if code.target.options.naming != self.default_naming() {
            return Err(invalid("naming"));
        }
        if code.target.options.i18n.mode != I18nMode::Generic {
            return Err(invalid("i18n.mode"));
        }
        Ok(vec![path(&code)])
    }
    fn generate(&self, input: &GeneratorTaskInput<'_, '_>, sink: &ArtifactSink) -> Result<()> {
        super::generate_code_artifact_to_sink(self, &input.common, sink)
    }
}
impl CodeGenerator for Go {
    fn language(&self) -> &'static str {
        "go"
    }
    fn default_module_name(&self) -> &'static str {
        "gamecfg"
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
        let model = build_code_model(input.meta, &input.target_tags, &input.runtime_data_files)?;

        write_code_to_sink(sink, path(input), input.target.options.formatting, |out| {
            write_file_header(self, out, input);
            out.line(format!("package {}", input.target.module_name));
            render(out, &model)
        })
    }
}
fn invalid(name: &str) -> crate::ConfigForgeError {
    crate::code_artifact::generator_option_error(
        crate::diagnostic::code::CF_GENERATOR_INVALID_OPTION,
        "generator.go",
        format!("unsupported Go option or conflicting identifier: {name}"),
        name,
        "a unique Go identifier or supported option",
        "Rename the symbol or remove the unsupported option.",
    )
}
fn id(s: &str) -> String {
    let p = pascal_case(s);
    if let Some(prefix) = p.strip_suffix("Id") {
        format!("{prefix}ID")
    } else {
        p
    }
}
fn shape(t: &CodeTypeRef) -> (String, String) {
    use CodeTypeRef as T;
    let (ty, fun) = match t {
        T::Int => ("int64", "Int"),
        T::Int32 => ("int32", "Int32"),
        T::UInt32 => ("uint32", "Uint32"),
        T::Int64 => ("int64", "Wide"),
        T::UInt | T::UInt64 => ("uint64", "Unsigned"),
        T::Bool => ("bool", "Bool"),
        T::Float => ("float64", "Float"),
        T::String | T::Text | T::Asset => ("string", "Text"),
        T::Struct { name } | T::Enum { name } => return (id(name), format!("read{}", id(name))),
        T::List(inner) => {
            let (ty, f) = shape(inner);
            return (format!("[]{ty}"), format!("cf.List({f})"));
        }
        T::Color => return ("[4]float64".into(), "cf.Color".into()),
        T::Vector {
            components,
            element,
            ..
        } => {
            let (scalar, func) = if *element == CodeVectorElementType::Int {
                ("int32", "Component")
            } else {
                ("float64", "Float")
            };
            let ty = format!("[{}]{scalar}", components.len());
            let values = components
                .iter()
                .map(|k| format!("cf.{func}(v.Child({k:?}))"))
                .collect::<Vec<_>>()
                .join(",");
            return (
                ty.clone(),
                format!("func(v cf.Value){ty}{{return {ty}{{{values}}}}}"),
            );
        }
    };
    (ty.into(), format!("cf.{fun}"))
}
fn record(
    w: &mut impl CodeWriterLike,
    n: &str,
    fields: &[CodeField],
    extra: &[(String, String)],
) -> Result<()> {
    let mut fs = vec![];
    for f in fields {
        let (t, r) = shape(&f.code_type);
        fs.push((&f.name, t, r, f.required))
    }
    for (k, t) in extra {
        fs.push((k, t.clone(), format!("read{t}"), false))
    }
    let mut names = std::collections::HashSet::new();
    w.line(format!("type {n} struct {{"));
    for (k, t, _, req) in &fs {
        let a = id(k);
        if !names.insert(a.clone()) || !a.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Err(invalid(k));
        }
        w.line(format!("x{a} {t}"));
        if !req {
            w.line(format!("has{a} bool"))
        }
    }
    w.line("}");
    w.line(format!("func read{n}(v cf.Value)(r {n}){{"));
    w.line(format!(
        "b:=v.Record({});_ = b",
        fs.iter().filter(|f| !f.3).count()
    ));
    let mut slot = 0;
    for (k, _, read, req) in &fs {
        let a = id(k);
        if *req {
            w.line(format!("r.x{a}=({read})(v.Child({k:?}))"))
        } else {
            w.line(format!(
                "if v.Has({k:?},b,{slot}){{r.has{a}=true;r.x{a}=({read})(v.Child({k:?}))}}"
            ));
            slot += 1
        }
    }
    w.line("return }");
    for (k, t, _, req) in fs {
        let a = id(k);
        let val = if t.starts_with("[]") {
            format!("cf.Copy(r.x{a})")
        } else {
            format!("r.x{a}")
        };
        w.line(if req {
            format!("func(r {n}) {a}() {t}{{return {val}}}")
        } else {
            format!("func(r {n}) {a}() ({t},bool){{return {val},r.has{a}}}")
        })
    }
    Ok(())
}
fn render(w: &mut impl CodeWriterLike, m: &CodeModel) -> Result<()> {
    w.line("import cf \"github.com/watsonsong/ConfigForge/runtime/go\"");
    w.line("const ReaderContract = \"1.0\"");
    let mut names = std::collections::HashSet::from([
        "GameData".to_owned(),
        "LazyGameData".to_owned(),
        "Load".to_owned(),
        "NewLazy".to_owned(),
        "ReaderContract".to_owned(),
    ]);
    let mut reserve = |n: String| {
        if n.starts_with(|c: char| c.is_ascii_uppercase()) && names.insert(n.clone()) {
            Ok(())
        } else {
            Err(invalid(&n))
        }
    };
    for e in &m.enums {
        let n = id(&e.name);
        reserve(n.clone())?;
        w.line(format!("type {n} int"));
        let mut values = vec![];
        for (i, v) in e.values.iter().enumerate() {
            let key = format!("{n}{}", id(&v.name));
            reserve(key.clone())?;
            w.line(format!("const {key} {n}={i}"));
            values.push(format!("{:?}", v.name))
        }
        w.line(format!(
            "func read{n}(v cf.Value){n}{{return {n}(v.Enum([]string{{{}}}))}}",
            values.join(",")
        ))
    }
    for s in &m.structs {
        let n = id(&s.name);
        reserve(n.clone())?;
        record(w, &n, &s.fields, &[])?
    }
    let mut tables = vec![];
    for t in &m.tables {
        let n = id(&t.name);
        let row = format!("{n}Row");
        reserve(row.clone())?;
        if n == "PreloadAll" {
            return Err(invalid(&n));
        }
        let mut extra = vec![];
        for f in &t.fragments {
            let ty = match &f.payload {
                CodeFragmentPayload::Struct { name } => id(name),
                _ => {
                    let ty = format!("{n}{}Fragment", id(&f.name));
                    reserve(ty.clone())?;
                    record(w, &ty, &f.fields, &[])?;
                    ty
                }
            };
            extra.push((f.name.clone(), ty))
        }
        record(w, &row, &t.fields, &extra)?;
        let rev = t.schema_revision.unwrap_or_default();
        let table = if t.kind == CodeTableKind::Object {
            w.line(format!("func load{n}(l cf.Loader)(*{row},error){{return cf.Object(l,{:?},{rev},read{row})}}",t.name));
            row
        } else {
            let table = format!("{n}Table");
            reserve(table.clone())?;
            indexes(w, t, &table, &row, &n, rev)?;
            table
        };
        tables.push((n, table))
    }
    relations(w, m)?;
    for lazy in [false, true] {
        let g = if lazy { "LazyGameData" } else { "GameData" };
        w.line(format!("type {g} struct {{"));
        if lazy {
            w.line("loader cf.Loader")
        }
        for (n, t) in &tables {
            w.line(if lazy {
                format!("x{n} cf.Cache[{t}]")
            } else {
                format!("x{n} *{t}")
            })
        }
        w.line("}");
        for (n, t) in &tables {
            w.line(if lazy {
                format!("func(g *{g}) {n}()(*{t},error){{return g.x{n}.Get(g.loader,load{n})}}")
            } else {
                format!("func(g *{g}) {n}()*{t}{{return g.x{n}}}")
            })
        }
    }
    w.line("func NewLazy(l cf.Loader)*LazyGameData{return &LazyGameData{loader:l}}");
    w.line("func(g *LazyGameData)PreloadAll()error{");
    for (n, _) in &tables {
        w.line(format!("if _,err:=g.{n}();err!=nil{{return err}}"))
    }
    w.line("return nil}");
    w.line("func Load(l cf.Loader)(*GameData,error){g:=new(GameData);var err error;_=err");
    for (n, _) in &tables {
        w.line(format!(
            "if g.x{n},err=load{n}(l);err!=nil{{return nil,err}}"
        ))
    }
    w.line("return g,nil}");
    Ok(())
}
fn indexes(
    w: &mut impl CodeWriterLike,
    t: &CodeTable,
    table: &str,
    row: &str,
    n: &str,
    rev: u64,
) -> Result<()> {
    let mut members = vec![format!("rows []{row}")];
    let mut build = vec![];
    let mut init = vec![];
    let mut names = std::collections::HashSet::from(["Rows".to_owned()]);
    if t.preserve_source_order {
        w.line(format!(
            "func(t *{table})Rows()[]{row}{{return cf.Copy(t.rows)}}"
        ))
    }
    for i in &t.indexes {
        if i.interval.is_some() || i.inverted || !i.filter.is_empty() || i.fields.is_empty() {
            continue;
        }
        let a = id(&i.name);
        if !names.insert(a.clone()) {
            return Err(invalid(&a));
        }
        let mut args = vec![];
        let mut keys = vec![];
        let mut vals = vec![];
        let mut checks = vec![];
        for (j, f) in i.fields.iter().enumerate() {
            let k = id(&f.name);
            args.push(format!("K{j} {}", shape(&f.code_type).0));
            keys.push(format!("K{j}"));
            vals.push(format!("r.x{k}"));
            if !f.required {
                checks.push(format!("r.has{k}"))
            }
        }
        let key = format!("key{n}{a}");
        w.line(format!("type {key} struct{{{}}}", args.join(";")));
        // Keep only row offsets in indexes. Rows may contain large inline fragments.
        let value = if i.unique { "int" } else { "[]int" };
        let ty = format!("map[{key}]{value}");
        members.push(format!("x{a} {ty}"));
        let capacity = if i.unique { ", len(rows)" } else { "" };
        init.push(format!("t.x{a}=make({ty}{capacity})"));
        let cond = if checks.is_empty() {
            "true".into()
        } else {
            checks.join("&&")
        };
        let insert = if i.unique {
            format!(
                "if _,exists:=t.x{a}[k];exists{{return nil,cf.Duplicate({:?})}};t.x{a}[k]=pos",
                t.name
            )
        } else {
            format!("t.x{a}[k]=append(t.x{a}[k],pos)")
        };
        build.push(format!(
            "if {cond}{{k:={key}{{{}}};{insert}}}",
            vals.join(",")
        ));
        let lookup = format!("t.x{a}[{key}{{{}}}]", keys.join(","));
        let method = if i.unique {
            format!(
                "({row},bool){{pos,ok:={lookup};if !ok{{return {row}{{}},false}};return t.rows[pos],true}}"
            )
        } else {
            format!(
                "[]{row}{{offsets:={lookup};if len(offsets)==0{{return nil}};result:=make([]{row},len(offsets));for j,pos:=range offsets{{result[j]=t.rows[pos]}};return result}}"
            )
        };
        w.line(format!("func(t *{table}){a}({}){method}", args.join(",")))
    }
    w.line(format!("type {table} struct{{{}}}", members.join(";")));
    w.line(format!("func load{n}(l cf.Loader)(*{table},error){{rows,err:=cf.Rows(l,{:?},{rev},read{row});if err!=nil{{return nil,err}};t:=&{table}{{rows:rows}}",t.name));
    for s in init {
        w.line(s)
    }
    w.line("for pos,r:=range rows{_=pos;_=r");
    for s in build {
        w.line(s)
    }
    w.line("};return t,nil}");
    Ok(())
}

fn relations(w: &mut impl CodeWriterLike, m: &CodeModel) -> Result<()> {
    let mut methods = m
        .tables
        .iter()
        .map(|t| id(&t.name))
        .collect::<std::collections::HashSet<_>>();
    for t in &m.tables {
        for fk in &t.foreign_keys {
            let Some(link) = &fk.linked_field else {
                continue;
            };
            let Some(target) = m.tables.iter().find(|b| b.name == fk.target_table) else {
                continue;
            };
            if !target.indexes.iter().any(|i| {
                i.name == fk.target_index
                    && i.unique
                    && i.filter.is_empty()
                    && !i.inverted
                    && i.interval.is_none()
            }) {
                continue;
            }
            let n = id(&t.name);
            let name = format!("{n}{}", id(&link.name));
            if !methods.insert(name.clone()) {
                return Err(invalid(&name));
            }
            let dst = id(&fk.target_table);
            let lookup = id(&fk.target_index);
            let list =
                fk.fields.len() == 1 && matches!(fk.fields[0].code_type, CodeTypeRef::List(_));
            let args = fk
                .fields
                .iter()
                .map(|f| format!("r.x{}", id(&f.name)))
                .collect::<Vec<_>>()
                .join(",");
            let result = if list {
                format!("[]{dst}Row")
            } else {
                format!("{dst}Row")
            };
            for lazy in [false, true] {
                let g = if lazy { "LazyGameData" } else { "GameData" };
                w.line(format!(
                    "func(g *{g}){name}(r {n}Row)(value {result},ok bool,err error){{"
                ));
                for f in &fk.fields {
                    if !f.required {
                        w.line(format!("if !r.has{}{{return}}", id(&f.name)))
                    }
                }
                if lazy {
                    w.line(format!("t,err:=g.{dst}();if err!=nil{{return}}"))
                } else {
                    w.line(format!("t:=g.{dst}()"))
                }
                if list {
                    w.line(format!("for _,key:=range {args}{{row,found:=t.{lookup}(key);if !found{{return nil,false,nil}};value=append(value,row)}};return value,true,nil}}"))
                } else {
                    w.line(format!("value,ok=t.{lookup}({args});return}}"))
                }
            }
        }
    }
    Ok(())
}
