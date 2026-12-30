import { readFileSync } from 'node:fs';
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
const exports = [
  ['运行时数据','Runtime data','json bin messagepack'],
  ['访问代码','Generated readers','rust cpp cpp_unreal csharp java typescript'],
  ['嵌入式数据与查询','Embedded data and lookups','lua_table'],
  ['本地化与资源','Localization and assets','gettext_pot asset_manifest'],
  ['表字典与校验报告','Dictionaries and reports','schema_doc validation_report']
];

const recipes = new Map();
const md = new Marked();
for (const file of ['09b-validator-recipes','09a-validator-extensions']) {
  const path = 'docs/Design/'+file+'.md';
  const source = readFileSync(new URL('../../'+path,import.meta.url),'utf8');
  let anchor;
  for (const token of md.lexer(source)) {
    if (token.type==='heading') {
      anchor = token.text.toLowerCase().replace(/[^\p{L}\p{N}\p{M}_\-\s]/gu,'').replaceAll(' ','-');
      const name = token.text.match(/ · `(\w+)`$/)?.[1];
      if (name) recipes.set(name,path+'#'+anchor);
    }
    if (token.type==='code' && token.lang==='toml')
      for (const [,name] of token.text.matchAll(/^kind = "(\w+)"/gm))
        if (!recipes.has(name)) recipes.set(name,path+'#'+anchor);
  }
}

export function catalogRows(en, kind, expected, links=false) {
  const groups = kind==='validators' ? validators : exports;
  const names = groups.flatMap(row=>row[2].split(' '));
  if (names.slice().sort().join()!==[...expected].sort().join()) throw Error('Update task groups for '+kind);
  return groups.map(([zh,us,ids])=>[en?us:zh,ids.split(' ').map(name=>{
    const label = '`'+name+'`';
    if (!links) return label;
    if (!recipes.has(name)) throw Error('Missing validator recipe '+name);
    return '['+label+']('+recipes.get(name)+')';
  }).join(' · ')]);
}
