// Read the same registry as the CLI. Fail the build if its shape changes.
import { reviewFix } from './review.mjs';
import { readFileSync } from 'node:fs';
import { englishHint } from './diagnostic-hints.mjs';
import { scenarios } from './game-cases.mjs';

const source = readFileSync(new URL('../../src/diagnostic/code.rs',import.meta.url),'utf8');
const names = new Map([...source.matchAll(/pub const (CF_\w+): &str\s*=\s*"(\w+)";/g)].map(m=>m.slice(1)));
const table = source.split('pub const DIAGNOSTIC_CODE_METADATA:')[1].split('];')[0];
const literal = '"(?:[^"\\\\]|\\\\.)*"';
const pattern = new RegExp(String.raw`DiagnosticCodeMetadata::(legacy_error|error)\(\s*(\w+|${literal}),\s*(${literal}),\s*(${literal}),\s*(${literal}),\s*(?:Some\(\s*(${literal})\s*,?\s*\)|None),\s*(${literal}),?\s*\)`,'g');
export const diagnostics = [...table.matchAll(pattern)].map(([,kind,id,domain,title,why,hint,since]) => ({
  code:names.get(id) ?? JSON.parse(id), legacy:kind === 'legacy_error',
  domain:JSON.parse(domain), title:JSON.parse(title), why:JSON.parse(why),
  hint:hint && JSON.parse(hint), since:JSON.parse(since)
}));
const codes = new Set(diagnostics.map(d=>d.code));
if (!codes.size || codes.size !== diagnostics.length || [...names.values()].some(name=>!codes.has(name)) ||
    diagnostics.length !== table.split('DiagnosticCodeMetadata::').length - 1 ||
    scenarios.some(([,s])=>!codes.has(s.error))) throw Error('Incomplete diagnostic registry or unknown example code');

const domains = {data:'表格数据',validation:'规则校验',meta:'表定义',project:'工程配置',
  build:'构建',generator:'生成器',artifact:'产物发布',io:'文件读写'};
const escape = text => text.replace(/[\\`*_[\]<>]/g,'\\$&');
export function dictionary(en) {
  const text = [en ? 'Search by the exact code. Each entry shows its first registered version. Legacy codes can still appear in reports.' :
    '从报错中复制标识，在全文搜索中粘贴可直达条目。兼容旧码仍可能出现在当前报告中。版本表示首次登记版本。'];
  for (const domain of new Set(diagnostics.map(d=>d.domain))) {
    if (!domains[domain]) throw Error('Unknown diagnostic domain ' + domain);
    const entries = diagnostics.filter(d=>d.domain === domain);
    text.push('## ' + (en ? domain.toUpperCase() : domains[domain]) + ' · ' + entries.length);
    for (const d of entries) {
      const example = scenarios.find(([,s])=>s.error === d.code);
      const fixHint = englishHint(d.code);
      if (!fixHint) throw Error('Missing English diagnostic guidance for ' + d.code);
      const label = en ? d.code.replace(/^CF_/,'').replaceAll(/[._]/g,' ').toLowerCase() : d.title;
      text.push('### ' + d.code, '**' + label + '** · ' + d.since + (d.legacy ? (en?' · Legacy':' · 兼容旧码'):''),
        en ? fixHint : escape(d.why) + (d.hint ? ' **修复** ' + escape(d.hint) : ''));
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
