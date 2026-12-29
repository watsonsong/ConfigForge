import assert from 'node:assert/strict';
import { highlightCfs, cfsExample } from './cfs.mjs';

for (const text of [cfsExample, String.raw`"// \" <script> &" // true
collection 物品 { price: float = -2.5e+2; }
rules { a <= b; }`]) {
  const html = highlightCfs(text);
  assert(!html.includes('<script>'));
  assert.equal(html.replace(/<[^>]*>/g,'').replaceAll('&lt;','<').replaceAll('&gt;','>').replaceAll('&amp;','&'), text+'\n');
}
const html = highlightCfs(cfsExample);
for (const [kind, word] of Object.entries({keyword:'import', storage:'collection', entity:'@range',
    comment:'/// Unique item identifier', variable:'id', support:'uint32', constant:'100', string:'"Types.yaml"'}))
  assert(html.includes('class="cfs-' + kind + '">' + word + '</span>'), word);
console.log('Verified CFS grammar scopes, HTML escaping and source text');
