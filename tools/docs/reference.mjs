import { measurements } from './measurements.mjs';
export { measurements };
import { exportExamples } from './catalog-examples.mjs';
import { annotateRecipes, catalogRows } from './catalog.mjs';
import { walkthrough } from './review.mjs';
import { commandReference } from './cli-commands.mjs';
import { consumerCommands } from './game-cases.mjs';
import { manualDownloads } from './downloads.mjs';
import { expandOptions } from './cli-reference.mjs';
import { dictionary } from './diagnostics.mjs';
import { readFileSync } from 'node:fs';
import { Marked } from 'marked';

const read = path => readFileSync(new URL('../../' + path, import.meta.url), 'utf8').replaceAll('\r\n','\n');
const schema = JSON.parse(read('schemas/configforge-project.schema.json'));
const defs = schema.definitions;
const md = new Marked();
const ref = node => node.$ref?.split('/').at(-1);
const rules = ['fieldValidator','tableValidator'].flatMap(k => defs[k].oneOf.map(ref));
const registry = md.lexer(read('docs/Implementation/10-build-module-detail-design.md'))
  .find(t => t.type === 'table' && t.header[0].text === '配置标识');
const generators = registry.rows.map(row => row[0].text);
const ids = generators.flatMap(cell => [...cell.matchAll(/`([^`]+)`/g)].map(m=>m[1]));
if (ids.sort().join() !== [...defs.export.properties.type.enum].sort().join()) throw Error('Generator catalog differs from Schema');

function type(node) {
  if (ref(node)) return ref(node);
  if (node.enum) return node.enum.join(' / ');
  if ('const' in node) return JSON.stringify(node.const);
  if (node.items) return '[' + type(node.items) + ']';
  const choices = node.anyOf || node.oneOf;
  if (choices) return choices.map(type).join(' / ');
  return Array.isArray(node.type) ? node.type.join(' / ') : node.type || 'any';
}
const blocks = new Map();
function collect(name, node) {
  if (!node.properties) return;
  blocks.set(name,node);
  for (const [key,value] of Object.entries(node.properties))
    collect(name + '.' + key, value.items || value);
}
collect('root',schema);
for (const [key,node] of Object.entries(defs)) collect(key,node);

// Only translate entries whose schema description is still in Chinese.
function descriptionFor(name, node, en) {
  if (!en || !/\p{Script=Han}/u.test(node.description)) return node.description;
  const translation = {
    list_contains:'Check whether a list contains the value of another field. Set `expected` to false to forbid it.',
    same_length:'Require the selected lists in one record to have equal lengths.',
    unique_across_lists:'Detect repeated members across lists in the same group.'
  }[name];
  if (!translation) throw Error('Missing English schema description: ' + name);
  return translation;
}

export function reference(en) {
  const group = (kind,names) => [en?'Task | Identifiers':'任务 | 配置标识','--- | ---',
    ...catalogRows(en,kind,names).map(row=>row.join(' | '))];
  const lines = [en ? '## Export types' : '## 导出类型', '', ...group('exports',ids),
    '',en?'## Built-in validators':'## 内置校验器','',...group('validators',rules),'',
    en?'## Validator placement':'## 校验器声明位置'];
  for (const key of ['fieldValidator','tableValidator'])
    lines.push('', '**' + key + '** — ' + defs[key].oneOf.map(ref).join(', '));
  lines.push('',exportExamples(en));
  for (const [name, node] of blocks) {
    lines.push('', '## ' + name, '');
    if (node.description) lines.push(descriptionFor(name, node, en), '');
    lines.push(en ? 'Key | Type or options | Required | Schema default' : '键 | 类型或选项 | 静态必填 | Schema 默认值','--- | --- | --- | ---');
    for (const [key,v] of Object.entries(node.properties)) {
      const required = node.required?.includes(key);
      lines.push([`\`${key}\``,type(v).replaceAll('|','\\|'),required ? (en?'Yes':'是') : '—',
        'default' in v ? '`'+JSON.stringify(v.default)+'`' : '—'].join(' | '));
    }
    if (node.anyOf?.every(option => option.required))
      lines.push('', (en?'Require at least one group: ':'至少提供一组：') + node.anyOf.map(o=>o.required.join(' + ')).join(' / '));
  }
  return lines.join('\n');
}
export function validatorCatalog() {
  return ['fieldValidator', 'tableValidator'].map(key => {
    const heading = key === 'fieldValidator' ? 'Field rules' : 'Table and record rules';
    const rows = defs[key].oneOf.map(ref).map(name => {
      const description = descriptionFor(name, defs[name], true);
      if (!description) throw Error('Missing validator description: ' + name);
      return '| `' + name + '` | ' + description.replaceAll('|','\\|') + ' |';
    });
    return ['### ' + heading, '', '| Rule | What it checks |', '| --- | --- |', ...rows].join('\n');
  }).join('\n\n');
}

export const inventory = {
  blocks: Object.fromEntries([...blocks].map(([k,v])=>[k,Object.keys(v.properties)])),
  rules, generatorNames: ids, generators: generators.length
};

// Select published contracts by heading, without matching sample headings inside fences.
function select(source, pattern) {
  let keep = false;
  return md.lexer(source).filter(token => {
    if (token.type === 'heading' && token.depth === 2) keep = pattern.test(token.text);
    return keep;
  }).map(token=>token.raw).join('').trim();
}
const selections = {
  '03-': ['工程、数据来源、目标与编辑器', /^3\./],
  '04-': ['表、字段类型、外键与覆盖', /^(4\.([2-9]|1[0-4]) |整数选型)/],
  '05-': ['按目标过滤与校验数据', /^5\.([1-9]|11) /],
  '06-': ['导出任务、代码生成与 CLI 命令参考', /^6\.[1-9] /],
  '08-': ['资源引用、路径检查与清单', /^8\.[3-9] /],
  '09-': ['内置校验器与条件规则', /^9\.([5-9]|1[012789]|2[01]) /],
  '10-': ['生成与阅读校验报告', /^10\.([3-8]|13) /],
  '11-': ['生成表结构和关系文档', /^11\.([34589]) /],
};
function readerExample(lang, file, starts) {
  const lines = read('tests/fixtures/standard_project/harness/' + file).split('\n').map(s => s.trim());
  const excerpt = starts.map(start => {
    const line = lines.find(s => s.startsWith(start));
    if (!line) throw Error('Missing runtime example in ' + file + ': ' + start);
    return line;
  });
  return ['```' + lang, ...excerpt, '```'].join('\n');
}

export function userSource(name, source) {
  source = manualDownloads(source);
  if (name.endsWith('/runtime-integration.md')) return source
    .replace('<!-- consumer-commands -->', () => ['```sh',...consumerCommands,'```'].join('\n'))
    .replace('<!-- csharp-reader -->', () => readerExample('csharp', 'csharp/Program.cs', [
      'var data = GameData.Load(loader)', 'Check(ReferenceEquals(data.Quests', 'Check(data.Items.GetById(2001)?.Name ==', 'Check(data.Items.GetById(2001)?.Rarity('
    ]))
    .replace('<!-- typescript-reader -->', () => readerExample('ts', 'typescript/runtime_check.ts', [
      'const item = data.items.getById(2001)', 'const cost = data.quests.getById(5001)', 'if (!cost || cost.lookupItemId'
    ]))
    .replace('<!-- lua-reader -->', () => readerExample('lua', 'lua/runtime_check.lua', [
      'local config = require(', 'local items = config.items()', 'local item = assert(items.get_by_id(2001)', 'assert(items.get_by_id(404)'
    ]))
    .replace('<!-- kotlin-reader -->', () => readerExample('kotlin', 'kotlin/KotlinCheck.kt', [
      'val data = C.GameData.load', 'val ore = checkNotNull', 'check(ore.name ==', 'val absent:', 'check(absent =='
    ]))
    .replace('<!-- java-reader -->', () => readerExample('java', 'java/RuntimeCheck.java', [
      'ReferenceGameConfig.GameData data =', 'check(data.getItems().getById(2001).rarity(', 'check(data.getQuests().getById(5002).getCosts()[1].lookupItemId('
    ]))
    .replace('<!-- cpp-reader -->', () => readerExample('cpp', 'cpp/runtime_check.cpp', [
      'config_forge_runtime::BinaryFsRuntimeDataLoader loader(data_dir)', 'cfg::GameData data =', 'const auto* quest = data.Quests()', 'const cfg::ItemsRow* item = data.Items()'
    ]));
  if (name.endsWith('/editing.md')) return source.replace(/<!-- review -->.*?<!-- \/review -->/s, () => walkthrough(false));
  if (name.endsWith('/errors.md')) return source.replace('<!-- diagnostics -->', () => dictionary(false));
  if (name.endsWith('/parameters.md')) return source.replace('<!-- reference -->', () => reference(false));
  const choice = selections[name.slice(0,3)];
  if (name.startsWith('09a-')) return annotateRecipes(name,source.split('## 诊断与回归验证')[0]);
  if (name.startsWith('09b-')) return annotateRecipes(name,source);
  if (!choice) return source;
  const [title, pattern] = choice;
  let body = select(source, pattern);
  if (!body) throw Error('Missing user sections for ' + name);
  body = body.replace(/^> 编号说明：.*$/gm,'')
    .replace(/^测试断言优先级固定为：.*$/gm,'')
    .replace(/^.*未来需要 snapshot 测试.*$/gm,'')
    .replace('### 3.5.2 依赖分支编排原则','### 3.5.2 多任务共用数据与相对路径')
    .replace('## 10.3 入口设计','## 10.3 如何生成报告')
    .replace('## 11.3 Export Task 设计','## 11.3 如何配置文档导出');
  if (name.startsWith('03-')) body = source.slice(source.indexOf('## 文件导入'),source.indexOf('## 文档导航')) + body;
  if (name.startsWith('06-')) body = expandOptions(body)
    .replace(/^参数：$/m, '### 构建参数')
    .replace(/^执行行为：$/m, '### 构建执行顺序')
    .replace(/推荐语言 API 草案：[^]*?(?=#### 6\.2\.1\.2)/, '')
    .replace(/### 6\.2\.2 [^]*?(?=## 6\.3 )/, '')
    .replace(/### 验收场景[^]*?(?=## 6\.9 )/, '');
  if (name.startsWith('09-')) body = '先用 `config-forge validators list` 查可用规则。查看[按游戏场景选规则](09b-validator-recipes.md)、[列表和跨表规则](09a-validator-extensions.md)、[组合覆盖](09c-expected-groups.md)和[参数表](../Manual/parameters.md)。\n\n' + body;
  if (name.startsWith('06-')) body = commandReference(false)+'\n\n'+body;
  return '# ' + title + '\n\n' + body + '\n';
}

export function highlights(en, data, href) {
  const hits = data.incoming['2001'];
  const tables = new Set(hits.map(hit => hit.table)).size;
  const cards = [
    ['Editing', en ? 'Who uses this item?' : '改道具会影响哪些表？',
      en ? `Trace all ${hits.length} references to Iron Ore across ${tables} client tables before changing a quest cost.` :
        `修改任务消耗前，先查出客户端 ${tables} 张表里对铁矿石的 ${hits.length} 处引用。`,'quest-5001'],
    ['Parameters', en ? 'What can I check?' : '哪些错误能提前发现？',
      en ? `Use ${rules.length} built-in validators to catch duplicate skills, bad loot weights and quest cycles.` :
        `用 ${rules.length} 个内置校验器检查技能重复、掉落权重错误和任务循环依赖等问题。`,en?'built-in-validators':'内置校验器'],
    ['Target-Validation', en ? 'Why does only the client fail?' : '为什么只有客户端报错？',
      en ? 'See how filtering out a server-only skin breaks an item reference on the client.' :
        '道具引用的外观仅服务端可见。看看客户端筛选数据后，哪条引用失效了。',en?'filter-rows-and-fields-by-target':'52-exportview-过滤规则']
  ];
  return '<div class="proofLinks">' + cards.map(([key,title,body,anchor]) => {
    const link = href(key);
    return `<a href="${link}${link.startsWith('#')?'-':'#'}${anchor}"><strong>${title} ↗</strong>${body}</a>`;
  }).join('') + '</div>';
}

function resultTable({headers,rows}) {
  return `<table class="measurements"><thead><tr><th>${headers.join('</th><th>')}</th></tr></thead><tbody>${rows.map(row=>
    '<tr>'+row.map((cell,i)=>`<td data-label="${headers[i]}">${cell}</td>`).join('')+'</tr>').join('')}</tbody></table>`;
}

export function evidence(en) {
  const report = measurements(en);
  const {comparison, method, setup, commands, game, micro} = report;
  const max = Math.max(...comparison.workloads.flatMap(row=>row.timesMs));
  const chart = comparison.workloads.map(({label,timesMs})=>
    `<section><h3>${label}</h3>${timesMs.map((time,i)=>
      `<div class="duration"><span>${comparison.headers[i+1]}</span><strong>${time.toFixed(2)} ms</strong>
        <div aria-hidden="true"><i style="width:${(100*time/max).toFixed(2)}%"></i></div></div>`).join('')}</section>`).join('');
  return `<h2>${en?'Build performance':'构建性能'}</h2>
    <p>${comparison.caption}</p>
    <div class="benchChart">${chart}</div>
    <aside class="measureNote">
      <div><b>${en?'Setup':'测试环境'}</b>${setup}</div>
    </aside>
    <details class="excelDetail"><summary>${en?'Excel results, memory and throughput':'Excel 明细、内存与吞吐量'}</summary>
      <p class="measureNote">${method}</p>${resultTable(report)}</details>
    ${[game,micro].map(group=>`<details class="benchGroup"><summary>${group.title}</summary>
      <p class="measureNote">${group.note}</p>${resultTable(group)}</details>`).join('')}
    <details><summary>${en?'Reproduce from the source checkout':'从源码复测'}</summary>
    <pre>cargo build --release --locked
${commands.join('\n')}
cargo bench --locked --manifest-path tools/microbench/Cargo.toml --benches</pre>
    <a href="https://github.com/watsonsong/ConfigForge/blob/main/docs/Tech/build-benchmarks.md#更新公开样本">${en?'Method and samples':'复测方法与采样记录'} ↗</a></details>`;
}
