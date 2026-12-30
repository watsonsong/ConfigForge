// Read the same registry as the CLI. Fail the build if its shape changes.
import { ruleRoutes, destination } from './catalog.mjs';
import { reviewFix } from './review.mjs';
import { readFileSync } from 'node:fs';
import { englishHint } from './diagnostic-hints.mjs';
import { scenarios } from './game-cases.mjs';

const source = readFileSync(new URL('../../src/diagnostic/code.rs',import.meta.url),'utf8');
const names = new Map([...source.matchAll(/pub const (CF_\w+): &str\s*=\s*"(\w+)";/g)].map(m=>m.slice(1)));
const table = source.split('pub const DIAGNOSTIC_CODE_METADATA:')[1].split('];')[0];
const literal = '"(?:[^"\\\\]|\\\\.)*"';
const pattern = new RegExp(String.raw`DiagnosticCodeMetadata::error\(\s*(CF_\w+),\s*(${literal}),\s*(${literal}),\s*(${literal}),\s*(?:Some\(\s*(${literal})\s*,?\s*\)|None),\s*(${literal}),?\s*\)`,'g');
export const diagnostics = [...table.matchAll(pattern)].map(([,id,domain,title,why,hint,since]) => ({
  code:names.get(id),
  domain:JSON.parse(domain), title:JSON.parse(title), why:JSON.parse(why),
  hint:hint && JSON.parse(hint), since:JSON.parse(since)
}));
const codes = new Set(diagnostics.map(d=>d.code));
if (!codes.size || codes.size !== diagnostics.length || [...names.values()].some(name=>!codes.has(name)) ||
    diagnostics.length !== table.split('DiagnosticCodeMetadata::').length - 1 ||
    scenarios.some(([,s])=>!codes.has(s.error))) throw Error('Incomplete diagnostic registry or unknown example code');

const byCode = new Map();
for (const {code,name} of ruleRoutes) {
  if (!codes.has(code)) throw Error('Unknown example diagnostic '+code);
  if (!byCode.has(code)) byCode.set(code,[]);
  byCode.get(code).push(name);
}

const domains = {data:'表格数据',validation:'规则校验',meta:'表定义',project:'工程配置',
  build:'构建',generator:'生成器',artifact:'产物发布',io:'文件读写'};
const escape = text => text.replace(/[\\`*_[\]<>]/g,'\\$&');
function remedy(d,en) {
  const hint = englishHint(d.code);
  if (!hint) throw Error('Missing English diagnostic guidance for '+d.code);
  return en ? hint : escape(d.why)+(d.hint?' **修复** '+escape(d.hint):'');
}
function examples(code,en,github=false) {
  return byCode.get(code).map(name=>{
    const path = github ? (en?'#'+name:destination(false,'validators',name,true).replace('docs/Design/','../Design/'))
      : destination(en,'validators',name,false);
    return '[`'+name+'`]('+path+')';
  }).join(' · ');
}

export function recipeIndex(en) {
  const title = en?'## Diagnostics by rule':'## 按错误码查规则';
  return [title,...diagnostics.filter(d=>byCode.has(d.code)).map(d=>
    ['### '+d.code,examples(d.code,en,true)+' · '+remedy(d,en)].join('\n\n'))].join('\n\n');
}

export function dictionary(en) {
  const text = [en ? 'Search by the exact code. Each entry shows its first registered version.' :
    '从报错中复制标识，在全文搜索中粘贴可直达条目。版本表示首次登记版本。'];
  for (const domain of new Set(diagnostics.map(d=>d.domain))) {
    if (!domains[domain]) throw Error('Unknown diagnostic domain ' + domain);
    const entries = diagnostics.filter(d=>d.domain === domain);
    text.push('## ' + (en ? domain.toUpperCase() : domains[domain]) + ' · ' + entries.length);
    for (const d of entries) {
      const example = scenarios.find(([,s])=>s.error === d.code);
      const label = en ? d.code.replace(/^CF_/,'').replaceAll(/[._]/g,' ').toLowerCase() : d.title;
      text.push('### ' + d.code, '**' + label + '** · ' + d.since,
        remedy(d,en));
      if (byCode.has(d.code)) text.push((en?'Rule and fix → ':'规则与修复示例 → ')+examples(d.code,en));
      if (d.code === 'CF_VALIDATION_FOREIGN_KEY') text.push(reviewFix(en));
      if (example) {
        const [key,s] = example;
        const [title,,fix] = s[en?'en':'zh'];
        text.push('[' + title + '](https://watsonsong.github.io/ConfigForge/' + (en?'en':'zh-CN') + '/' + key + '/) · ' + fix);
      }
    }
  }
  return text.join('\n\n');
}
