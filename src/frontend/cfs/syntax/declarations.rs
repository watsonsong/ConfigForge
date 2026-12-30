// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;

impl Parser<'_> {
    pub(super) fn declaration(&mut self, out: &mut Map) -> Result<()> {
        let mut props = self.docs();
        let at = self.token().at;
        if self.is("import") {
            if !props.is_empty() {
                return Err(self.fail("imports cannot have documentation"));
            }
            self.take();
            let path = self.quoted()?;
            self.expect(";")?;
            return self.append(out, "imports", path);
        }
        let poly = self.eat("polymorphic");
        if poly {
            if !self.is("collection") {
                return Err(self.fail("expected collection"));
            }
            props.push(("polymorphic".into(), at, boolean(at, true)));
        }
        let kind = self.name()?;
        let group = match kind.text {
            "defaults" | "project" | "assets" => {
                self.block(kind.text, &mut props)?;
                return self.put(out, kind.text, at, map(at, props));
            }
            "enum" => "enums",
            "struct" => "structs",
            "target" => "targets",
            "asset_kind" => "asset_kinds",
            "collection" | "object" | "table" => {
                if kind.text != "table" {
                    props.push(("kind".into(), kind.at, string(kind.at, kind.text)))
                }
                "tables"
            }
            _ => {
                return Err(error(
                    self.source,
                    kind.at,
                    format!("unknown CFS declaration {}", kind.text),
                    None,
                ));
            }
        };
        let name = self.name()?;
        if matches!(group, "enums" | "structs") && super::super::cfs_type_reserved(name.text) {
            return Err(error(self.source, name.at, "reserved CFS type name", None));
        }
        if group == "enums" {
            self.expect("{")?;
            while !self.eat("}") {
                let docs = self.docs();
                let item = self.name()?;
                self.named(&mut props, "values", item, map(item.at, docs))?;
                if !self.eat(",") {
                    self.expect("}")?;
                    break;
                }
            }
        } else {
            self.block(group, &mut props)?
        }
        self.named(out, group, name, map(name.at, props))
    }

    fn docs(&mut self) -> Map {
        let at = self.token().at;
        let mut lines = vec![];
        while let Some(line) = self.token().text.strip_prefix("///") {
            lines.push(line.trim());
            self.take();
        }
        if lines.is_empty() {
            vec![]
        } else {
            vec![("desc".into(), at, string(at, lines.join("\n")))]
        }
    }

    fn block(&mut self, kind: &str, out: &mut Map) -> Result<()> {
        self.expect("{")?;
        while !self.eat("}") {
            let mut props = self.docs();
            let t = self.token();
            if self.next_is("=") && props.is_empty() {
                let key = self.property()?;
                self.expect("=")?;
                let value = self.value()?;
                self.expect(";")?;
                self.put(out, &key, t.at, value)?;
                continue;
            }
            if matches!(kind, "tables" | "structs" | "fragments")
                && (self.next_is(":") || self.is("@"))
            {
                let start = self.i;
                if let Err(e) = self.field(out, props) {
                    self.diagnostics.extend(e.diagnostics());
                    self.recover_field(start);
                }
                continue;
            }
            match (kind, t.text) {
                ("defaults", "xlsx" | "csv") if props.is_empty() => {
                    self.take();
                    self.expect("(")?;
                    let mut options = self.options(")")?;
                    self.put(&mut options, "provider", t.at, string(t.at, t.text))?;
                    self.expect(";")?;
                    self.put(out, "source", t.at, map(t.at, options))?;
                }
                ("targets", "export") => {
                    self.take();
                    let ty = self.name()?;
                    self.put(&mut props, "type", ty.at, string(ty.at, ty.text))?;
                    self.block("export", &mut props)?;
                    self.append(out, "exports", map(t.at, props))?;
                }
                ("tables", "source" | "override_source") if props.is_empty() => {
                    self.take();
                    let provider = self.name()?;
                    self.expect("(")?;
                    let path = self.quoted()?;
                    props.push((
                        "provider".into(),
                        provider.at,
                        string(provider.at, provider.text),
                    ));
                    props.push(("path".into(), path.at, path));
                    if self.eat(",") {
                        let sheet = self.quoted()?;
                        props.push(("sheet".into(), sheet.at, sheet));
                    }
                    self.expect(")")?;
                    if self.eat("with") {
                        self.expect("[")?;
                        props.push(("fragments".into(), t.at, list(t.at, self.values("]")?)));
                    }
                    self.expect(";")?;
                    let key = if t.text == "source" {
                        "sources"
                    } else {
                        "override_sources"
                    };
                    self.append(out, key, map(t.at, props))?;
                }
                ("tables", "fragment") => {
                    self.take();
                    let name = self.name()?;
                    if self.eat(":") {
                        let ty = self.field_type()?;
                        props.push(("type".into(), ty.at, ty));
                        self.expect(";")?;
                    } else {
                        self.block("fragments", &mut props)?
                    }
                    self.named(out, "fragments", name, map(name.at, props))?;
                }
                ("tables", "primary" | "unique" | "index") => {
                    let primary = self.eat("primary");
                    let unique = self.eat("unique");
                    self.expect("index")?;
                    let name = self.name()?;
                    if primary {
                        self.put(out, "primary_index", name.at, string(name.at, name.text))?;
                        props.push(("primary".into(), t.at, boolean(t.at, true)));
                    }
                    if unique {
                        props.push(("unique".into(), t.at, boolean(t.at, true)))
                    }
                    if self.eat("(") {
                        props.push(("fields".into(), name.at, list(name.at, self.values(")")?)));
                    }
                    if self.is("{") {
                        self.block("index", &mut props)?
                    } else {
                        self.expect(";")?
                    }
                    self.named(out, "indexes", name, map(name.at, props))?;
                }
                ("tables", "rules") if props.is_empty() => {
                    self.take();
                    let rules = self.rules()?;
                    self.put(out, "rules", t.at, list(t.at, rules))?;
                }
                ("tables", "validate") if props.is_empty() => {
                    self.take();
                    let validator = self.validator()?;
                    self.append(out, "validators", validator)?;
                    self.expect(";")?;
                }
                _ => {
                    return Err(self.fail(format!("expected {kind} member or property assignment")));
                }
            }
        }
        Ok(())
    }

    // Delimiters are balanced by the strict lexer. Re-scan from the field
    // start so semicolons inside a malformed option cannot end the field.
    fn recover_field(&mut self, start: usize) {
        self.i = start;
        let mut depth = 0usize;
        while !self.is("") {
            match self.token().text {
                "}" if depth == 0 => break,
                ";" if depth == 0 => {
                    self.take();
                    break;
                }
                "{" | "[" | "(" => depth += 1,
                "}" | "]" | ")" => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.take();
        }
    }

    fn field(&mut self, out: &mut Map, mut props: Map) -> Result<()> {
        self.annotations(&mut props)?;
        let name = self.name()?;
        self.expect(":")?;
        let ty = self.field_type()?;
        self.put(&mut props, "type", ty.at, ty)?;
        if self.is("@") {
            return Err(self.fail("move annotations before the field name"));
        }
        if self.eat("=") {
            let value = self.value()?;
            self.put(&mut props, "default", value.at, value)?;
        }
        self.expect(";")?;
        self.named(out, "fields", name, map(name.at, props))
    }

    fn field_type(&mut self) -> Result<Node> {
        let name = self.name()?;
        let list = name.text == "list";
        let element = if list {
            self.expect("<")?;
            if self.is("list") {
                return Err(self.fail("nested CFS lists are not supported"));
            }
            self.name()?
        } else {
            name
        };
        let short = super::super::cfs_scalar(element.text);
        if short != element.text {
            return Err(error(
                self.source,
                element.at,
                format!("use {short} instead of {} in CFS", element.text),
                None,
            ));
        }
        if self.is("[") {
            return Err(self.fail(format!("use list<{short}> instead of {short}[] in CFS")));
        }
        if self.is("<") {
            return Err(self.fail("only list<T> accepts a type argument in CFS"));
        }
        let scalar = super::super::model_scalar(short);
        // The semantic reference points to the element, even across a line break.
        if list {
            self.expect(">")?;
            Ok(string(element.at, format!("{scalar}[]")))
        } else {
            Ok(string(element.at, scalar))
        }
    }

    pub(super) fn validator(&mut self) -> Result<Node> {
        let name = self.name()?;
        self.expect("(")?;
        let mut props = self.options(")")?;
        self.put(&mut props, "kind", name.at, string(name.at, name.text))?;
        Ok(map(name.at, props))
    }

    fn annotations(&mut self, props: &mut Map) -> Result<()> {
        while self.eat("@") {
            let key = self.name()?;
            self.expect("(")?;
            let value = match key.text {
                "validate" => {
                    let validator = self.validator()?;
                    self.expect(")")?;
                    // Keep each call at its original position between shorthand constraints.
                    props.push(("validators".into(), key.at, list(key.at, vec![validator])));
                    continue;
                }
                "range" | "export_any" => list(key.at, self.values(")")?),
                "length" => map(key.at, self.options(")")?),
                "ref" => {
                    let table = self.name()?;
                    let mut params = if self.eat(",") {
                        self.options(")")?
                    } else {
                        self.expect(")")?;
                        vec![]
                    };
                    self.put(&mut params, "table", table.at, string(table.at, table.text))?;
                    map(key.at, params)
                }
                _ => {
                    let value = self.value()?;
                    self.expect(")")?;
                    value
                }
            };
            self.put(props, key.text, key.at, value)?;
        }
        Ok(())
    }
}
