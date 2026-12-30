// SPDX-License-Identifier: Apache-2.0
const assert = require('node:assert/strict');
const fs = require('node:fs');
const tm = require('vscode-textmate');
const onig = require('vscode-oniguruma');
const { languages: [language], grammars: [grammar], snippets: [templates] } = require('./package.json').contributes;

// Exercise device selection on single-volume CI with real fixture bytes.
async function checkVolumes() {
  const path = require('node:path');
  const { dirty } = require('./asset-windows.cjs');
  const doc = (file, isDirty = true) => ({ uri: { scheme: 'file', fsPath: file }, isDirty });
  const paths = ['/game/icons', '/art/Star.svg.meta'];
  const conflict = (...docs) => dirty(docs, ['/game', '/art'], paths, /\.(csv|xlsx)$/i);
  assert.equal(conflict(doc('/game/uses.csv')), '/game/uses.csv');
  assert.equal(conflict(doc('/art/Star.svg.meta')), '/art/Star.svg.meta');
  assert.equal(conflict(doc('/game/icons/a/b.svg')), '/game/icons/a/b.svg');
  assert.equal(conflict(doc('/other/uses.csv'), doc('/art/Star.svg'), doc('/game/data.xlsx', false)), undefined);
  const { match, baseline, reader } = require('./volume-assets.cjs');
  const dir = fs.realpathSync('../../tests/fixtures/editor_navigation/art');
  const file = path.join(dir, 'Star.svg'), from = path.join(dir, 'Old.svg');
  const size = fs.statSync(file).size;
  const prior = 'f:1:123:0:' + size + ':0';
  const items = [[from, prior]];
  const hashes = [[from, await reader()(file)]];
  async function find(device, parent, paths = []) {
    const pairs = new Map();
    await match({ roots: [dir], items, volume: { hashes, paths } }, new Map([[prior, from]]), pairs,
      name => name === dir ? 'd:' + parent + ':1:0' : 'f:' + device + ':2:0:' + fs.statSync(name).size + ':0');
    return pairs.get(from);
  }
  assert.equal(await find(2, 1), file);
  assert.equal(await find(1, 1), undefined);
  assert.equal(await find(2, 1, (await baseline([dir], [])).paths), undefined);
  await assert.rejects(find(2, 3), /Source volume unavailable/);
}

async function check() {
  await checkVolumes();
  await checkRenamePlan();
  assert(language.extensions.includes('.cfs'));
  assert.equal(grammar.language, language.id);
  assert.equal(templates.language, language.id);
  const config = require(language.configuration);
  assert.equal(config.comments.lineComment, '//');
  assert(new RegExp(config.indentationRules.increaseIndentPattern).test('struct Stats {'));
  assert(new RegExp(config.indentationRules.decreaseIndentPattern).test('}'));
  const snippets = Object.values(require(templates.path));
  for (const prefix of ['import', 'project', 'target', 'enum', 'struct', 'collection', 'source', 'range']) {
    assert(snippets.some(s => s.prefix === prefix && s.body.length), prefix);
  }

  await onig.loadWASM(fs.readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm')));
  const registry = new tm.Registry({
    onigLib: Promise.resolve(onig),
    loadGrammar: async () => require(grammar.path)
  });
  const syntax = await registry.loadGrammar(grammar.scopeName);
  const example = fs.readFileSync('../../tests/fixtures/editor_project/ConfigForge.cfs', 'utf8');
  const extra = ['// @ref(false)', 'struct 属性 {', 'ids: list<i64>;', 'hp: float = -1.2e+3;', 'flag: bool = true;',
    String.raw`text: string = "a\"//b";`, '"unfinished', 'enum Mode { Ready }'];
  // VS Code passes lines without terminators, regardless of checkout settings.
  for (const eol of ['\n', '\r\n']) {
    const scopes = new Map();
    let stack = tm.INITIAL;
    const source = example.replace(/\r?\n/g, eol);
    for (const line of [...source.split(/\r?\n/), ...extra]) {
      const result = syntax.tokenizeLine(line, stack);
      stack = result.ruleStack;
      for (const t of result.tokens) scopes.set(line.slice(t.startIndex, t.endIndex), t.scopes.at(-1));
    }
    for (const [token, scope] of Object.entries({
      import: 'keyword.control', items: 'entity.name.type', 属性: 'entity.name.type',
      Mode: "entity.name.type", u32: "support.type", list: "support.type", i64: "support.type", csv: 'support.function', '@range': 'entity.other.attribute-name',
      '/// Unique item identifier': 'comment.line.documentation', '// @ref(false)': 'comment.line.double-slash',
      '//b': 'string.quoted.double', true: 'constant.language.boolean', '-1.2e+3': 'constant.numeric'
    })) assert.equal(scopes.get(token), scope + '.cfs', token);
  }
  registry.dispose();
}
check();

const { cells, replacement } = require('./records.cjs');
const csv = 'id,art\r\n\r\n1,"內,部\n""test"""\r\n2,"icon.png"\r\n3,';
const mapped = cells(csv, new Set(['2,2', '3,2', '4,2']));
assert.equal(mapped.get('2,2').value, '內,部\n"test"');
const icon = mapped.get('3,2');
assert.equal(csv.slice(icon.start, icon.end), '"icon.png"');
assert.equal(replacement(icon, 'icon.png', 'Icon.png'), '"Icon.png"');
assert.equal(replacement(icon, 'wrong.png', 'Icon.png'), undefined);
assert.equal(replacement(icon, 'icon.png', '=formula'), undefined);
assert.equal(mapped.get('4,2').value, '');

const { bind, sheetText } = require('./bindings.cjs');
const makeRow = (table, values) => ({ table, cells: Object.entries(values).map(([field, value]) => ({ field, value })) });
const source = makeRow('use', { locale: 'zh', id: '1' });
const target = makeRow('text', { lang: 'zh', key: '1' });
const other = makeRow('text', { lang: 'en', key: '2' });
const otherTable = makeRow('unrelated', { lang: 'zh', key: '1' });
const second = makeRow('text', { lang: 'zh', key: '3' });
bind({ declarations: [] }, {
  rows: [source, target, other, otherTable, second],
  bindingPlan: { definitions: [0], direct: [0], switches: [] },
  relations: [{ table: 'use', fields: ['locale', 'id'], target: 'text', keys: ['lang', 'key'] }]
});
const [keyGroup] = source.cells[1].groups;
assert.deepEqual([...keyGroup.definitions], [target.cells[1]]);
assert.deepEqual([...keyGroup.uses], [source.cells[1]]);
assert.deepEqual([...source.cells[1].choices[0]()], ['1', '3']);
assert(!otherTable.cells[1].groups);
const sparse = [
  { field: 'second', value: '🌙\n\t', row: 7, column: 5 },
  { field: 'first', value: '42', row: 3, column: 1 }
];
const preview = sheetText(sparse);
assert.equal(preview, '3\t1 first=42\n7\t5 second=🌙\\n\\t\n');
assert.equal(preview.slice(sparse[0].start, sparse[0].end), '🌙\\n\\t');

const { suggestions } = require('./bindings.cjs');
const invalid = makeRow('use', { locale: 'zh', id: '9' });
bind({ declarations: [] }, {
  rows: [invalid, target, other, second],
  bindingPlan: { definitions: [0], direct: [0], switches: [] },
  relations: [{ table: 'use', fields: ['locale', 'id'], target: 'text', keys: ['lang', 'key'] }]
});
assert.deepEqual(suggestions(invalid.cells[1], 'CF_DATA_INVALID_FOREIGN_KEY'), ['1', '3']);
assert.deepEqual(suggestions(invalid.cells[1], 'CF_VALIDATION_FOREIGN_KEY'), ['1', '3']);
assert.deepEqual(suggestions(invalid.cells[1], 'CF_DATA_INVALID_TYPE'), []);
assert.deepEqual(suggestions({ type: 'State', value: 'Bsy', enumValues: ['Ready', 'Busy'] },
  'CF_DATA_INVALID_TYPE', 'Busy'), ['Busy', 'Ready']);
assert.deepEqual(suggestions({ kind: 'Icon', choices: [() => ['=cmd', 'foo\nx', 'Icon.svg']] },
  'CF_DATA_INVALID_ASSET_REF'), ['Icon.svg']);

const { elements, insertElement } = require('./elements.cjs');
const shapes = {
  tables: { source: { data: { scalar: 'Part', struct: 'Part', list: true },
    ids: { scalar: 'uint64', list: true }, modes: { scalar: 'Mode', list: true, type: 'Mode' } } },
  structs: { Part: {
    kind: { scalar: 'int', default: '1' }, id: { scalar: 'uint64' },
    state: { scalar: 'Mode', type: 'Mode' }, art: { scalar: 'asset', kind: 'Icon' }
  } }
};
const parse = (field, value, extra) => elements({ start: 0, field, value, ...extra }, 'source', shapes);
const nested = '[{"kind":1,"id":7,"state":"B\\u0075sy","art":"🌟.svg"},\n' +
  '{"kind":2,"id":7},{"kind":3,"id":7},{"id":7}]';
const encoded = '"' + nested.replaceAll('"', '""') + '"';
const parts = parse('data', nested, { quoted: true });
const stateCell = parts.find(c => c.type === 'Mode');
assert.equal(stateCell.value, 'Busy');
assert.equal(encoded.slice(stateCell.start, stateCell.end), 'B\\u0075sy');
const iconCell = parts.find(c => c.kind === 'Icon');
assert.equal(encoded.slice(iconCell.start, iconCell.end), '🌟.svg');
const escaped = insertElement(iconCell, 'a,"雪".svg');
const edited = encoded.slice(0, iconCell.start) + escaped + encoded.slice(iconCell.end);
assert.equal(JSON.parse(cells(edited, new Set(['1,1'])).get('1,1').value)[0].art, 'a,"雪".svg');
const projected = parse('data', nested, { sheet: 'Rows' });
const last = projected.at(-1);
assert.equal(nested.replaceAll('\n', '\\n').slice(last.start, last.end), '7');
const relations = ['a', 'b'].map((target, i) => ({ struct: 'Part', fields: ['id'],
  target, keys: ['id'], when: { field: 'kind', value: String(i + 1) } }));
const expanded = [...parse('data[1].kind', '2'), ...parse('data[1].id', '7')];
const otherKey = makeRow('b', { id: '7' });
const firstKey = makeRow('a', { id: '7' });
bind({ shapes, declarations: [] }, { relations, assets: {},
  bindingPlan: { definitions: [0, 1], direct: [],
    switches: [{ owner: { struct: 'Part' }, field: 'kind', default: '1', cases: { '1': [0], '2': [1] } }] }, rows: [
  firstKey, otherKey, makeRow('a', { id: '8' }), makeRow('b', { id: '9' }),
  { table: 'source', cells: parts }, { table: 'source', cells: expanded }
] });
const ids = parts.filter(c => c.member === 'id');
assert.deepEqual(ids.map(c => c.foreign?.[0].target), ['a', 'b', undefined, 'a']);
assert.deepEqual([...ids[0].choices[0]()], ['7', '8']);
assert.deepEqual([...ids[1].choices[0]()], ['7', '9']);
assert.deepEqual([...ids[1].foreign[0].group.uses], [ids[1], expanded[1]]);
assert(!ids[0].foreign[0].group.uses.has(ids[1]));
assert.deepEqual(parse('ids', '[9007199254740993,9007199254740993]').map(c => [c.value, c.start]),
  [['9007199254740993', 1], ['9007199254740993', 18]]);
assert.equal(insertElement(parse('modes', '[]')[0], 'Ready'), '"Ready"');
assert.equal(parse('data', '[{"id":7,"id":9}]').length, 0);
assert(!parse('data', '[{"unknown":"Busy"}]').some(c => c.value === 'Busy'));
assert.equal(parse('ids', '[broken]').length, 0);

const fieldKey = parts.find(c => c.property && c.value === 'state');
assert.equal(encoded.slice(fieldKey.start, fieldKey.end), 'state');
assert.deepEqual(fieldKey.available(), ['state']);
const slot = parse('data', '[{}]')[0];
assert(slot.slot);
assert.equal(insertElement(slot, 'state'), '"state": null');

const { trailingComma } = require('./elements.cjs');
const rawJson = '{"a":"🌙,]","n":[9007199254740993, ]}';
const comma = trailingComma({ value: rawJson, start: 0, quoted: true });
assert.equal(comma.fixed, rawJson.replace(', ]', ' ]'));
assert.equal(comma.at, ('"' + rawJson.replaceAll('"', '""')).lastIndexOf(','));
assert.equal(trailingComma({ value: '{"x":1,"x":2,}', start: 0 }), undefined);
assert.equal(trailingComma({ value: '[1,,]', start: 0 }), undefined);
assert.equal(trailingComma({ value: '["foo,]"]', start: 0 }), undefined);
assert.equal(trailingComma({ value: '[\n42,]', start: 0, sheet: 'Data' }).at, 5);
assert.deepEqual(suggestions(parts.find(c => c.field === 'data[2].kind'),
  'CF_VALIDATION_FOREIGN_KEY'), ['1', '2']);
const unknown = parse('data', '[{"kind":1,"staet":"Busy"}]').find(c => c.value === 'staet');
assert.deepEqual(suggestions(unknown, 'CF_DATA_SOURCE_SCHEMA_INVALID'), ['state']);

{
  const { replaceSheet } = require('./workbook.cjs');
  const shared = '<c r="B3" t="s"><v>0</v></c>';
  const xml = '<worksheet><row><c r="A3" s="4" t="s"><v>0</v></c>' + shared +
    '<c r="C3"><f>1+1</f><v>2</v></c><c r="D3" t="inlineStr"><is><r><t>Busy</t></r></is></c></row></worksheet>';
  const change = { row: 3, column: 1, before: 'Busy', after: 'A&B' };
  const output = replaceSheet(xml, [change], ['Busy']);
  assert(output.includes('s="4" t="inlineStr"') && output.includes('A&amp;B') && output.includes(shared));
  assert.throws(() => replaceSheet(xml, [change], ['Ready']), /changed/);
  for (const column of [3, 4]) assert.throws(() => replaceSheet(xml, [{ ...change, column }], []), /unsupported/);
}

async function checkRenamePlan() {
  const { project, planDataRename } = require('./data-plan.cjs');
  const index = { files: new Map() };
  function view(name, table) {
    const def = { value: '2', scalar: 'uint32', location: { uri: 'shared', range: { start: { line: 1 } } } };
    const use = { ...def, location: { uri: name, range: { start: { line: 2 } } } };
    const group = { key: ['key', table, ['id'], ['2'], 0], entry: 'project',
      definitions: new Set([def]), uses: new Set([use]), exists: () => false };
    def.groups = use.groups = new Set([group]);
    index.files.set(name, [def, use]);
    return use;
  }
  const a = view('a', 'items');
  view('b', 'items');
  const { params } = project(index, [a]);
  assert.deepEqual(params.selected, [1]);
  assert.deepEqual(params.cells.map(c => c.site), [0, 1, 0, 2]);
  assert.deepEqual(params.cells.map(c => c.roles), [[0], [0], [1], [1]]);
  assert.equal(params.groups.length, 2);
  assert(!JSON.stringify(params).includes('shared'));
  index.files.set('other', [
    { value: '02', location: { uri: 'shared', range: { start: { line: 1 } } } },
    { value: '03', location: { uri: 'shared', range: { start: { line: 3 } } } }
  ]);
  assert.deepEqual(project(index, [a]).params.cells.slice(4), [{ site: 0, roles: [] }]);
  const response = { entry: 0, cells: [0, 1], groups: [0] };
  for (const change of [{ entry: 1 }, { cells: [4] }, { cells: [] }, { groups: [-1] }, { groups: ['0'] }]) {
    await assert.rejects(planDataRename(index, [a], async () => ({ ...response, ...change })), /Invalid data rename plan/);
  }
}

{
  const { relocate, owner } = require('./asset-paths.cjs');
  const workspaces = ['/projects/code', '/projects/art'];
  assert.equal(owner(workspaces, '/projects/art/Icons/Star.svg'), '/projects/art');
  assert.equal(owner(workspaces, '/projects/art-backup/Star.svg'), undefined);
  assert.equal(owner(workspaces, '/projects/art/../other/Star.svg'), undefined);
  assert.equal(owner('/projects/code', '/projects/art/Star.svg'), undefined);
  const policy = { roots: [{ root: '/art', mount: '/Game' }, { root: '/more', mount: '/Extra' }],
    baseDirs: ['textures'], pathStyle: 'relative', wrappers: ['Icon({value})'], objectSeparator: '.' };
  const old = '/art/textures/tools/key.png', next = '/more/textures/ui/key.png';
  assert.equal(relocate('tools/key', policy, old, next), 'ui/key');
  assert.equal(relocate('tools/key.png', policy, old, next), 'ui/key.png');
  assert.throws(() => relocate('tools/key.png', policy, old, '/art/unsafe/key.png'), /unique/);
  policy.pathStyle = 'mounted';
  assert.equal(relocate('/Game/tools/key.png', policy, old, next), '/Extra/ui/key.png');
  policy.pathStyle = 'mounted_object';
  assert.equal(relocate('Icon(/Game/tools/key.key)', policy, old, next), 'Icon(/Extra/ui/key.key)');
}

{
  const { history, eventKey } = require('./explorer-history.cjs');
  const moves = [{ oldUri: 'A', newUri: 'B' }, { oldUri: 'C', newUri: 'D' }];
  assert.equal(eventKey(moves), eventKey([...moves].reverse()));
  assert.equal(eventKey(moves, true), eventKey(moves.map(m => ({ oldUri: m.newUri, newUri: m.oldUri }))));
  const model = require('./history-model.cjs');
  const verified = { files: new Map() };
  const step = (root, id, n = 1) => ({ root, id, forward: '+' + id, backward: '-' + id,
    size: n * 2, moves: [], before: model.bindings(verified), after: model.bindings(verified) });
  const log = history(6, 3);
  assert(log.push(step('a', 1)));
  assert(log.push(step('b', 1)));
  assert(log.push(step('a', 2)));
  assert(!log.find('a', '-1'));
  log.commit(log.find('a', '-2'), verified);
  assert(log.find('a', '-1') && log.find('a', '+2') && log.find('b', '-1'));
  log.push(step('a', 3));
  assert(!log.find('a', '+2'));
  log.push(step('a', 4, 2));
  log.commit(log.find('a', '-4'), verified);
  assert(log.find('a', '-3') && !log.find('b', '-1'));
  assert(!log.push(step('a', 5, 4)));
  assert(!log.find('a', '-3') && !log.find('a', '+4'));
  const small = history(100, 1);
  small.push(step('a', 1));
  small.push(step('b', 2));
  assert(!small.find('a', '-1'));
  const stale = small.find('b', '-2');
  small.clear();
  assert(!small.find('b', '-2'));
  assert.throws(() => small.commit(stale, verified), /changed during replay/);

  // Global pressure can remove a root's first pending redo. Never offer
  // a later redo whose predecessor is no longer reachable.
  const limited = history(100, 2);
  limited.push(step('a', 1));
  limited.push(step('a', 2));
  const top = limited.find('a', '-2');
  assert.throws(() => limited.commit(top, { incomplete: true }), /Restored references/);
  limited.commit(top, verified);
  assert.throws(() => limited.commit(top, verified), /changed during replay/);
  limited.commit(limited.find('a', '-1'), verified);
  limited.push(step('b', 1));
  assert(!limited.find('a', '+1') && !limited.find('a', '+2'));
  assert(limited.find('b', '-1'));
}

{
  const { select } = require('./workspace-history.cjs');
  const model = require('./history-model.cjs');
  const append = (history, step) => model.append(history, step, require('./history-store.cjs').defaults);
  const item = n => ({ size: 1, moves: [{ from: 'old' + n, to: 'new' + n, native: true }] });
  let history = { steps: [], cursor: 0 };
  for (let i = 0; i < 25; i++) history = append(history, item(i));
  assert.equal(history.cursor, 24);
  assert.equal(history.steps[0].moves[0].from, 'old1');
  assert(!select(history, undefined, new Map([['new23', 'old23']])));
  const undo = select(history, undefined, new Map([['new24', 'old24']]));
  assert(undo.undo && undo.cursor === 23);
  history.cursor = undo.cursor;
  assert(!select(history, 'redo').undo);
  history = append(history, item(99));
  assert(!select(history, 'redo'));
  assert.equal(append(history, { size: 64 * 1024 * 1024 + 1 }).cursor, 0);
}

{
  const model = require('./history-model.cjs');
  const index = { files: new Map() };
  const files = ['a.csv', 'b.xlsx'].map(file => ({ file, before: Buffer.from('before'), after: Buffer.from('after') }));
  const { step, data } = model.capture(index, index, [{ from: 'old', to: 'new' }], files);
  const targets = files.map(f => ({ file: f.file, before: f.after }));
  targets[1].before = Buffer.from('modified');
  assert.throws(() => model.restore({ step, undo: true }, targets, data), /Table changed/);
  assert(targets.every(t => t.after === undefined));
  const duplicate = { ...step, tables: [step.tables[0], step.tables[0]] };
  assert.throws(() => model.restore({ step: duplicate, undo: true }, targets, data), model.Damage);
  targets[1].before = files[1].after;
  model.restore({ step, undo: true }, targets.reverse(), data);
  assert(targets.every(t => t.after.equals(Buffer.from('before'))));
  const selection = model.select({ steps: [step], cursor: 0 }, () => true);
  selection.moves[0].from = 'inspected';
  assert.equal(step.moves[0].from, 'old');
}

async function checkWorkspaceHistory() {
  const path = require('node:path');
  const crypto = require('node:crypto');
  const vault = require('./history-store.cjs');
  const history = require('./workspace-history.cjs');
  const settings = { get: name => ({ 'assets.workspaceHistoryMaxMiB': 2,
    'assets.workspaceHistoryMaxSteps': 3, 'assets.workspaceHistoryRetentionDays': 7 })[name] };
  const policy = vault.limits(settings);
  assert.deepEqual(policy, { steps: 3, bytes: 2097152, age: 604800000 });
  assert.deepEqual(vault.limits({ get: () => -1 }), vault.defaults);
  const now = Date.now();
  const steps = [0, 1, 2, 3].map(id => ({ id, created: now, size: 1 }));
  const clip = (cursor, invalid) => require('./history-model.cjs').trim({ steps, cursor }, policy, now, new Set(invalid));
  assert.deepEqual(clip(2, [1]), { cursor: 0, steps: steps.slice(2) });
  assert.deepEqual(clip(2, [2]), { cursor: 2, steps: steps.slice(0, 2) });
  assert.deepEqual(clip(0), { cursor: 0, steps: steps.slice(0, 3) });
  steps[1].created -= policy.age;
  assert.deepEqual(clip(4), { cursor: 2, steps: steps.slice(2) });
  steps[3].size = policy.bytes;
  assert.deepEqual(clip(4), { cursor: 1, steps: steps.slice(3) });

  const root = fs.mkdtempSync(path.join(process.env.AGENT_WORK || require('node:os').tmpdir(), 'cf-history-'));
  try {
    const file = path.join(root, 'group.json'), dir = file + '.history';
    const keys = new Map();
    const state = { file, folders: [{}, {}], encrypt: true, policy,
      secrets: { get: k => keys.get(k), store: (k, v) => keys.set(k, v) } };
    fs.mkdirSync(dir);
    const id = crypto.randomUUID(), bytes = Buffer.from('private table contents');
    const step = { id, moves: [], size: bytes.length, hash: crypto.createHash('sha256').update(bytes).digest('hex'),
      tables: [{ file: 'table', before: 7, after: bytes.length - 7 }] };
    const blob = path.join(dir, id);
    fs.writeFileSync(blob, bytes);
    const plaintext = JSON.stringify({ items: [], history: { cursor: 1, steps: [step] } });
    fs.writeFileSync(file, plaintext);
    for (const encrypt of [true, false]) {
      await assert.rejects(vault.load({ ...state, encrypt }), /plaintext history/);
      assert.equal(fs.readFileSync(file, 'utf8'), plaintext);
      assert.deepEqual(fs.readFileSync(blob), bytes);
      assert(!fs.existsSync(file + '.recovery'));
    }
    assert.equal(keys.size, 0);
    const ordinary = { items: [] };
    await vault.save({ ...state, encrypt: false }, JSON.stringify(ordinary));
    assert.deepEqual((await vault.load({ ...state, encrypt: false })).snapshot, ordinary);
    assert.deepEqual((await vault.load(state)).snapshot, ordinary);
    step.created = now;
    const records = { cursor: 1, steps: [step] };
    assert.equal((await history.maintain(state, records, false)).damaged, 1);
    fs.writeFileSync(blob, vault.seal(state, id, bytes));
    assert.deepEqual((await history.maintain(state, records, true)).records, records);
    const json = JSON.stringify({ history: records });
    await vault.save(state, json);
    assert(!fs.readFileSync(blob).includes(bytes));
    const sealed = fs.readFileSync(file);
    assert(!sealed.includes('table'));
    await assert.rejects(vault.save({ ...state, secret: undefined }, '{}'), /locked/);
    assert.deepEqual(fs.readFileSync(file + '.recovery'), sealed);
    assert.deepEqual(fs.readFileSync(file), sealed);
    assert.throws(() => vault.open(state, 'snapshot', fs.readFileSync(blob)));
    assert.throws(() => vault.open({ ...state, file: 'other.json' }, 'snapshot', sealed));
    await vault.save(state, json);
    assert(!sealed.equals(fs.readFileSync(file)));
    const interrupted = { ...state, assertLock: async () => { throw Error('Lost lock'); } };
    await assert.rejects(vault.save(interrupted, '{}'), /Lost lock/);
    assert.deepEqual((await vault.load(state)).snapshot.history, records);
    const peer = { ...state, secret: undefined };
    fs.writeFileSync(file, plaintext);
    const mirror = fs.readFileSync(file + '.recovery');
    await assert.rejects(vault.load(peer), /plaintext history/);
    assert.equal(fs.readFileSync(file, 'utf8'), plaintext);
    assert.deepEqual(fs.readFileSync(file + '.recovery'), mirror);
    fs.writeFileSync(file, 'truncated');
    assert((await vault.load(peer)).recovered);
    const current = { file: 'table', before: bytes.subarray(7) };
    await history.restore(peer, { step, undo: true }, [current]);
    assert(current.after.equals(bytes.subarray(0, 7)));
    const invalid = { ...step, tables: [{ ...step.tables[0], after: bytes.length }] };
    await assert.rejects(history.restore(peer, { step: invalid, undo: true }, [current]), /payload/);
    const name = vault.secretName(state), original = keys.get(name);
    keys.delete(name);
    await assert.rejects(vault.load(peer), /Missing/);
    keys.set(name, crypto.randomBytes(32).toString('base64'));
    await assert.rejects(vault.load(peer), /authentication/);
    keys.set(name, original);
    await vault.load(peer);
    const bad = fs.readFileSync(blob);
    bad[16] ^= 1;
    fs.writeFileSync(blob, bad);
    await assert.rejects(history.restore(peer, { step, undo: true }, [current]), /authentication/);
    assert.equal((await history.maintain(peer, records, true)).records.steps.length, 0);
    const tmp = file + '.' + crypto.randomUUID();
    fs.writeFileSync(tmp, 'partial');
    await vault.sweep(peer);
    assert(!fs.existsSync(tmp));
    fs.writeFileSync(file + '.recovery', 'broken');
    await vault.load(peer);
    assert(fs.readFileSync(file).equals(fs.readFileSync(file + '.recovery')));
    fs.writeFileSync(file, 'broken');
    fs.writeFileSync(file + '.recovery', 'broken');
    await assert.rejects(vault.load(peer), /format/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}
checkWorkspaceHistory().catch(error => { console.error(error); process.exitCode = 1; });
