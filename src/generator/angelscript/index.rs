// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn supported(index: &CodeIndex) -> bool {
    !index.inverted
        && index.interval.is_none()
        && index.distinct_by.is_empty()
        && (index.unique || index.order_by.is_empty())
}

fn presence(fields: &[CodeField]) -> Vec<String> {
    fields
        .iter()
        .filter(|f| !f.required)
        .map(|f| format!("Row.Has{}", pascal_case(&f.name)))
        .collect()
}

fn guard(index: &CodeIndex) -> String {
    let checks = presence(&index.fields);
    if checks.is_empty() {
        "true".into()
    } else {
        checks.join(" && ")
    }
}

impl Source {
    pub(super) fn indexed_table(&mut self, t: &CodeTable, row: &str) -> Result<()> {
        let ns = format!("CF{}Json", self.options.type_name_prefix);
        self.lines.push(format!("    private array<{row}> Rows;"));
        self.lines.push(format!(
            "    array<{row}> GetRows() const {{ return Rows; }}"
        ));
        let mut names = HashSet::new();
        let mut validate = Vec::new();
        let mut insert = Vec::new();
        for index in t.indexes.iter().filter(|i| supported(i)) {
            let name = pascal_case(&index.name);
            reserve(&mut names, &name)?;
            if index.fields.is_empty() {
                return Err(invalid(&name));
            }
            let mut args = Vec::new();
            let mut hash = String::from("2166136261");
            let mut checks = Vec::new();
            let mut values = Vec::new();
            for (i, f) in index.fields.iter().enumerate() {
                args.push(format!("{} Key{i}", self.ty(&f.code_type)));
                values.push(format!("Row.{}", pascal_case(&f.name)));
                let part = match f.code_type {
                    CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => {
                        format!("Key{i}")
                    }
                    CodeTypeRef::Bool => format!("uint64(Key{i} ? 1 : 0)"),
                    _ => format!("uint64(Key{i})"),
                };
                hash = format!("{ns}::Mix({hash}, {part})");
                checks.push(format!("Rows[R].{} == Key{i}", pascal_case(&f.name)));
            }
            let args = args.join(", ");
            let keys = (0..values.len())
                .map(|i| format!("Key{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            let candidate = if index.unique {
                "Value".into()
            } else {
                format!("Groups{name}[Value][0]")
            };
            let checks = checks.join(" && ");
            let values = values.join(", ");
            self.lines.push(format!(
                r#"    private {ns}::Positions Index{name};
    private uint Hash{name}({args}) const {{ return {hash}; }}
    private int Find{name}(uint H, {args}) const {{
        uint Link = Index{name}.First(H);
        while (Link != 0) {{
            uint I = Link - 1;
            if (Index{name}.Hashes[I] == H) {{
                uint Value = Index{name}.Values[I];
                uint R = {candidate};
                if ({checks}) return int(Value);
            }}
            Link = Index{name}.Next[I];
        }}
        return -1;
    }}"#
            ));
            validate.push(format!("        bool Use{name} = {};\n        uint K{name};\n        if (Use{name}) K{name} = Hash{name}({values});",guard(index)));
            if index.unique {
                validate.push(format!("        if (Use{name} && Find{name}(K{name}, {values}) >= 0) return \"duplicate {}\";",index.name));
                insert.push(format!(
                    "        if (Use{name}) Index{name}.Append(K{name}, Position);"
                ));
                self.lines.push(format!(
                    r#"    bool TryGet{name}({args}, {row}&out Item) const {{
        int I = Find{name}(Hash{name}({keys}), {keys});
        if (I < 0) {{ Item = {row}(); return false; }}
        Item = Rows[uint(I)];
        return true;
    }}"#
                ));
            } else {
                insert.push(format!(
                    r#"        if (Use{name}) {{
            int Bucket = Find{name}(K{name}, {values});
            if (Bucket < 0) {{
                Bucket = int(Groups{name}.length());
                if ((Bucket & (Bucket - 1)) == 0) Groups{name}.reserve(uint(Bucket) * 2 + 1);
                Groups{name}.resize(uint(Bucket) + 1);
                Index{name}.Append(K{name}, uint(Bucket));
            }}
            array<uint>@ Group = Groups{name}[uint(Bucket)];
            uint Count = Group.length();
            if ((Count & (Count - 1)) == 0) Group.reserve(Count * 2 + 1);
            Group.insertLast(uint(Position));
        }}"#
                ));
                self.lines.push(format!(
                    r#"    private array<array<uint>> Groups{name};
    array<{row}> Get{name}({args}) const {{
        array<{row}> Items;
        int Bucket = Find{name}(Hash{name}({keys}), {keys});
        if (Bucket >= 0) {{
            const array<uint>@ Positions = Groups{name}[uint(Bucket)];
            Items.reserve(Positions.length());
            for (uint I = 0; I < Positions.length(); ++I) Items.insertLast(Rows[Positions[I]]);
        }}
        return Items;
    }}"#
                ));
            }
        }
        // Check every unique key before updating any index.
        self.lines.push(format!(
            "    string Insert(const {row} &in Row) {{\n        uint Position = Rows.length();"
        ));
        self.lines.extend(validate);
        self.lines.extend(insert);
        self.lines
            .push("        if ((Position & (Position - 1)) == 0) Rows.reserve(uint(Position) * 2 + 1);\n        Rows.insertLast(Row);\n        return \"\";\n    }\n}".into());
        Ok(())
    }

    pub(super) fn relations(
        &mut self,
        model: &CodeModel,
        seen: &mut HashSet<String>,
    ) -> Result<()> {
        let prefix = &self.options.type_name_prefix;
        for table in &model.tables {
            let source = pascal_case(&table.name);
            let suffix = if table.kind == CodeTableKind::Collection {
                "Row"
            } else {
                "Object"
            };
            for fk in &table.foreign_keys {
                let target = pascal_case(&fk.target_table);
                let method = format!(
                    "TryResolve{source}{}",
                    pascal_case(fk.linked_field.as_ref().map_or(&fk.name, |l| &l.name))
                );
                reserve(seen, &method)?;
                let row = format!("F{prefix}{target}Row");
                let lookup = format!("this.{target}.TryGet{}", pascal_case(&fk.target_index));
                let list = fk
                    .fields
                    .iter()
                    .any(|f| matches!(f.code_type, CodeTypeRef::List(_)));
                let output = if list {
                    format!("array<{row}>")
                } else {
                    row.clone()
                };
                self.lines.push(format!("    bool {method}(const F{prefix}{source}{suffix} &in Row, {output}&out Item) const {{\n        Item = {output}();"));
                let present = presence(&fk.fields);
                if !present.is_empty() {
                    self.lines.push(format!(
                        "        if (!({})) return false;",
                        present.join(" && ")
                    ));
                }
                let args = fk
                    .fields
                    .iter()
                    .map(|f| format!("Row.{}", pascal_case(&f.name)))
                    .collect::<Vec<_>>()
                    .join(", ");
                if list {
                    if fk.fields.len() != 1 {
                        return Err(invalid(&fk.name));
                    }
                    self.lines.push(format!(
                        r#"        array<{row}> Result;
        for (uint I = 0; I < {args}.length(); ++I) {{
            {row} Value;
            if (!{lookup}({args}[I], Value)) return false;
            Result.insertLast(Value);
        }}
        Item = Result;
        return true;
    }}"#
                    ));
                } else {
                    self.lines
                        .push(format!("        return {lookup}({args}, Item);\n    }}"));
                }
            }
        }
        Ok(())
    }
}
