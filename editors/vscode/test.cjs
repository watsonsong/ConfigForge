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
