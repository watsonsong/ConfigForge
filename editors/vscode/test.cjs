// SPDX-License-Identifier: Apache-2.0
const assert = require('node:assert/strict');
const fs = require('node:fs');
const tm = require('vscode-textmate');
const onig = require('vscode-oniguruma');
const { languages: [language], grammars: [grammar], snippets: [templates] } = require('./package.json').contributes;

async function check() {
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
  const scopes = new Map();
  let stack = tm.INITIAL;
  const example = fs.readFileSync('../../tests/fixtures/editor_project/ConfigForge.cfs', 'utf8');
  const extra = ['// @ref(false)', 'struct 属性 {', 'hp: float = -1.2e+3;', 'flag: bool = true;',
    String.raw`text: string = "a\"//b";`, '"unfinished', 'enum Mode { Ready }'];
  for (const line of [...example.split('\n'), ...extra]) {
    const result = syntax.tokenizeLine(line, stack);
    stack = result.ruleStack;
    for (const t of result.tokens) scopes.set(line.slice(t.startIndex, t.endIndex), t.scopes.at(-1));
  }
  for (const [token, scope] of Object.entries({
    import: 'keyword.control', items: 'entity.name.type', 属性: 'entity.name.type',
    Mode: "entity.name.type", uint32: "support.type", csv: 'support.function', '@range': 'entity.other.attribute-name',
    '/// Unique item identifier': 'comment.line.documentation', '// @ref(false)': 'comment.line.double-slash',
    '//b': 'string.quoted.double', true: 'constant.language.boolean', '-1.2e+3': 'constant.numeric'
  })) assert.equal(scopes.get(token), scope + '.cfs', token);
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
  relations: [{ table: 'use', fields: ['locale', 'id'], target: 'text', keys: ['lang', 'key'] }]
});
assert.deepEqual(suggestions(invalid.cells[1], 'CF_DATA_INVALID_FOREIGN_KEY'), ['1', '3']);
assert.deepEqual(suggestions(invalid.cells[1], 'CF_VALIDATION_FOREIGN_KEY'), ['1', '3']);
assert.deepEqual(suggestions(invalid.cells[1], 'CF_DATA_INVALID_TYPE'), []);
assert.deepEqual(suggestions({ type: 'State', value: 'Bsy', enumValues: ['Ready', 'Busy'] },
  'CF_DATA_INVALID_TYPE', 'Busy'), ['Busy', 'Ready']);
assert.deepEqual(suggestions({ kind: 'Icon', choices: [() => ['=cmd', 'foo\nx', 'Icon.svg']] },
  'CF_DATA_INVALID_ASSET_REF'), ['Icon.svg']);
