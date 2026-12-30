import { artifacts } from './catalog-examples.mjs';
import { commands as guides, drops as dropTable, dropCsv } from './cli-commands.mjs';
import { buildFlags, examples } from './cli-reference.mjs';
import { landingCfs, swordCsv, swordCommand } from './game-cases.mjs';
// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

import { references } from './references.mjs';
import { inventory, reference } from './reference.mjs';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Marked } from 'marked';

const root = fileURLToPath(new URL('../../', import.meta.url));
const binary = path.resolve(root, process.argv[2] ?? 'target/debug/config-forge' + (process.platform === 'win32' ? '.exe' : ''));
const markdown = new Marked({ gfm: true });
const tokens = (name, section = 'Design') => markdown.lexer(readFileSync(path.join(root, 'docs', section, name), 'utf8'));
const run = (args, cwd = root) => execFileSync(binary, args, { cwd, encoding: 'utf8' });

const cli = tokens('06-export-cli.md');
const documented = buildFlags.map(row=>row.flag);
const help = run(['--help']);
for (const {en,flag} of buildFlags)
  assert(help.replace(/\s+/g,' ').includes(en.replace(/\.$/,'')), 'Help differs for '+flag);
const actual = [...help.matchAll(/^[ \t]+(?:-\w, )?(--[\w-]+)/gm)]
  .map(match => match[1]).filter(option => !['--help', '--version'].includes(option));
assert.deepEqual(documented.sort(), actual.sort(), 'Design 06: build flags differ from --help');
const subcommands = new Set();
for (const block of cli.filter(token => token.type === 'code')) {
  for (const match of block.text.matchAll(/^(?:config-forge|cargo run --)[ \t]+([a-z][a-z0-9-]*)\b/gm)) {
    subcommands.add(match[1]);
  }
}
const expected = guides.map(c=>c.name).sort();
assert.deepEqual([...subcommands].sort(), expected, 'Design 06: unexpected or missing subcommand example');
for (const {name,about,flags,options} of guides) {
  const help = run([name,'--help']);
  assert(help.replace(/\s+/g,' ').includes(about),name+' description');
  const all = name==='validators' ? help+'\n'+run([name,'list','--help']) : help;
  const actual = [...new Set([...all.matchAll(/^[ \t]+(--[\w-]+)/gm)].map(m=>m[1]))];
  for (const {usage} of options) assert(all.includes(usage),name+' '+usage);
  assert.deepEqual(actual.sort(),[...flags].sort(),name+' flags differ from --help');
}

const build = tokens('10-build-module-detail-design.md', 'Implementation');
const generators = build.find(token => token.type === 'table' && token.header[0].text === '配置标识');
assert(generators, 'Implementation 10: missing generator index');
const ids = generators.rows.map(row => row[0].tokens.find(token => token.type === 'codespan').text);
const schema = JSON.parse(run(['schema', 'project']));
assert.deepEqual(ids.sort(), schema.definitions.export.properties.type.enum.slice().sort(),
  'Implementation 10: generator identifiers differ from project schema');

assert.deepEqual(references(binary), JSON.parse(readFileSync(new URL('references.json', import.meta.url))),
  'Stale client references. Run node tools/docs/references.mjs');
const rules = run(['validators','list']).trim().split(/\r?\n/).map(line => line.split(/\s+/)[0]);
assert.deepEqual([...inventory.rules].sort(), rules.sort(), 'Missing public validator');
const published = readFileSync(path.join(root,'docs/Manual/html/index.html'),'utf8');
// Table sources follow the project schema. Translation validators also use
// "source" for a language code, so check file declarations specifically.
if (!schema.definitions.table.properties.source) {
  const fileSource = /^\s*source\s*=\s*(?:"[^"]+\.(?:csv|xlsx)"|\{[^}]*\bpath\s*=)/im;
  for (const [name, section] of [['03-configuration.md','Design'], ['04-meta-model.md','Design'],
    ['editing.md','Manual'], ['first-project.md','Manual'], ['13-engine-mappings.md','Design']]) {
    for (const token of tokens(name,section).filter(t => t.type === 'code' && t.lang === 'toml'))
      assert(!fileSource.test(token.text), name + ': use sources for table files');
  }
}
const options = [...actual, ...expected, ...rules, ...ids];
for (const key of options) assert(published.includes(key), 'Missing from published manual: ' + key);
const coverage = {buildOptions:actual, subcommands:expected, validators:rules, exportIdentifiers:ids,
  schemaKeys:Object.entries(inventory.blocks).flatMap(([name, fields]) => fields.map(key => name + '.' + key))};
for (const en of [false,true]) {
  const params = reference(en);
  for (const [name, fields] of Object.entries(inventory.blocks)) {
    const section = params.split('## ' + name + '\n')[1]?.split('\n## ')[0];
    for (const field of fields) assert(section?.includes('`' + field + '` |'), name + '.' + field);
  }
}
mkdirSync(path.join(root,'target'), {recursive:true});
writeFileSync(path.join(root,'target/documentation-coverage.json'), JSON.stringify(coverage,null,2)+'\n');
console.log('Public reference inventory',Object.fromEntries(Object.entries(coverage).map(([k,v])=>[k,v.length])));

const manual = tokens('first-project.md', 'Manual');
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
  const landing = path.join(temp,'sword');
  mkdirSync(landing);
  writeFileSync(path.join(landing,'ConfigForge.cfs'), landingCfs);
  const args = swordCommand.split(' ').slice(1);
  for (const attack of [15,150,15]) {
    writeFileSync(path.join(landing,'items.csv'), swordCsv.replace(',15', ',' + attack) + '\n');
    if (attack === 150) {
      assert.throws(() => execFileSync(binary,args,{cwd:temp,stdio:'pipe'}),
        e => e.status === 1 && /CF_VALIDATION_RANGE_VIOLATION.*attack/.test(e.stderr.toString()));
    } else {
      run(args,temp);
      const data = JSON.parse(readFileSync(path.join(landing,'out/items.json'),'utf8'));
      assert.deepEqual(data.rows,[{id:'1001',name:'Iron Sword',attack:'15'}]);
    }
  }
  for (const [flag,argv] of examples) {
    const result = spawnSync(binary,argv,{cwd:temp,encoding:'utf8'});
    assert.equal(result.status,0,flag+' '+result.stderr);
    if (flag==='--diagnostic-format') assert.equal(JSON.parse(result.stderr).status,'success');
  }
  const standard = path.join(temp, 'standard');
  cpSync(path.join(root, 'tests/fixtures/standard_project'), standard, {
    recursive: true, filter: file => !['out','harness'].includes(path.basename(file))
  });
  // Run the exact argument arrays rendered in both languages. Keep shell
  // redirection inside the disposable fixture and never execute Markdown.
  const execute = ({args,file}) => {
    const output = run(args,temp);
    if (file) writeFileSync(path.join(temp,file),output);
    return output;
  };
  const results = new Map(guides.map(({name,examples})=>[name,examples.map(execute)]));
  assert.match(results.get('doctor')[0], /\[PASS\]/);
  assert.match(results.get('refs')[0], /4 incoming references[^]*quests.csv:3/);
  assert.equal(JSON.parse(results.get('snapshot')[0]).tables.items.rows[0].values.attack,'15');
  assert.equal(JSON.parse(results.get('diff').at(-1)).changed,false);
  assert.deepEqual(JSON.parse(results.get('impact').at(-1)).impact.references,[]);
  assert.match(results.get('validators')[0],/^range\b/m);
  assert.match(results.get('validators')[1],/^range \(field\)/);
  assert.deepEqual(JSON.parse(results.get('schema')[0]),schema);
  assert.deepEqual(JSON.parse(results.get('lsp')[0]).diagnostics,[]);
  const steps = key => guides.find(c=>c.name===key).examples;
  const [before,current,compare] = steps('diff');
  execute(before);
  writeFileSync(path.join(landing,'items.csv'), swordCsv.replace(',15',',16')+'\n');
  execute(current);
  const delta = JSON.parse(execute(compare));
  assert(delta.changed && JSON.stringify(delta.changes).includes('attack'));
  const gate = spawnSync(binary,[...compare.args,'--fail-on-change'],{cwd:temp,encoding:'utf8'});
  assert.equal(gate.status,1);
  assert.deepEqual(JSON.parse(gate.stdout),delta);
  writeFileSync(path.join(landing,'items.csv'),swordCsv+'\n');
  writeFileSync(path.join(landing,'ConfigForge.cfs'),landingCfs+'\n'+dropTable);
  writeFileSync(path.join(landing,'drops.csv'),dropCsv);
  const incoming = JSON.parse(steps('impact').map(execute).at(-1)).impact.references;
  assert.equal(incoming.length,1);
  assert.equal(incoming[0].record.table,'drops');
  assert.equal(incoming[0].source.row,2);
  const blocks = tokens('dsl.md','Manual').filter(t => t.type === 'code' && t.lang === 'cfs');
  const snippet = prefix => blocks.find(t => t.text.startsWith(prefix)).text;
  const dropsProject = landingCfs.replace(/defaults \{[^}]+\}/,snippet('defaults'))
    .replace(/target client[^]*?\n\}/,snippet('target client')) +
    '\n' + snippet('enum Rarity') + '\n' + snippet('collection drops');
  writeFileSync(path.join(landing,'ConfigForge.cfs'),dropsProject);
  writeFileSync(path.join(landing,'drops.csv'),dropCsv);
  run(args,temp);
  assert.equal(JSON.parse(readFileSync(path.join(landing,'out/client/drops.json'),'utf8')).rows[0].item_id,'1001');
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
  // Exercise the public walkthroughs on a clean copy, never on a developer's exports.
  const build = ['--project','ConfigForge.toml','--target','client'];
  run([...build,'--report','html','--report-output','client-report.html'], standard);
  assert.ok(readFileSync(path.join(standard,'client-report.html'),'utf8').length);
  assert.deepEqual([...artifacts.keys()].sort(),[...inventory.generatorNames].sort());
  for (const [id,artifact] of artifacts)
    assert(readFileSync(path.join(standard,artifact.path)).length, id+' missing '+artifact.path);
  const rows = name => JSON.parse(readFileSync(path.join(standard,'out/client_data/json',name+'.json'),'utf8')).rows;
  const level = job => Math.max(...rows('class_levels').filter(r => +r.class_id === job && +r.min_exp <= 350).map(r => +r.level));
  const drops = (pool, n) => rows('loot_pools').filter(r => +r.pool_id === pool && +r.min_player_level <= n && n <= +r.max_player_level).length;
  assert.deepEqual([level(1),level(2),drops(100,20),drops(100,23),drops(200,23)], [3,2,3,0,2]);
  function changeCell(file, keys, field, replacement) {
    const csvPath = path.join(standard,'data',file+'.csv');
    const lines = readFileSync(csvPath,'utf8').split(/\r?\n/);
    const header = lines[0].split(',');
    const column = header.indexOf(field);
    assert(column >= 0);
    const matches = lines.filter(line => Object.entries(keys).every(([key, value]) =>
      line.split(',')[header.indexOf(key)] === String(value)));
    assert.equal(matches.length, 1);
    const cells = matches[0].split(',');
    cells[column] = replacement;
    lines[lines.indexOf(matches[0])] = cells.join(',');
    writeFileSync(csvPath, lines.join('\n'));
  }
  changeCell('class_levels', {class_id:2, level:3}, 'min_exp', 350);
  changeCell('loot_pools', {pool_id:100, entry_id:1}, 'max_player_level', 23);
  run(build, standard);
  assert.deepEqual([level(2),drops(100,23),drops(100,24)], [3,1,0]);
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
