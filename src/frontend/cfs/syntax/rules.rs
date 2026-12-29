// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;

impl Parser<'_> {
    pub(super) fn rules(&mut self) -> Result<Vec<Node>> {
        self.expect("{")?;
        let mut rules = vec![];
        while !self.eat("}") {
            let rule = if self.eat("validate") {
                self.validator()?
            } else {
                self.rule()?
            };
            self.expect(";")?;
            rules.push(rule);
        }
        Ok(rules)
    }

    // Only shapes representable by existing validators are accepted.
    fn rule(&mut self) -> Result<Node> {
        let at = self.token().at;
        let first = self.path()?;
        let op = self.token();
        if self.eat("requires") || self.eat("excludes") {
            let mut fields = vec![self.path()?];
            while self.eat(",") {
                fields.push(self.path()?)
            }
            return Ok(map(
                at,
                vec![
                    ("fragment".into(), at, first),
                    (op.text.into(), op.at, list(op.at, fields)),
                ],
            ));
        }
        if matches!(op.text, "==" | "!=" | "<" | "<=" | ">" | ">=") {
            self.take();
            let right = self.path()?;
            return Ok(map(
                at,
                vec![(
                    "compare".into(),
                    at,
                    list(at, vec![first, string(op.at, op.text), right]),
                )],
            ));
        }
        if !matches!(op.text, "*" | "+") {
            return Err(self.fail("expected relation, comparison or bounded arithmetic"));
        }
        let product = self.is("*");
        let mut fields = vec![first];
        while self.eat(op.text) {
            fields.push(self.path()?)
        }
        let key = if product { "product" } else { "sum" };
        let mut props = vec![(key.into(), at, list(at, fields))];
        if product && self.eat("+") {
            let add = self.path()?;
            props.push(("add".into(), add.at, add));
        }
        let bound = if self.eat("<=") {
            "max"
        } else if self.eat(">=") {
            "min"
        } else {
            return Err(self.fail("arithmetic requires <= or >= and an integer bound"));
        };
        let value = self.value()?;
        if !matches!(value.data, Data::Scalar(Value::Integer(_))) {
            return Err(error(self.source, value.at, "expected integer bound", None));
        }
        props.push((bound.into(), value.at, value));
        Ok(map(at, props))
    }
}
