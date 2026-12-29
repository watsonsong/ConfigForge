// Compare the published declarations with the actual tables, including defaults.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { parse } from 'smol-toml';
import { Marked } from 'marked';

const read = path => readFileSync(new URL('../../' + path, import.meta.url), 'utf8');
const tables = ['characters', 'gameplay', 'items'].flatMap(file =>
  parse(read('tests/fixtures/standard_project/meta/' + file + '.toml')).tables);
const examples = new Map([
  ['by_rarity', 'items'], ['by_class_exp', 'class_levels'], ['by_pool', 'loot_pools'],
  ['by_eligible', 'loot_pools'], ['by_prerequisite', 'quests'], ['by_common_price', 'items']
]);
const markdown = new Marked();
const blocks = markdown.lexer(read('Documentation/Guides/index-cookbook.md'));
for (const block of blocks.filter(b => b.type === 'code' && b.lang === 'toml')) {
  const { indexes } = parse(block.text).tables;
  for (const index of indexes) {
    const table = tables.find(t => t.name === examples.get(index.name));
    assert.ok(table, 'Missing or repeated cookbook example ' + index.name);
    const actual = table.indexes.find(i => i.name === index.name);
    assert.ok(actual, table.name + ' has no ' + index.name);
    const defaults = { unique: false, primary: false, ordered: false };
    assert.deepEqual({ ...defaults, ...index }, { ...defaults, ...actual }, index.name);
    examples.delete(index.name);
  }
}
assert.equal(examples.size, 0, 'Missing examples: ' + [...examples.keys()]);
const manual = read('Documentation/Design/html/index.html');
const lessons = [...manual.matchAll(/<a href="#lab-([a-z-]+)"><b>(\d+)<\/b>/g)];
assert.deepEqual(lessons.map(match => Number(match[2])), Array.from({length:14}, (_, i) => i+1));
for (const [,key] of lessons) assert.ok(manual.includes('id="lab-' + key + '"'), key);
console.log('Verified 6 cookbook declarations and 14 lesson destinations');
