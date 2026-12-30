import { examples as examplesUrl } from './downloads.mjs';
import { readFileSync } from 'node:fs';
import { swordCommand } from './game-cases.mjs';

// Build the guide from the public commands documented in Design 06. This
// works before Cargo builds the CLI. docs:cli checks each parser against --help.
const read = path => readFileSync(new URL('../../'+path,import.meta.url),'utf8').replaceAll('\r\n','\n');
const rust = ['cli.rs','cli/review.rs','cli/validators.rs'].map(file=>read('src/'+file)).join('\n');
const sword = swordCommand.split(' ').slice(1);
const editing = read('docs/Manual/editing.md');
export const sourceCommands = ['--project','refs --project'].map(prefix=>{
  const line = editing.split('\n').find(s=>s.startsWith('cargo run -- '+prefix+' tests/fixtures/standard_project/') &&
    s.includes('--target client') && (prefix.startsWith('refs') || s.endsWith('--dry-run')));
  if (!line) throw Error('Missing standard project walkthrough in editing.md');
  return line;
});
const refs = sourceCommands[1].replace('tests/fixtures/standard_project/','standard/').split(' ').slice(3);
const standard = refs.slice(1,refs.indexOf('--table'));
const snapshot = file => ({args:['snapshot',...sword],file});
const current = 'sword-current.json';
const before = 'sword-before.json';
const steps = {
  doctor: [
    '检查导出环境。用 --target 选择一个目标，或用 --all-targets 检查全部。正常时看到 `[PASS]` 和工程路径。省略 --scope export 还会探测运行时工具链。要校验每行数据，再对相同目标执行 --dry-run。',
    'Select one --target or use --all-targets. Look for `[PASS]` and the project path. Omit --scope export to probe runtime tools too. To validate the rows, follow up with a --dry-run build for the same target.',
    {args:['doctor',...standard,'--scope','export']}
  ],
  refs: [
    '在 `standard/` 标准工程中查铁矿石 2001 的直接引用。必填 --target、--table 和 --key。预期四处，包括 quests.csv 第 3 行。复合主键按索引顺序重复 --key。每次只查一个目标，空结果不保证其他目标也没有引用。',
    'In the `standard/` project expect four direct uses of Iron Ore 2001, including quests.csv row 3. Supply --target, --table and --key. Repeat --key in index order for a composite key. Check each target separately.',
    {args:refs}
  ],
  snapshot: [
    '用 --target 选择单个目标，保存可见记录和引用。在 tables.items.rows 中查找 1001。每张集合表需要可见主索引，因此这里使用铁剑工程。快照包含完整数据，请限制访问。',
    'Select one --target. Find key 1001 in tables.items.rows. Each collection needs a visible primary index, so use the sword project here. Keep the snapshot private because it contains full record values.',
    snapshot(current)
  ],
  diff: [
    '--baseline 和 --current 必须使用相同目标、标签及主键定义。连续运行应看到 changed 为 false。要观察真实差异，先运行第一行，将 sword/items.csv 的攻击力从 15 改为 16，再运行后两行。检查 changes 后恢复 15。有差异时默认仍返回 0，加 --fail-on-change 则返回 1。',
    'Match target, tags and key definitions in --baseline and --current. Running all lines unchanged gives changed=false. For a real change, run line one, edit attack from 15 to 16 in sword/items.csv, then run the remaining lines. Inspect changes and restore 15. Differences return 0 by default or 1 with --fail-on-change.',
    snapshot(before), snapshot(current), {args:['diff','--baseline',before,'--current',current,'--depth','4']}
  ],
  impact: [
    '从快照按层反查铁剑。原始单表没有引用方，impact.references 为空。可按下方步骤添加掉落表再运行，检查引用来源。--depth 限制反查层数（默认 8，范围 1–64），truncated 表示还有未展开的边。复合键重复 --key，单例表省略。',
    'Trace incoming links from the sword snapshot. The original one-table project gives an empty impact.references array. Add the drop table below and repeat to see the source. --depth limits hops (1–64, default 8). Check truncated for unvisited edges. Repeat --key for composite keys and omit it for object tables.',
    snapshot(current), {args:['impact','--current',current,'--table','items','--key','1001','--depth','4']}
  ],
  validators: [
    '列出内置校验器，再查看 range 的参数与示例。list 可用 --scope field、record 或 table 筛选。--format 可选 human、json 或 markdown。无需加载工程。',
    'List the rules and inspect the parameters and example for range. Filter list with --scope field, record or table. Choose human, json or markdown with --format. No project is required.',
    {args:['validators','list']},{args:['validators','describe','range']}
  ],
  schema: [
    '输出工程配置的 JSON Schema，查看 definitions。按输入文档改用 meta、validator、yaml-project 或 yaml-meta。无需加载工程，CFS 编辑请使用语言服务。',
    'Look for definitions in the project schema. Other document types are meta, validator, yaml-project and yaml-meta. No project is required. For CFS use the language server.',
    {args:['schema','project']}
  ],
  fmt: [
    '格式化单个 CFS 文件。--check 只检查，格式不符或无法安全格式化时返回非零。',
    'Format one CFS file in place. --check leaves the file untouched and fails on differences or invalid syntax.',
    {args:['fmt',sword[1]]}, {args:['fmt','--check',sword[1]]}
  ],
  lsp: [
    '单次检查已保存的铁剑工程。正常时 JSON 中 diagnostics 为空，校验失败返回 1。--index-data 生成含路径和数据的本地索引。--stdio 由编辑器启动，会持续等待协议消息。三种模式互斥。',
    'Check the saved sword project once. Expect an empty diagnostics array and exit 0. Validation errors return 1. --index-data emits a local index with paths and values. Editors start --stdio and keep the session open for protocol messages. Choose one mode.',
    {args:['lsp','--check-project',sword[1]]}
  ]
};

function optionsIn(body) {
  return [...body.matchAll(/#\[arg\(\s*long\b([^]*?)\)\]\s*(?:pub\(super\) )?(\w+):\s*([\w<>]+)/g)]
    .map(([,attr,field,type])=>{
      const flag = '--'+(attr.match(/^ = "([^"]+)"/)?.[1] || field.replaceAll('_','-'));
      const usage = type==='bool' ? flag : flag+' <'+field.toUpperCase()+'>';
      return {flag,usage};
    });
}
const loading = optionsIn(rust.split('struct LoadOptions {')[1].split('\n}')[0]);
export const commands = Object.entries(steps).map(([name,[zh,en,...examples]])=>{
  const definition = rust.split('bin_name = "config-forge '+name+'"')[1].split('\n}')[0];
  const about = definition.match(/about = "([^"]+)"/)[1];
  const options = optionsIn(definition);
  if (definition.includes('loading:')) options.push(...loading);
  if (name==='validators') options.push(...optionsIn(rust.split('enum Action {')[1].split('\n}')[0]));
  return {name,zh,en,about,options,flags:options.map(o=>o.flag),examples};
});

// Reuse the DSL lesson to show a nonempty reverse lookup on the same sword.
export const drops = read('docs/Manual/dsl.md').match(/collection drops \{[^]*?\n\}/)[0];
export const dropCsv = 'pool_id,entry_id,item_id,weight\n1,1,1001,100\n';
const code = text => '`'+text+'`';
const fence = (lang,text) => '```'+lang+'\n'+text.trimEnd()+'\n```';
const line = ({args,file}) => 'config-forge '+args.join(' ')+(file?' > '+file:'');

export function commandReference(en) {
  const t = (cn,us) => en ? us : cn;
  const sections = ['## '+t('子命令速查','Command reference'),
    commands.map(({name})=>'['+code(name)+'](#config-forge-'+name+')').join(' · '),
    t('在含 `examples.json` 的示例包副本中运行。先核对 `config-forge --version`。带 `>` 的命令会覆盖同名文件，请使用支持 UTF-8 重定向的终端。只在前一条命令成功后继续。',
      'Run from a copy of the examples folder containing `examples.json`. Check `config-forge --version` first. Commands with `>` overwrite files of the same name. Use a shell with UTF-8 redirection and stop on failure.')];
  for (const {name,zh,en:english,about,options,examples} of commands) {
    sections.push('### config-forge '+name,
      (en ? about+'. '+english : zh).replace(/--[a-z-]+/g,code),
      ...(examples.some(e=>e.args.includes('--project') || e.args.includes('--check-project')) ?
        [t('运行目录为[示例包](', 'Run in the [examples folder](')+examplesUrl+
          t(')解压后含 `examples.json` 的目录。',') beside `examples.json`.')] : []),
      fence('sh',examples.map(line).join('\n')),
      t('帮助','Help')+' · '+code('config-forge '+name+' --help')+
        (options.length ? '\n\n'+t('可用参数','Options')+' · '+options.map(o=>code(o.usage)).join(' · ') : ''));
    if (name==='impact') sections.push(
      t('在新副本中将下列定义追加到 `sword/ConfigForge.cfs`，把 CSV 保存为 `sword/drops.csv`。重新执行上面两行，预期 `drops` 的第 2 行引用了铁剑。',
        'In a fresh copy append this declaration to `sword/ConfigForge.cfs` and save the CSV as `sword/drops.csv`. Repeat both commands above. Expect a reference from row 2 of the drops table.'),
      fence('cfs',drops),fence('csv',dropCsv));
  }
  return sections.join('\n\n');
}
