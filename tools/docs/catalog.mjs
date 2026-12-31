import { readFileSync } from 'node:fs';
import { chapters } from './manual.mjs';
import { repo } from './downloads.mjs';
import { fixes } from './catalog-examples.mjs';
import { Marked } from 'marked';

// These labels group identifiers by user task. The Schema and registry own membership.
const validators = [
  ['字段格式与取值','Field values and formats','range regex string_length color vector placeholder'],
  ['条件与互斥','Conditional fields','required_when at_least_one exactly_one mutually_exclusive fragment_presence'],
  ['列表与去重','Lists and duplicates','list_length same_length list_contains unique_within_list unique_across_lists'],
  ['比较与计算','Comparisons and arithmetic','compare arithmetic cross_table_compare date_range'],
  ['分组与权重','Groups and weights','group_count sum weighted_sum'],
  ['顺序与区间','Sequences and intervals','continuous monotonic interval_coverage no_gap no_overlap'],
  ['引用与关系图','References and graphs','foreign_key max_depth no_cycle no_isolated reachable symmetric_relation']
];
// A game developer chooses a language. Unreal uses C++, and Lua embeds the data.
export const codeLanguages = [
  ['csharp','C#'], ['cpp','C++'], ['gdscript','GDScript (Godot)'], ['typescript','TypeScript'],
  ['lua_table','Lua'], ['python','Python'], ['go','Go'], ['java','Java'], ['rust','Rust']
];
const readers = codeLanguages.flatMap(([id]) => id==='cpp' ? [id,'cpp_unreal'] : id==='lua_table' ? [] : [id]);
const exports = [
  ['脚本类型预览','Script type preview','angelscript_unreal'],
  ['运行时数据','Runtime data','json bin messagepack'],
  ['访问代码','Generated readers',readers.join(' ')],
  ['嵌入式数据与查询','Embedded data and lookups','lua_table'],
  ['本地化与资源','Localization and assets','gettext_pot asset_manifest'],
  ['表字典与校验报告','Dictionaries and reports','schema_doc validation_report']
];

const headingId = text => text.toLowerCase().replace(/[^\p{L}\p{N}\p{M}_\-\s]/gu,'').replaceAll(' ','-');
const recipes = new Map();
const md = new Marked();
for (const file of ['09b-validator-recipes','09a-validator-extensions']) {
  const path = 'docs/Design/'+file+'.md';
  const source = readFileSync(new URL('../../'+path,import.meta.url),'utf8');
  let anchor;
  for (const token of md.lexer(source)) {
    if (token.type==='heading') {
      anchor = headingId(token.text);
    }
    if (token.type !== 'code' || token.lang !== 'toml') continue;
    for (const block of token.text.split(/(?=^\[\[tables(?:\.fields)?\.validators\]\])/m)) {
      const name = block.match(/^kind = "(\w+)"/m)?.[1];
      if (!name || recipes.has(name)) continue;
      recipes.set(name,{url:path+'#'+anchor,code:block.trim()});
    }
  }
}
// These are the failures shown in the examples. A rule can have other codes.
const suffixes = {
  color:'COLOR_VIOLATION', compare:'COMPARE_FAILED', fragment_presence:'FRAGMENT',
  monotonic:'MONOTONIC_VIOLATION', no_gap:'INTERVAL_GAP', no_isolated:'ISOLATED',
  no_overlap:'INTERVAL_OVERLAP', range:'RANGE_VIOLATION', reachable:'UNREACHABLE',
  regex:'REGEX_MISMATCH', required_when:'REQUIRED_WHEN_MISSING', string_length:'STRING_TOO_LONG',
  sum:'SUM_MISMATCH', unique_within_list:'DUPLICATE_LIST_ELEMENT', vector:'VECTOR_VIOLATION'
};
// Share the exact chapter and heading with the dictionary, bilingual switcher and tests.
export const ruleRoutes = [...recipes].map(([name,{url}])=>{
  const [file,anchor] = url.slice('docs/Design/'.length).split('#');
  const [,id,key] = chapters.find(([source])=>source===file);
  const code = 'CF_VALIDATION_'+(suffixes[name] || name.toUpperCase());
  return {name,code,key,anchor,local:id+'-'+anchor};
});
function errorLink(name,en,github=false) {
  const {code} = ruleRoutes.find(r=>r.name===name);
  if (github) return '[`'+code+'`](#'+code.toLowerCase()+')';
  return '[`'+code+'`]('+(en?repo+'/wiki/EN-Errors':'../Manual/errors.md')+'#'+code.toLowerCase()+')';
}

export function annotateRecipes(name,source) {
  const headings = md.lexer(source).filter(t=>t.type==='heading');
  for (const [id,{url}] of recipes) {
    const [file,hash] = url.split('#');
    if (file!=='docs/Design/'+name) continue;
    const token = headings.find(t=>headingId(t.text)===hash);
    if (!token) throw Error('Missing recipe '+url);
    source = source.replace(token.raw,()=>token.raw+'\n'+errorLink(id,false)+'\n\n');
  }
  return source;
}

export function englishRecipes(github=false) {
  return ['Place each TOML fragment after its owning field or inside its table. Replace the example names with your fields. The graph examples use a self-reference named `item`. Use nullable fields for presence checks. To check all rules from the extracted examples, run `config-forge --project standard/Validators.toml --target showcase --dry-run`.',
    ...[...recipes].map(([name,{code}])=>{
      if (!fixes[name]) throw Error('Missing English recipe '+name);
      return ['### `'+name+'`',errorLink(name,true,github),fixes[name],'```toml\n'+code+'\n```'].join('\n\n');
    })].join('\n\n');
}

export function destination(en,kind,name,readme) {
  const file = 'docs/Manual/catalog.'+(en?'en':'zh-CN')+'.md';
  if (kind==='exports') return (readme?file:'')+'#export-'+name;
  if (!recipes.has(name)) throw Error('Missing validator recipe '+name);
  if (en) return (readme?file:repo+'/wiki/EN-Validation-Recipes')+'#'+name;
  const url = recipes.get(name).url;
  return readme ? url : url.replace('docs/Design/','../Design/');
}

export function catalogRows(en, kind, expected, readme=false) {
  const groups = kind==='validators' ? validators : exports;
  const names = groups.flatMap(row=>row[2].split(' '));
  if (names.slice().sort().join()!==[...expected].sort().join()) throw Error('Update task groups for '+kind);
  return groups.map(([zh,us,ids])=>[en?us:zh,ids.split(' ').map(name=>{
    const label = '`'+name+'`';
    return '['+label+']('+destination(en,kind,name,readme)+')';
  }).join(' · ')]);
}
