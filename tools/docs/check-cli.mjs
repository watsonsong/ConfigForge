// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Marked } from 'marked';

const root = fileURLToPath(new URL('../../', import.meta.url));
const binary = path.resolve(root, process.argv[2] ?? 'target/debug/config-forge' + (process.platform === 'win32' ? '.exe' : ''));
const markdown = new Marked({ gfm: true });
const tokens = (name, section = 'Design') => markdown.lexer(readFileSync(path.join(root, 'Documentation', section, name), 'utf8'));
const run = (args, cwd = root) => execFileSync(binary, args, { cwd, encoding: 'utf8' });

const cli = tokens('06-export-cli.md');
const table = cli.find(token => token.type === 'table' && token.rows.some(row => row[0].text.includes('--all-targets')));
assert(table, 'Design 06: missing build option table');
const documented = table.rows.map(row => row[0].text.match(/--[\w-]+/)?.[0]);
const actual = [...run(['--help']).matchAll(/^[ \t]+(?:-\w, )?(--[\w-]+)/gm)]
  .map(match => match[1]).filter(option => !['--help', '--version'].includes(option));
assert.deepEqual(documented.sort(), actual.sort(), 'Design 06: build flags differ from --help');
const subcommands = new Set();
for (const block of cli.filter(token => token.type === 'code')) {
  for (const match of block.text.matchAll(/^(?:config-forge|cargo run --)[ \t]+([a-z][a-z0-9-]*)\b/gm)) {
    subcommands.add(match[1]);
  }
}
const expected = ['diff', 'doctor', 'impact', 'lsp', 'refs', 'schema', 'snapshot', 'validators'];
assert.deepEqual([...subcommands].sort(), expected, 'Design 06: unexpected or missing subcommand example');
for (const command of expected) run([command, '--help']);

const build = tokens('10-build-module-detail-design.md', 'Implementation');
const generators = build.find(token => token.type === 'table' && token.header[0].text === '配置标识');
assert(generators, 'Implementation 10: missing generator index');
const ids = generators.rows.flatMap(row => row.slice(0, 2).flatMap(cell =>
  cell.tokens.filter(token => token.type === 'codespan').map(token => token.text)));
const schema = JSON.parse(run(['schema', 'project']));
assert.deepEqual(ids.sort(), schema.definitions.export.properties.type.enum.slice().sort(),
  'Implementation 10: generator identifiers and aliases differ from project schema');

const manual = tokens('07-user-manual-and-qa.md');
const blocks = manual.filter(token => token.type === 'code');
const commands = blocks.flatMap(block => block.text.split('\n').map(line => line.trim().replace(/\s+/g, ' ')));
function example(prefix, args, cwd) {
  // Only execute the fixed argument list. Never pass Markdown to a shell.
  const line = [prefix, ...args].join(' ');
  assert(commands.includes(line), `Design 07: missing example: ${line}`);
  run(args, cwd);
}

const temp = mkdtempSync(path.join(tmpdir(), 'configforge-manual-'));
try {
  for (const name of ['Data/items.csv', 'Meta/items.toml', 'ConfigForge.toml']) {
    const index = manual.findIndex(token => token.type === 'paragraph' && token.text.includes('`' + name + '`'));
    const block = manual.slice(index + 1).find(token => token.type !== 'space');
    assert(index >= 0 && block?.type === 'code', `Design 07: expected code after ${name}`);
    const file = path.join(temp, name);
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, block.text + '\n');
  }
  mkdirSync(path.join(temp, 'assets/icons'), { recursive: true });
  writeFileSync(path.join(temp, 'assets/icons/iron_sword.png'), '');
  const target = ['--project', 'ConfigForge.toml', '--target', 'client_json_shipping'];
  example('config-forge', ['doctor', ...target, '--scope', 'export'], temp);
  example('config-forge', [...target, '--dry-run'], temp);
  const mappings = tokens('13-engine-mappings.md').filter(token => token.type === 'code');
  const inputs = lang => mappings.filter(token => token.lang === lang).map(token => token.text);
  const toml = inputs('toml');
  assert.equal(toml.length, 2, 'Design 13: expected project and Meta examples');
  const csv = inputs('csv');
  assert.equal(csv.length, 2, 'Design 13: expected theme and spawn point CSV examples');
  writeFileSync(path.join(temp, 'ConfigForge.toml'), toml.join('\n'));
  writeFileSync(path.join(temp, 'Data/ui_themes.csv'), csv[0] + '\n');
  writeFileSync(path.join(temp, 'Data/spawn_points.csv'), csv[1] + '\n');
  run(['--project', 'ConfigForge.toml', '--all-targets', '--dry-run'], temp);
} finally {
  rmSync(temp, { recursive: true, force: true });
}
example('cargo run --', ['--project', 'tests/fixtures/standard_project/Validators.toml', '--target', 'showcase', '--dry-run'], root);
console.log(`Checked build options, ${subcommands.size} subcommands, generator identifiers, manual and engine examples`);
