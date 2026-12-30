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
const generators = registry.rows.map(row => row.slice(0,2).map(c => c.text));
const ids = generators.flat().flatMap(cell => [...cell.matchAll(/`([^`]+)`/g)].map(m=>m[1]));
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
  const lines = [en ? '## Export types' : '## 导出类型', '', en ? 'Type | Alias' : '标识 | 别名', '--- | ---',
    ...generators.map(row => row.join(' | ')), '', en ? '## Validator placement' : '## 校验器声明位置'];
  for (const key of ['fieldValidator','tableValidator'])
    lines.push('', '**' + key + '** — ' + defs[key].oneOf.map(ref).join(', '));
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
  if (name.startsWith('09a-')) return source.split('## 诊断与回归验证')[0];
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
    ['Editing', en ? `${hits.length} references in ${tables} tables` : `${tables} 张表 · ${hits.length} 处引用`,
      en ? 'Keep Iron Ore for other uses. Quest 5001 now consumes Health Herb in Lua.' : '保留其他铁矿石引用，Lua 读回任务 5001 的新消耗药草。'],
    ['Group-Coverage', en ? `${rules.length} built-in validators` : `${rules.length} 种内置校验器`,
      en ? 'Find empty loot pools that a weight sum misses.' : '发现权重求和漏检的空掉落池。'],
    ['Runtime', en ? `${inventory.generators} export types` : `${inventory.generators} 种导出类型`,
      en ? 'Resolve a quest cost in C# or C++ with generated readers.' : '用生成的 C# 或 C++ 代码查出任务消耗。']
  ];
  return '<div class="proofLinks">' + cards.map(([key,title,body]) =>
    `<a href="${href(key)}${key==="Editing" ? (href(key).startsWith("#") ? "-" : "#")+"quest-5001" : ""}"><strong>${title} ↗</strong>${body}</a>`).join('') + '</div>';
}

export function measurements(en) {
  const {archive,runs,baseline,candidate} = JSON.parse(read('tools/docs/benchmark.json'));
  const bench = JSON.parse(read(archive));
  const count = value => value.toLocaleString('en-US');
  const size = bytes => (bytes/2**20).toFixed(1)+' MiB';
  const duration = ms => ms < 100 ? ms.toFixed(1)+' ms' : (ms/1000).toFixed(2)+' s';
  const parallel = bench.jobs+(en?' workers':' 线程');
  const headers = en ? ['Excel rows','Build','Previous','Optimized','Previous RSS','Optimized RSS','Output'] :
    ['Excel 行数','构建','优化前','优化后','原峰值 RSS','现峰值 RSS','产物大小'];
  const col = name => bench.columns.indexOf(name);
  function stats(sample, version) {
    const data = sample.samples.filter(row=>row[col('version')]===version && row[col('sample')]!==bench.warmup_sample);
    if (data.length!==5 || new Set(data.map(row=>row[col('sample')])).size!==5 ||
        (version===candidate && sample.phase==='rebuild' && data.some(row=>row[col('reused_runtime_files')]!==sample.artifacts)))
      throw Error('Check Excel samples and output reuse in '+sample.run);
    function series(name) {
      const numbers = data.map(row=>row[col(name)]).sort((a,b)=>a-b);
      if (numbers.some(n=>!Number.isFinite(n) || n<=0)) throw Error('Invalid Excel '+name);
      return numbers;
    }
    const times = series('wall_ms');
    return {time:duration(times[2]),range:duration(times[0])+'–'+duration(times[4]),rss:size(series('peak_rss_bytes')[2])};
  }
  const rows = [];
  let largest;
  for (const run of runs) {
    let first;
    for (const phase of ['new','rebuild']) {
      const sample = bench.comparisons.find(c=>c.run===run && c.phase===phase && c.case==='xlsx');
      if (!sample || sample.tables!==1 || sample.width!==10 || sample.artifacts!==3 ||
          sample.output_format!=='mixed' || !sample.artifacts_sha256 ||
          (first && (first.artifacts_sha256!==sample.artifacts_sha256 || first.rows!==sample.rows)))
        throw Error('Expected matching three-format Excel outputs for '+run);
      first ??= sample;
      const before = stats(sample,baseline), after = stats(sample,candidate);
      const label = phase==='new' ? (en?'First export':'首次导出') : (en?'Unchanged':'无改动重建');
      rows.push([count(sample.rows),label,before.time,after.time,before.rss,after.rss,size(sample.artifact_bytes)]);
      if (phase==='new' && (!largest || sample.rows>largest.rows)) largest = {rows:sample.rows,...after};
    }
  }
  const {rows:rowCount,time:excelTime,range} = largest;
  const intro = en ?
    `With ${parallel}, the first export of ${count(rowCount)} Excel rows to JSON, binary and MessagePack took a median of ${excelTime} (range ${range}). Unchanged builds reuse all three files.` :
    `${parallel}将 ${count(rowCount)} 行 Excel 首次导出为 JSON、二进制和 MessagePack，耗时中位数 ${excelTime}，五轮范围 ${range}。无改动重建复用全部三个文件。`;
  const method = en ?
    'One generated XLSX sheet with 10 integer columns, no formulas or styles. Release CLI startup through publication. Median time and peak RSS over five runs after one warm-up. All three outputs matched across versions.' :
    '生成的单工作表 XLSX，每行 10 列整数，无公式和样式。Release 版从 CLI 启动计至发布完成，预热一次后取五轮耗时和峰值 RSS 的中位数。三种产物跨版本摘要一致。';
  const digest = bench.binary_sha256[candidate].slice(0,12);
  const setup = `${bench.cpu} · ${bench.platform} · ${bench.baseline} → ${en?'Dev build':'开发版'} SHA-256 ${digest}…`;
  return {headers, rows, intro, method, setup, archive, sampleLabel:en?'Samples':'采样记录',
    rowCount, excelTime, parallel, jobs:bench.jobs};
}

export function evidence(en) {
  const {headers, rows, intro, method, setup, jobs, rowCount, sampleLabel} = measurements(en);
  return `<h2>${en?'Build performance':'构建性能'}</h2>
    <p>${inventory.generators} ${en?'export types':'导出类型'} · ${rules.length} ${en?'validators':'内置校验器'}</p>
    <p>${intro}</p>
    <table class="measurements"><thead><tr><th>${headers.join('</th><th>')}</th></tr></thead><tbody>${rows.map(row=>
      '<tr>'+row.map((cell,i)=>`<td data-label="${headers[i]}">${cell}</td>`).join('')+'</tr>').join('')}</tbody></table>
    <aside class="measureNote">
      <div><b>${en?'Setup':'测试环境'}</b>${setup}</div>
      <div><b>${en?'Method':'测量方式'}</b>${method}</div>
    </aside>
    <details><summary>${en?'Reproduce from the source checkout':'从源码复测'}</summary>
    <p>${en?'Set BASELINE to the previous release-mode CLI and build the candidate locally.':'将 BASELINE 指向优化前的 Release 可执行文件，在本地编译待测版。'}</p>
    <pre>cargo build --release --locked
python3 tools/benchmark_projects.py --xlsx --rows ${rowCount} --jobs ${jobs} --rebuild --baseline-binary "$BASELINE"</pre>
    <a href="https://github.com/watsonsong/ConfigForge/blob/main/docs/Tech/build-benchmarks.md#更新公开样本">${sampleLabel} ↗</a></details>`;
}
