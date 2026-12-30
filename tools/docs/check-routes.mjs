// Verify the actual Markdown shipped to GitHub. Emit the same expected edges
// for the HTML checks, including the fragment prefix used in the single file.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { Marked } from 'marked';
import { destination, ruleRoutes } from './catalog.mjs';
import { inventory } from './reference.mjs';
import { chapters } from './manual.mjs';
import { commands } from './cli-commands.mjs';
import { repo } from './downloads.mjs';
import { runtimeLanguages } from './journey.mjs';

const wiki = process.argv[2];
const markdown = new Marked();
const cache = new Map();
function links(file,section,href) {
  if (!cache.has(file)) {
    let heading = '';
    const sections = new Map();
    for (const token of markdown.lexer(readFileSync(file,'utf8'))) {
      if (token.type==='heading') heading = token.text.toLowerCase()
        .replace(/[^\p{L}\p{N}\p{M}_\-\s]/gu,'').replaceAll(' ','-');
      markdown.walkTokens([token], t=>{
        if (t.type!=='link') return;
        if (!sections.has(heading)) sections.set(heading,new Set());
        sections.get(heading).add(t.href);
      });
    }
    cache.set(file,sections);
  }
  assert(cache.get(file).get(section)?.has(href),file+'#'+section+' → '+href);
}

const edges = [];
const ids = new Map(chapters.map(([,id,key])=>[key,id]));
assert.deepEqual(ruleRoutes.map(r=>r.name).sort(),[...inventory.rules].sort());
for (const en of [false,true]) {
  const wikiName = key => (en?'EN-':'')+key;
  const wikiUrl = (key,anchor) => repo+'/wiki/'+wikiName(key)+'#'+anchor;
  const file = key => join(wiki,wikiName(key)+'.md');
  const readme = en?'README.md':'README.zh-CN.md';
  const catalog = en?'docs/Manual/catalog.en.md':'docs/Manual/catalog.zh-CN.md';
  const topic = (key,id) => {
    const path = (en?'en/':'zh-CN/')+key.toLowerCase()+'/';
    return [path,id,(en?'en-'+key.toLowerCase():ids.get(key))+'-'+id];
  };
  function edge(from,section,to,anchor) {
    links(file(from),section,wikiUrl(to,anchor));
    edges.push([topic(from,section),topic(to,anchor)]);
  }
  const rules = en?'built-in-validators':'内置校验器';
  const exports = en?'export-types':'导出类型';
  const intro = readFileSync(readme,'utf8').split(/^## /m)[0];
  const features = en?'features':'核心能力';
  const home = readFileSync(join(wiki,en?'Home-en.md':'Home.md'),'utf8').split(/^## /m)[0];
  const runtime = readFileSync(file('Runtime'),'utf8');
  for (const {label,anchors} of runtimeLanguages) {
    for (const top of [intro,home]) assert(top.includes(label) && !top.includes('['+label+']'),readme+' '+label);
    assert(runtime.includes('['+label+']('+wikiUrl('Runtime',anchors[Number(en)])+')'),'Runtime '+label);
  }
  for (const [count,label,anchor] of [
    [inventory.rules.length,en?'built-in validators':'个内置校验器',rules],
    [inventory.generators,en?'export types':'种导出类型',exports]
  ]) {
    assert(!intro.includes(`[${count} ${label}]`),readme+' leads with the catalog');
    links(readme,features,'#'+anchor);
  }
  links(readme,rules,catalog+'#'+(en?'diagnostics-by-rule':'按错误码查规则'));
  for (const r of ruleRoutes) {
    const key = en?'Validation-Recipes':r.key;
    const anchor = en?r.name:r.anchor;
    const code = r.code.toLowerCase();
    const example = destination(en,'validators',r.name,true);
    links(readme,rules,example);
    links(catalog,code,en?'#'+r.name:example.replace('docs/Design/','../Design/'));
    if (en) links(catalog,r.name,'#'+code);
    edge('Parameters',rules,key,anchor);
    edge(key,anchor,'Errors',code);
    edge('Errors',code,key,anchor);
    links(file(key),anchor,repo+'/wiki/'+(en?r.key+'#'+r.anchor:'EN-Validation-Recipes#'+r.name));
  }
  for (const name of inventory.generatorNames) {
    links(readme,exports,catalog+'#export-'+name);
    edge('Parameters',exports,'Parameters','export-'+name);
  }
}
console.log(JSON.stringify({commands:commands.map(c=>c.name),edges}));
