import assert from 'node:assert/strict';
import { renderCode, indexArticle } from './reader.mjs';
import { inventory, measurements, validatorCatalog } from './reference.mjs';
import { diagnostics, dictionary } from './diagnostics.mjs';

const excel = measurements(false);
const englishExcel = measurements(true);
assert.deepEqual(excel.rows.map(row=>row.slice(2)), englishExcel.rows.map(row=>row.slice(2)));
assert.equal(excel.rows.find(row=>row[0]===excel.rowCount.toLocaleString('en-US') && row[1]==='首次导出')[3], excel.excelTime);
for (const {intro, method, headers} of [excel, englishExcel]) {
  assert.match(headers[0], /Excel/);
  assert.match(intro, /Excel.*JSON.*MessagePack/);
  assert.match(method, /XLSX/);
  assert.doesNotMatch(intro + method, /CSV/i);
}

const catalog = validatorCatalog();
assert.doesNotMatch(catalog, /\p{Script=Han}/u);
for (const rule of inventory.rules) assert(catalog.includes('| `' + rule + '` |'), rule);

const examples = {
  sh:'config-forge --project "sword/ConfigForge.cfs" --dry-run',
  bash:'echo "$HOME"',toml:'[project]\nname = "A & B"',yaml:'name: "Sword"',
  json:'{"name":"</code><script>alert(1)</script>"}',xml:'<item id="1001"/>',
  csv:'id,name\n1,"A, B"',po:'msgid "Hello"',markdown:'## Item',
  rust:'fn check() -> bool { true }',cpp:'int main() { return 0; }',
  lua:'local item = items.get_by_id(2001)', csharp:'public class Sword {}',java:'class Item {}',ts:'const x: number = 1;',
  cfs:'collection items { id: uint32; }'
};
for (const [lang,text] of Object.entries(examples)) {
  const html = renderCode({lang,text});
  assert.match(html,/<span class="(hljs|cfs)-/,lang);
  assert(!html.includes('<script>'));
  const rows = [];
  indexArticle(rows,'en/','Guide',html,false);
  assert.equal(rows[0][3],text.replace(/\s+/g,' '),lang);
}
assert.equal(renderCode({lang:'undefined-format',text:'<script>'}),false);
for (const en of [true,false]) {
  const md = dictionary(en);
  assert.deepEqual([...md.matchAll(/^### (\S+)$/gm)].map(m=>m[1]).sort(),diagnostics.map(d=>d.code).sort());
  assert(!md.includes('undefined'));
}
console.log('Verified highlighted source text and bilingual coverage for ' + diagnostics.length + ' diagnostic codes');
