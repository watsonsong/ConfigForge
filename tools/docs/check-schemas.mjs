// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { posix } from "node:path";
import Ajv from "ajv";
import { parse } from "smol-toml";

const read = path => readFileSync(new URL("../../" + path, import.meta.url), "utf8");
const ajv = new Ajv({ strictTypes: false });
const load = kind => ajv.compile(JSON.parse(read(`schemas/configforge-${kind}.schema.json`)));
const project = load("project");
const meta = load("meta");
const validator = load("validator");
function check(validate, input, name) {
    if (!validate(input)) {
        assert.fail(name + " " + ajv.errorsText(validate.errors));
    }
}

// Validate imported fragments as written, before ConfigForge merges them.
const fixture = "tests/fixtures/standard_project/";
const used = new Set();
function visit(value) {
    if (!value || typeof value !== "object") return;
    for (const rule of value.validators ?? []) used.add(rule.kind);
    for (const child of Object.values(value)) visit(child);
}
for (const name of ["ConfigForge.toml", "Validators.toml"]) {
    const seen = new Set();
    function loadFragment(path) {
        if (seen.has(path)) return;
        seen.add(path);
        const fragment = parse(read(fixture + path));
        check(project, fragment, path);
        if (path !== name && !fragment.assets && !fragment.targets && !fragment.project) {
            check(meta, fragment, path);
        }
        if (name === "Validators.toml") visit(fragment);
        for (const child of fragment.imports ?? []) {
            loadFragment(posix.join(posix.dirname(path), child));
        }
    }
    loadFragment(name);
}
check(project, parse(read("tests/fixtures/xlsx/ConfigForge.toml")), "xlsx");
const documented = new Set();
for (const [kind, rule] of Object.entries(validator.schema.definitions)) {
    if (!rule.examples) continue;
    documented.add(kind);
    for (const example of rule.examples) {
        check(validator, example, kind);
        assert.equal(validator({ ...example, unexpected_option: true }), false, kind);
    }
}
assert.deepEqual(used, documented, "Showcase must exercise the full validator catalog");

const range = { kind: "range", min: 1 };
const condition = { kind: "required_when", field: "price", when: { all: [{ field: "id", equals: 7 }] } };
check(validator, condition, "nested condition");
for (const invalid of [
    { kind: "unknown" }, { kind: "range" }, { ...range, min: "one" },
    { kind: "list_length", max: -1 }, { kind: "sum", field: "price", equals: 2, max: 3 },
    { kind: "string_length", exact: 4, min: 2 }, { kind: "continuous", field: "level", step: 0 },
    { kind: "no_overlap", start: "lo", end: "hi", bounds: "bad" },
    { kind: "interval_coverage", mode: "datetime", start: "lo", end: "hi", min: 0, max: 1 },
    { kind: "placeholder", source: "zh", translations: [] },
    { kind: "reachable", relations: ["parent"] }, { ...condition, when: { any: [] } },
    { ...condition, when: { field: "id", equals: 7, not_empty: true } },
]) assert.equal(validator(invalid), false, JSON.stringify(invalid));
for (const table of [
    { name: "items", validators: [range] },
    { name: "items", fields: [{ name: "price", type: "int", validators: [condition] }] },
    { name: "items", fields: [{ name: "price", type: "int", requird: true }] },
    { name: "items", source: "a.csv", sources: [{ path: "b.csv" }] },
]) assert.equal(project({ tables: [table] }), false, JSON.stringify(table));
assert.equal(meta({ targets: [] }), false);
assert.equal(project({ targets: [{ name: "x", exports: [{ type: "bad", output: "out" }] }] }), false);
console.log(`Validated 3 schemas, all ${used.size} validator examples, project fixtures and negative cases`);
