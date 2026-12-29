// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{SourceFile, error};
use crate::{ConfigValue as Value, Result};
use std::{collections::BTreeMap, str::Chars};
use yaml_rust2::{
    parser::{Event, Parser},
    scanner::{Marker, TScalarStyle},
};

pub(super) struct Node {
    pub at: Marker,
    pub data: Data,
}

pub(super) enum Data {
    Scalar(Value),
    List(Vec<Node>),
    Map(Vec<(String, Marker, Node)>),
}

pub(super) fn parse(source: &SourceFile<'_>) -> Result<Node> {
    let mut parser = Parser::new_from_str(source.text());
    let mut next = || {
        parser
            .next_token()
            .map_err(|e| error(source, *e.marker(), e.to_string(), None))
    };
    next()?;
    let (start, at) = next()?;
    if start != Event::DocumentStart {
        return Err(error(source, at, "expected YAML document", None));
    }
    let node = read(source, &mut parser, 0)?;
    for expected in [Event::DocumentEnd, Event::StreamEnd] {
        let (event, at) = token(source, &mut parser)?;
        if event != expected {
            return Err(error(source, at, "expected one YAML document", None));
        }
    }
    Ok(node)
}

fn token(source: &SourceFile<'_>, parser: &mut Parser<Chars<'_>>) -> Result<(Event, Marker)> {
    parser
        .next_token()
        .map_err(|e| error(source, *e.marker(), e.to_string(), None))
}

fn read(source: &SourceFile<'_>, parser: &mut Parser<Chars<'_>>, depth: usize) -> Result<Node> {
    let (event, at) = token(source, parser)?;
    if depth > 64 {
        return Err(error(source, at, "YAML nesting exceeds 64", None));
    }
    let data = match event {
        Event::Scalar(s, style, 0, None) => Data::Scalar(if style == TScalarStyle::Plain {
            scalar(s).map_err(|msg| error(source, at, msg, None))?
        } else {
            Value::String(s)
        }),
        Event::MappingStart(0, None) => {
            let mut pairs = Vec::new();
            let mut seen = BTreeMap::new();
            loop {
                let (key, pos) = token(source, parser)?;
                if key == Event::MappingEnd {
                    break;
                }
                let Event::Scalar(key, _, 0, None) = key else {
                    return Err(error(source, pos, "expected untagged string key", None));
                };
                if key.is_empty() || key == "<<" {
                    return Err(error(
                        source,
                        pos,
                        "empty and merge keys are forbidden",
                        None,
                    ));
                }
                if let Some(first) = seen.insert(key.clone(), pos) {
                    return Err(error(
                        source,
                        pos,
                        format!("duplicate YAML key {key}"),
                        Some(first),
                    ));
                }
                pairs.push((key, pos, read(source, parser, depth + 1)?));
            }
            Data::Map(pairs)
        }
        Event::SequenceStart(0, None) => {
            let mut items = Vec::new();
            while parser
                .peek()
                .map_err(|e| error(source, *e.marker(), e.to_string(), None))?
                .0
                != Event::SequenceEnd
            {
                items.push(read(source, parser, depth + 1)?);
            }
            token(source, parser)?;
            Data::List(items)
        }
        _ => {
            return Err(error(
                source,
                at,
                "YAML tags, anchors and aliases are forbidden",
                None,
            ));
        }
    };
    Ok(Node { at, data })
}

fn scalar(s: String) -> std::result::Result<Value, &'static str> {
    let bytes = s.as_bytes();
    if bytes.len() >= 8
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5].is_ascii_digit()
        && bytes[6..8].contains(&b'-')
    {
        return Err("quote YAML dates and timestamps");
    }
    match s.to_ascii_lowercase().as_str() {
        "" | "null" | "~" => Err("YAML null is forbidden, omit the property or quote the string"),
        "true" => Ok(Value::Boolean(true)),
        "false" => Ok(Value::Boolean(false)),
        ".inf" | "+.inf" | "-.inf" | ".nan" => Err("non-finite YAML number"),
        _ if s
            .trim_start_matches(['-', '+'])
            .bytes()
            .all(|b| b.is_ascii_digit())
            && bytes.last().is_some_and(u8::is_ascii_digit) =>
        {
            s.parse()
                .map(Value::Integer)
                .map_err(|_| "invalid or overflowing YAML integer")
        }
        _ if let Ok(number) = s.parse::<f64>() => {
            if !number.is_finite() {
                return Err("non-finite YAML number");
            }
            Ok(Value::Float(number))
        }
        _ => Ok(Value::String(s)),
    }
}
