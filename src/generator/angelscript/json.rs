// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Schema-aware conversion is generated. The embedded SDK reader owns JSON syntax and scalar checks.
use super::*;
use CodeTypeRef as T;

impl Source {
    pub(super) fn json_loader(&mut self, model: &CodeModel) -> Result<()> {
        let prefix = self.options.type_name_prefix.clone();
        let namespace = format!("CF{prefix}Json");
        self.lines.push(format!("namespace {namespace} {{"));
        self.lines
            .extend(include_str!("sdk_json.as").lines().map(str::to_owned));
        for e in &model.enums {
            let ty = format!("E{prefix}{}", pascal_case(&e.name));
            self.lines
                .push(format!("bool Read(Node@ N, {ty}&out V) {{"));
            self.lines
                .push("    if (N.Kind != \"string\") return false;".into());
            for v in &e.values {
                self.lines.push(format!(
                    "    if (N.Text == {:?}) {{ V = {ty}::{}; return true; }}",
                    v.name,
                    pascal_case(&v.name)
                ));
            }
            self.lines.push("    return false;\n}".into());
        }
        for record in &model.structs {
            self.decoder(
                &format!("F{prefix}{}", pascal_case(&record.name)),
                &record.fields,
                &[],
            );
        }
        for t in &model.tables {
            let stem = format!("F{prefix}{}", pascal_case(&t.name));
            let mut fragments = Vec::new();
            for f in &t.fragments {
                if matches!(f.payload, CodeFragmentPayload::InlineFields) {
                    let ty = format!("{stem}{}Fragment", pascal_case(&f.name));
                    self.decoder(&ty, &f.fields, &[]);
                }
                fragments.push(f.name.as_str());
            }
            let suffix = if t.kind == CodeTableKind::Object {
                "Object"
            } else {
                "Row"
            };
            self.decoder(&format!("{stem}{suffix}"), &t.fields, &fragments);
            if t.kind == CodeTableKind::Collection {
                self.collection(&stem);
            }
        }
        self.lines.push("}".into());
        let data = self.begin("GameData")?;
        let mut seen = HashSet::from([data.to_ascii_lowercase(), "loadjson".into()]);
        let mut load = Vec::new();
        let mut publish = Vec::new();
        let mut copy = Vec::new();
        for t in &model.tables {
            let name = pascal_case(&t.name);
            reserve(&mut seen, &name)?;
            let suffix = if t.kind == CodeTableKind::Object {
                "Object"
            } else {
                "Table"
            };
            let ty = format!("F{prefix}{name}{suffix}");
            copy.push(format!("        this.{name} = Other.{name};"));
            if t.kind == CodeTableKind::Collection {
                self.lines.push(format!("    {ty}@ {name} = {ty}();"));
                publish.push(format!("        @this.{name} = Next.{name};"));
            } else {
                self.lines.push(format!("    {ty} {name};"));
                publish.push(format!("        this.{name} = Next.{name};"));
            }
            let path = format!("Base + {:?}", format!("{}.json", t.data_file));
            let call = if t.kind == CodeTableKind::Collection {
                format!("Load({path}, Next.{name}, R, {:?})", t.name)
            } else {
                format!("Decode(R.Open({path}), Next.{name}, R, {:?})", t.name)
            };
            load.push(format!(
                "        if (!{namespace}::{call}) {{ Error = R.Error; return false; }}"
            ));
        }
        // Transfer handles only when publishing a successful load. Explicit
        // GameData copies must still copy the tables, not share mutable indexes.
        self.lines.push(format!(
            "    {data}() {{}}\n    {data}(const {data} &in Other) {{ opAssign(Other); }}"
        ));
        self.lines
            .push(format!("    {data}& opAssign(const {data} &in Other) {{"));
        self.lines.extend(copy);
        self.lines.push("        return this;\n    }".into());
        self.relations(model, &mut seen)?;
        self.lines
            .push("    bool LoadJson(const string &in Directory, string &out Error) {".into());
        self.lines.push(format!(
            "        {data} Next;\n        {namespace}::Reader R;"
        ));
        self.lines.push("        string Base = Directory;\n        if (Base.length() > 0 && Base[Base.length()-1] != 47) Base += \"/\";".into());
        self.lines.extend(load);
        self.lines.extend(publish);
        self.lines
            .push("        Error = \"\";\n        return true;\n    }\n}".into());
        Ok(())
    }

    fn decoder(&mut self, ty: &str, fields: &[CodeField], fragments: &[&str]) {
        self.lines.push(format!(
            "bool Decode(Node@ N, {ty}@ V, Reader@ R, const string &in P) {{"
        ));
        self.lines.push(
            "    if (N is null || N.Kind != \"object\") return R.Fail(P, \"expected object\");"
                .into(),
        );
        for field in fields {
            self.field(&field.name, field.required, Some(&field.code_type));
        }
        for name in fragments {
            self.field(name, false, None);
        }
        self.lines.push("    return true;\n}".into());
    }

    fn field(&mut self, name: &str, required: bool, ty: Option<&T>) {
        let key = pascal_case(name);
        self.lines.push(format!(
            "    {{\n        Node@ X = N.Get({name:?});\n        string Path = P + {:?};",
            format!(".{name}")
        ));
        if required {
            self.lines.push("        if (X is null || X.Kind == \"null\") return R.Fail(Path, \"required field missing\");".into());
        } else {
            self.lines.push(format!(
                "        V.Has{key} = X !is null && X.Kind != \"null\";\n        if (V.Has{key}) {{"
            ));
        }
        self.value(ty, &format!("V.{key}"), "X", "Path", 0);
        if !required {
            self.lines.push("        }".into());
        }
        self.lines.push("    }".into());
    }

    fn value(&mut self, ty: Option<&T>, dest: &str, node: &str, path: &str, depth: usize) {
        let fail = format!("return R.Fail({path}, \"invalid value\");");
        let check = match ty {
            None | Some(T::Struct { .. }) => format!("Decode({node}, {dest}, R, {path})"),
            Some(T::Enum { .. }) => format!("Read({node}, {dest})"),
            Some(T::Bool) => format!("R.Boolean({node}, {dest})"),
            Some(T::String | T::Text | T::Asset) => format!("R.Text({node}, {dest})"),
            Some(T::Float) => format!("R.Float({node}, {dest})"),
            Some(T::List(inner)) => {
                let i = format!("I{depth}");
                self.lines.push(format!("        if ({node}.Kind != \"array\") {fail}\n        {dest}.resize({node}.Values.length());\n        for (uint {i}=0; {i} < {dest}.length(); ++{i}) {{"));
                self.value(
                    Some(inner),
                    &format!("{dest}[{i}]"),
                    &format!("{node}.Values[{i}]"),
                    &format!("{path} + \"[\" + {i} + \"]\""),
                    depth + 1,
                );
                self.lines.push("        }".into());
                return;
            }
            Some(t @ (T::Color | T::Vector { .. })) => {
                let names = match t {
                    T::Vector { components, .. } => {
                        components.iter().map(String::as_str).collect::<Vec<_>>()
                    }
                    _ => vec!["r", "g", "b", "a"],
                };
                self.lines.push(format!(
                    "        if ({node}.Kind != \"object\") {fail}\n        {dest}.resize({});",
                    names.len()
                ));
                for (i, name) in names.iter().enumerate() {
                    self.lines.push(format!("        double C{i};\n        if (!R.Float({node}.Get({name:?}), C{i}, true)) {fail}"));
                    if matches!(
                        t,
                        T::Vector {
                            element: CodeVectorElementType::Int,
                            ..
                        }
                    ) {
                        self.lines.push(format!("        if (C{i} < -2147483648.0 || C{i} > 2147483647.0 || int(C{i}) != C{i}) {fail}\n        {dest}[{i}] = int(C{i});"));
                    } else {
                        self.lines.push(format!("        {dest}[{i}] = C{i};"));
                    }
                }
                return;
            }
            Some(t) => {
                let bits = if matches!(t, T::Int32 | T::UInt32) {
                    32
                } else {
                    64
                };
                let signed = matches!(t, T::Int | T::Int32 | T::Int64);
                let cast = self.ty(t);
                self.lines.push(format!("        uint64 Raw;\n        if (!R.Integer({node}, {bits}, {signed}, Raw)) {fail}\n        {dest} = {cast}(Raw);"));
                return;
            }
        };
        self.lines.push(format!("        if (!{check}) {fail}"));
    }

    fn collection(&mut self, stem: &str) {
        self.lines.push(format!(r#"class {stem}Sink : RowSink {{
    {stem}Table@ Table;
    string Name;

    bool Accept(Node@ X, Reader@ R, uint Index) {{
        string Path = Name + "[" + Index + "]";
        {stem}Row Row;
        if (!Decode(X, Row, R, Path)) return false;
        string Problem = Table.Insert(Row);
        return Problem == "" || R.Fail(Path, Problem);
    }}
}}

bool Load(const string &in Path, {stem}Table@ V, Reader@ R, const string &in P) {{
    {stem}Sink Sink;
    @Sink.Table = V;
    Sink.Name = P;
    Node@ N = R.Open(Path, Sink);
    if (N is null) return false;
    Node@ Meta = N.Get("meta");
    if (Meta is null || Meta.Get("name") is null || Meta.Get("name").Text != P || N.Get("rows") is null)
        return R.Fail(P, "invalid table envelope");
    return true;
}}"#));
    }
}
