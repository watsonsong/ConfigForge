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
  if (name.endsWith('/runtime-integration.md')) return source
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
  return '# ' + title + '\n\n' + body + '\n';
}

export function highlights(en, data, href) {
  const hits = data.incoming['2001'];
  const tables = new Set(hits.map(hit => hit.table)).size;
  const cards = [
    ['Editing', en ? `${hits.length} references in ${tables} tables` : `${tables} 张表 · ${hits.length} 处引用`,
      en ? 'Trace Iron Ore to the affected CSV rows before deleting it.' : '删掉铁矿石前，查到受影响的 CSV 行。'],
    ['Group-Coverage', en ? `${rules.length} built-in validators` : `${rules.length} 种内置校验器`,
      en ? 'Find empty loot pools that a weight sum misses.' : '发现权重求和漏检的空掉落池。'],
    ['Runtime', en ? `${inventory.generators} export types` : `${inventory.generators} 种导出类型`,
      en ? 'Resolve a quest cost in C# or C++ with generated readers.' : '用生成的 C# 或 C++ 代码查出任务消耗。']
  ];
  return '<div class="proofLinks">' + cards.map(([key,title,body]) =>
    `<a href="${href(key)}"><strong>${title} ↗</strong>${body}</a>`).join('') + '</div>';
}

export function measurements(en) {
  const bench = JSON.parse(read('tools/docs/benchmark.json'));
  const median = values => {
    if (values.length !== 6 || values.some(n => !Number.isFinite(n) || n <= 0)) throw Error('Bad benchmark samples');
    return values.slice(1).sort((a,b)=>a-b)[2].toFixed(2);
  };
  const rows = ['heavy','multi'].map(key => {
    const samples = bench.samples[key];
    const name = key === 'heavy' ? (en ? 'Keys, references, group sums + JSON' : '主键、外键、分组求和与 JSON') :
      'JSON + bin + MessagePack + Rust + TypeScript';
    return [name, median(samples[1]) + ' s', median(samples[4]) + ' s'];
  });
  const words = en ? ['Build measurements','Export types','Validators','Workload','Serial','4 workers',
    'Release build, median CLI wall time after one warm-up and five measured runs. Includes writing output. JSON digests matched. Local measurements only.',
    'Reproduce from the source checkout','Samples'] :
    ['实际构建耗时','导出类型','内置校验器','构建内容','串行','4 线程',
    'Release 构建，预热一次后取五次 CLI 总耗时中位数，含写盘。不同并发度的 JSON 摘要一致。仅代表本机样例。',
    '从源码复测','采样记录'];
  const setup = `${bench.cpu} · ${bench.platform.split('-').slice(0,2).join(' ')} · ${bench.revision} · ${bench.tables} × ${bench.rows} ${en?'CSV rows':'行 CSV'}`;
  return {rows, words, setup, rowCount:bench.tables * bench.rows};
}

export function evidence(en) {
  const {rows, words, setup} = measurements(en);
  return `<h2>${words[0]}</h2>
    <p>${inventory.generators} ${words[1]} · ${rules.length} ${words[2]}</p>
    <table><thead><tr><th>${words[3]}</th><th>${words[4]}</th><th>${words[5]}</th></tr></thead><tbody>${rows.map(row=>'<tr><td>'+row.join('</td><td>')+'</td></tr>').join('')}</tbody></table>
    <aside class="measureNote">
      <div><b>${en?'Setup':'测试环境'}</b>${setup}</div>
      <div><b>${en?'Method':'测量方式'}</b>${words[6]}</div>
    </aside>
    <details><summary>${words[7]}</summary><pre>cargo build --release --locked
python3 tools/benchmark.py heavy --jobs 1 4 --repeat 6 --verify-json
python3 tools/benchmark.py multi --jobs 1 4 --repeat 6 --verify-json</pre>
    <a href="https://github.com/watsonsong/ConfigForge/blob/main/tools/docs/benchmark.json">${words[8]} ↗</a></details>`;
}
