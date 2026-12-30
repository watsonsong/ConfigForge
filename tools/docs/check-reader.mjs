import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { renderCode, indexArticle } from './reader.mjs';
import { inventory, measurements, validatorCatalog } from './reference.mjs';
import { diagnostics, dictionary } from './diagnostics.mjs';
import { supportMarkdown } from './journey.mjs';

const excel = measurements(false);
const englishExcel = measurements(true);
assert.deepEqual(excel.rows.map(row=>row.slice(2)), englishExcel.rows.map(row=>row.slice(2)));
assert.equal(excel.rows.find(row=>row[0].startsWith(excel.rowCount.toLocaleString('en-US')) && row[1]==='首次导出')[2], excel.excelTime);
for (const {intro, method, headers} of [excel, englishExcel]) {
  assert.match(headers[0], /Excel/);
  assert.match(intro, /Excel.*JSON.*MessagePack/);
  assert.match(method, /XLSX/);
  assert.doesNotMatch(intro + method, /CSV/i);
}

assert.equal(excel.game.rows.length, 6);
assert.deepEqual(excel.game.rows.map(row=>row.slice(2)), englishExcel.game.rows.map(row=>row.slice(2)));
assert.equal(excel.micro.rows.length,18);
assert.deepEqual(excel.micro.rows.map(row=>row[2]),englishExcel.micro.rows.map(row=>row[2]));
const catalog = validatorCatalog();
const quick = readFileSync(new URL('../../docs/Manual/README.md',import.meta.url),'utf8').replaceAll('\r\n','\n');
assert(quick.includes(supportMarkdown(false)), 'Sync the quick start and landing page overview');
for (const [file,heading,slug] of [['README.md','Built-in validators','built-in-validators'],['README.zh-CN.md','内置校验器','内置校验器']]) {
  const source = readFileSync(new URL('../../'+file,import.meta.url),'utf8').replaceAll('\r\n','\n');
  const visible = source.replace(/<details>[^]*?<\/details>/g,'');
  const intro = visible.split(/^## /m)[0];
  assert.match(intro,/^\*\*ConfigForge [^*]*Excel[^*]*CSV[^*]*(game data|游戏导表工具)[^*]*\*\*/m);
  assert(intro.split('](').length<=4 && !intro.includes('schema_doc'), file+' first screen');
  for (const row of excel.rows) assert(visible.includes('**'+row[2]+'**'), file+' '+row[2]);
  for (const command of ['review','csharp','cpp'])
    assert(visible.includes('python3 cases/run.py '+command+' --output '),file+' '+command);
  assert(visible.includes(excel.excelTime) && !visible.includes('encoding/resolve_distinct'));
  assert(source.includes('['+inventory.rules.length+(file==='README.md'?' ':' 个')+heading.toLowerCase()+'](#'+slug+')'));
  for (const [title,names,key] of [[heading,inventory.rules,'kind'],
    [file==='README.md'?'Export types':'导出类型',inventory.generatorNames,'type']]) {
    const section = source.split('## '+title+'\n')[1].split('\n## ')[0];
    const links = [...section.matchAll(/\[`(\w+)`\]\((docs\/[^#]+)#([^)]+)\)/g)];
    assert.deepEqual(links.map(m=>m[1]).sort(),[...names].sort());
    for (const [,name,path,hash] of links) {
      if (file==='README.md') assert.equal(path,'docs/Manual/catalog.en.md');
      const text = readFileSync(new URL('../../'+path,import.meta.url),'utf8').replaceAll('\r\n','\n');
      const block = text.split(/^#+ /m).find(s=>s.split('\n')[0].toLowerCase()
        .replace(/[^\p{L}\p{N}\p{M}_\-\s]/gu,'').replaceAll(' ','-')===hash);
      assert(block?.includes(key+' = "'+name+'"'),path+'#'+hash+' does not demonstrate '+name);
    }
  }
}
assert.doesNotMatch(catalog, /\p{Script=Han}/u);
for (const rule of inventory.rules) assert(catalog.includes('| `' + rule + '` |'), rule);

const examples = {
  sh:'config-forge --project "sword/ConfigForge.cfs" --dry-run',
  bash:'echo "$HOME"',toml:'[project]\nname = "A & B"',yaml:'name: "Sword"',
  json:'{"name":"</code><script>alert(1)</script>"}',xml:'<item id="1001"/>',
  csv:'id,name\n1,"A, B"',po:'msgid "Hello"',markdown:'## Item',
  rust:'fn check() -> bool { true }',cpp:'int main() { return 0; }',
  lua:'local item = items.get_by_id(2001)', csharp:'public class Sword {}',java:'class Item {}',ts:'const x: number = 1;',
  cfs:'collection items { id: u32; }'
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
