// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{
    SourceFile,
    domain::{Data, Marker, Node},
    error,
    lexer::{self, Token},
};
use crate::{ConfigForgeError, ConfigValue as Value, Result};

mod declarations;
mod rules;

type Map = Vec<(String, Marker, Node)>;

fn string(at: Marker, s: impl Into<String>) -> Node {
    Node {
        at,
        data: Data::Scalar(Value::String(s.into())),
    }
}
fn map(at: Marker, entries: Map) -> Node {
    Node {
        at,
        data: Data::Map(entries),
    }
}
fn list(at: Marker, items: Vec<Node>) -> Node {
    Node {
        at,
        data: Data::List(items),
    }
}
fn boolean(at: Marker, b: bool) -> Node {
    Node {
        at,
        data: Data::Scalar(Value::Boolean(b)),
    }
}

pub(in crate::frontend) fn parse(source: &SourceFile<'_>) -> Result<Node> {
    let mut p = Parser {
        source,
        tokens: lexer::lex(source)?,
        i: 0,
        diagnostics: Vec::new(),
    };
    let at = p.token().at;
    let mut entries = Vec::new();
    while !p.is("") {
        let start = p.i;
        if let Err(e) = p.declaration(&mut entries) {
            p.diagnostics.extend(e.diagnostics());
            // Resume after the complete top-level statement, never within a malformed body.
            p.i = start;
            let mut level = 0;
            while !p.is("") {
                let t = p.take();
                match t.text {
                    "{" => level += 1,
                    "}" => level -= 1,
                    _ => {}
                }
                if level == 0 && matches!(t.text, ";" | "}") {
                    break;
                }
            }
        }
    }
    if !p.diagnostics.is_empty() {
        return Err(ConfigForgeError::from_diagnostics(p.diagnostics));
    }
    Ok(map(at, entries))
}

struct Parser<'a> {
    source: &'a SourceFile<'a>,
    tokens: Vec<Token<'a>>,
    i: usize,
    diagnostics: Vec<crate::Diagnostic>,
}

impl<'a> Parser<'a> {
    fn token(&self) -> Token<'a> {
        self.tokens[self.i]
    }
    fn is(&self, s: &str) -> bool {
        self.token().text == s
    }
    fn next_is(&self, s: &str) -> bool {
        self.tokens.get(self.i + 1).is_some_and(|t| t.text == s)
    }
    fn take(&mut self) -> Token<'a> {
        let t = self.token();
        if !t.text.is_empty() {
            self.i += 1
        }
        t
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.is(s) {
            self.take();
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.fail(format!("expected '{s}'")))
        }
    }
    fn fail(&self, msg: impl AsRef<str>) -> ConfigForgeError {
        let t = self.token();
        error(
            self.source,
            t.at,
            format!("CFS: {}, found '{}'", msg.as_ref(), t.text),
            None,
        )
    }
    fn name(&mut self) -> Result<Token<'a>> {
        if !lexer::identifier(self.token().text) {
            return Err(self.fail("expected identifier"));
        }
        Ok(self.take())
    }
    fn path(&mut self) -> Result<Node> {
        let first = self.name()?;
        let mut s = first.text.to_owned();
        while self.eat(".") {
            s.push('.');
            s.push_str(self.name()?.text);
        }
        Ok(string(first.at, s))
    }
    fn quoted(&mut self) -> Result<Node> {
        if !self.token().text.starts_with('"') {
            return Err(self.fail("expected quoted string"));
        }
        let t = self.take();
        let text = self.decode(t.text, t.at)?;
        Ok(string(t.at, text))
    }
    fn decode(&self, text: &str, at: Marker) -> Result<String> {
        serde_json::from_str::<String>(text)
            .map_err(|e| error(self.source, at, e.to_string(), None))
    }
    fn value(&mut self) -> Result<Node> {
        let t = self.token();
        let at = t.at;
        if self.eat("[") {
            return Ok(list(at, self.values("]")?));
        }
        if self.eat("{") {
            return Ok(map(at, self.options("}")?));
        }
        if t.text.starts_with('"') {
            return self.quoted();
        }
        if self.eat("true") || self.eat("false") {
            return Ok(boolean(at, t.text == "true"));
        }
        if lexer::identifier(t.text) {
            return self.path();
        }
        let number = if t.text.contains(['.', 'e', 'E']) {
            t.text
                .parse::<f64>()
                .ok()
                .filter(|x| x.is_finite())
                .map(Value::Float)
        } else {
            t.text.parse::<i64>().ok().map(Value::Integer)
        };
        let Some(value) = number else {
            return Err(self.fail("expected value or valid number"));
        };
        self.take();
        Ok(Node {
            at,
            data: Data::Scalar(value),
        })
    }
    fn values(&mut self, end: &str) -> Result<Vec<Node>> {
        let mut items = Vec::new();
        while !self.eat(end) {
            items.push(self.value()?);
            if !self.eat(",") {
                self.expect(end)?;
                break;
            }
        }
        Ok(items)
    }
    fn property(&mut self) -> Result<std::borrow::Cow<'a, str>> {
        if self.token().text.starts_with('"') {
            let t = self.take();
            Ok(self.decode(t.text, t.at)?.into())
        } else {
            Ok(self.name()?.text.into())
        }
    }
    fn options(&mut self, end: &str) -> Result<Map> {
        let mut props = Map::new();
        while !self.eat(end) {
            let at = self.token().at;
            let name = self.property()?;
            if !self.eat(":") {
                self.expect("=")?
            }
            let v = self.value()?;
            self.put(&mut props, &name, at, v)?;
            if !self.eat(",") && !self.eat(";") {
                self.expect(end)?;
                break;
            }
        }
        Ok(props)
    }
    fn put(&self, entries: &mut Map, key: &str, at: Marker, value: Node) -> Result<()> {
        if let Some((_, first, _)) = entries.iter().find(|(k, ..)| k == key) {
            return Err(error(
                self.source,
                at,
                format!("duplicate CFS property {key}"),
                Some(*first),
            ));
        }
        entries.push((key.into(), at, value));
        Ok(())
    }
    fn group<'b>(&self, out: &'b mut Map, key: &str, at: Marker, init: Node) -> &'b mut Data {
        let index = out.iter().position(|(k, ..)| k == key).unwrap_or_else(|| {
            out.push((key.into(), at, init));
            out.len() - 1
        });
        &mut out[index].2.data
    }
    fn append(&self, out: &mut Map, key: &str, node: Node) -> Result<()> {
        let Data::List(items) = self.group(out, key, node.at, list(node.at, vec![])) else {
            return Err(self.fail(format!("expected list for {key}")));
        };
        items.push(node);
        Ok(())
    }
    fn named(&self, out: &mut Map, category: &str, name: Token<'_>, value: Node) -> Result<()> {
        let Data::Map(entries) = self.group(out, category, name.at, map(name.at, vec![])) else {
            return Err(self.fail("expected declaration map"));
        };
        self.put(entries, name.text, name.at, value)
    }
}
