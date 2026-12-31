import { recipeIndex } from './diagnostics.mjs';
import { exportExamples } from './catalog-examples.mjs';
import { englishRecipes, catalogRows } from './catalog.mjs';
import { overview, readers, supportMarkdown } from './journey.mjs';
import { result as review } from './review.mjs';
import { ci } from './downloads.mjs';
import { readFileSync, writeFileSync } from 'node:fs';
import { landingCfs, swordCsv, swordCommand, swordRead, sourceFile, trialCommand } from './game-cases.mjs';
import { inventory, measurements } from './reference.mjs';
import { benchmarkMarkdown } from './measurements.mjs';

const start = '<!-- generated:sword · npm run docs:build --prefix tools/docs -->';
const end = '<!-- /generated:sword -->';
const code = value => '`' + value + '`';
const table = (header, rows) => [header, header.map(()=>'---'), ...rows]
  .map(row=>'| ' + row.join(' | ') + ' |').join('\n');

function showcase(en) {
  const t = (zh,us) => en ? us : zh;
  const manual = '[index.html](docs/Manual/html/index.html)';
  const source = t('#从源码试用铁剑','#try-the-sword-from-source');
  const [id,name,attack] = swordCsv.split('\n')[1].split(',');
  const field = landingCfs.match(/@range\([^)]*\)\s+attack: [^;]+;/)[0];
  const query = sourceFile('read_sword.lua').match(/^local sword = .+$/m)[0];
  if (!query.endsWith('get_by_id('+id+')') || !landingCfs.includes('export lua_table') ||
      !landingCfs.includes('export json')) throw Error('Check README against the sword project');
  const error = code('CF_VALIDATION_RANGE_VIOLATION');
  const report = measurements(en);
  const {headers,rows,method,archive,game,micro,paired,sampleLabel} = report;
  const exports = inventory.generators + t(' 种导出类型',' export types');
  const checks = inventory.rules.length + t(' 个内置校验器',' built-in validators');
  const commands = [swordCommand, swordRead('py')].join('\n');
  for (const ext of ['lua','py']) {
    if (!swordRead(ext).endsWith(' '+attack)) throw Error('Wrong example attack in '+ext+' command');
  }
  return [
    supportMarkdown(en),
    overview(en).example,
    t('**[从源码试用]('+source+')**　[下载 CLI 和示例](#下载-cli-和示例)　[English](README.md)',
      '**[Try from source]('+source+')**　[Download CLI and examples](#download-the-cli-and-examples)　[简体中文](README.zh-CN.md)'),
    '## ' + t('一把铁剑，从表格到游戏','One iron sword, from spreadsheet to game'),
    t('铁剑的 CSV 记录是 '+code([id,name,attack].join(','))+'。用 ConfigForge DSL（`.cfs`）限制攻击力范围，并按道具 ID 建索引。',
      'Start with the CSV row '+code([id,name,attack].join(','))+'. Use ConfigForge DSL (`.cfs`) to set the attack range and index items by ID.'),
    '```cfs\n'+field+'\n'+landingCfs.match(/primary unique index [^;]+;/)[0]+'\n```',
    t('把 '+name+' 的攻击力填成 **150**，校验会定位到 CSV 第 2 行并报 '+error+'。改回 **'+attack+'**，即可导出 `items.json` 和 Lua 模块。',
      'Set the attack of '+name+' to **150** and validation flags CSV row 2 with '+error+'. Restore **'+attack+'** to export `items.json` and a Lua module.'),
    '```lua\n'+query+'\nprint(sword.attack)  -- '+attack+'\n```',
    '### '+t('从源码试用铁剑','Try the sword from source'),
    t('用 Rust 和 Python 3.9+ 在[源码](https://github.com/watsonsong/ConfigForge/archive/refs/heads/main.zip)根目录运行，无需登录。',
      'Run at the root of the [source ZIP](https://github.com/watsonsong/ConfigForge/archive/refs/heads/main.zip) with Rust and Python 3.9+. No sign-in required.'),
    '```sh\ncargo build --locked\npython3 tools/distribution/try_sword.py\n```',
    t('看到 `PASS Iron Sword 1001` 即已验证导出、报错和修复。安装 Lua 后还会运行生成的查询代码。',
      '`PASS Iron Sword 1001` confirms export, rejection and recovery. With Lua installed, the script also checks the generated lookup.'),
    '### '+t('下载 CLI 和示例','Download the CLI and examples'),
    t('登录 GitHub，从[成功构建]('+ci+')的 **Ready** 清单下载同一提交的平台包和 `examples`。解开两层归档，将 CLI 加入 PATH。附件过期时可[从源码试用]('+source+')。',
      'Sign in to GitHub. From the **Ready** list of [one successful build]('+ci+'), download your platform and `examples`. Unpack both layers and add the CLI to PATH. Expired artifacts? [Use the source]('+source+').'),
    t('在 `examples.json` 所在目录核对 `config-forge --version`，再导出并读回铁剑（Python 3.9+）。',
      'Match `config-forge --version` to `examples.json`. In that directory, export the sword and read it back with Python 3.9+.'),
    '```sh\n'+commands+'\n```',
    t('**从单表到关联查询**　以下示例各用一个新目录。Lua 读取改表副本，C# 和 C++ 分别验证原始工程。',
      '**From one row to related tables**　Each command uses a fresh directory. Lua reads the edited copy. C# and C++ each verify the original project.'),
    table([t('任务','Task'),t('在示例包运行','Run in the examples package'),t('预期结果','Expected result')],[
      ['['+t('任务','Quest')+' '+review.quest+'](tools/distribution/cases/README.md#quest-5001--任务改表) · Lua 5.3+',code(trialCommand('review')),review.runtime.slice(1).join(' · ')],
      ...readers.map(r=>[r.label+' · '+r.requires,code(r.command),code('PASS '+r.id)+' · '+review.change.before+' Iron Ore'])
    ]),
    t('接入自己的工程时，另取同版 `runtime`，按[独立接入步骤](tools/distribution/cases/README.md#use-the-standalone-runtime--验证独立运行时包)替换读取器。',
      'For your own game, get the matching `runtime` and follow the [standalone integration steps](tools/distribution/cases/README.md#use-the-standalone-runtime--验证独立运行时包).'),
    '### '+t('查错和下一步','Troubleshooting and next steps'),
    t('下载 '+manual+' 原文件，按 `Ctrl/⌘ + K` 搜索 '+error+' 或 `refs`。编辑 `.cfs` 可使用 [VS Code](editors/vscode/README.md) 或 [Zed](editors/zed/INSTALL.md)。',
      'Download the raw '+manual+', open it and select English. Press `Ctrl/⌘ + K` to find '+error+' or `refs`. Edit `.cfs` in [VS Code](editors/vscode/README.md) or [Zed](editors/zed/INSTALL.md).'),
    '## '+t('构建性能','Build performance'),
    benchmarkMarkdown(report),
    '<details>\n<summary>'+t('Excel 明细、真实工程与 Criterion 微基准','Excel results, game project and Criterion benchmarks')+'</summary>',
    table(headers,rows),
    '<sub>'+method+' ['+sampleLabel+']('+archive+') · ['+
      t('复测方法','Method')+'](docs/Tech/build-benchmarks.md#更新公开样本)</sub>',
    '### '+game.title,
    table(game.headers,game.rows),
    '<sub>'+game.note+' ['+sampleLabel+']('+paired+')</sub>',
    '### '+micro.title+'\n\n'+micro.note+'\n\n'+table(micro.headers,micro.rows)+
      '\n\n['+t('微基准方案与命令','Benchmark setup and commands')+'](docs/Tech/build-benchmarks.md#criterion-微基准)\n\n</details>',
    '## '+t('核心能力','Features'),
    table([t('任务','Task'),t('示例与参考','Examples and reference')],[
      [t('创建第一张表','Create a table'),t('[快速开始](docs/Manual/README.md)','[Sword project](tools/distribution/cases/README.md#sword--铁剑)')],
      [t('删除道具前查引用','Check references before deleting an item'),t('[策划改表](docs/Manual/editing.md#策划改表)','[Quest 5001](tools/distribution/cases/README.md#quest-5001--任务改表)')],
      [t('检查取值、权重和任务依赖','Check values, loot weights and quest dependencies'),'['+checks+']('+t('#内置校验器','#built-in-validators')+')'],
      [t('选择数据格式与生成代码','Choose data formats and generated code'),'['+exports+']('+t('#导出类型','#export-types')+')'],
      [t('按语言接入游戏','Integrate with a game'),t('[运行时示例](docs/Manual/runtime-integration.md)','[Runtime examples](tools/distribution/cases/README.md#use-the-standalone-runtime--验证独立运行时包)')+
        ' · ['+t('Java / Kotlin 按需读取、服务端快照与性能','Java / Kotlin readers, server snapshots and benchmarks')+'](docs/Tech/kotlin-plan.md#jvm-readers)'+
        ' · ['+t('查询能力矩阵','Query support')+'](docs/Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)']
    ]),
    '## '+t('内置校验器','Built-in validators'),
    '<details>\n<summary>'+t('按任务查看校验规则与修复示例','Browse validation rules and fixes by task')+'</summary>',
    table([t('检查内容','What to check'),checks],catalogRows(en,'validators',inventory.rules,true)),
    t('[按错误码查规则与修复方法](docs/Manual/catalog.zh-CN.md#按错误码查规则)','[Find a rule and fix by error code](docs/Manual/catalog.en.md#diagnostics-by-rule)'),
    '</details>',
    '## '+t('导出类型','Export types'),
    '<details>\n<summary>'+t('按用途查看导出配置与读取示例','Browse export and loading examples by task')+'</summary>',
    table([t('用途','Use'),exports],catalogRows(en,'exports',inventory.generatorNames,true)),
    '</details>'
  ].join('\n\n');
}

export function technicalReport() {
  const {intro, setup, method, headers, rows, game, micro} = measurements(false);
  return ['### 本轮公开测量',setup,intro,table(headers,rows),method,
    '### '+game.title,game.note,table(game.headers,game.rows),
    '### '+micro.title,micro.note,table(micro.headers,micro.rows)].join('\n\n');
}

// Only the marked region belongs to the generator. Preserve all other edits.
export function updateReadmes(check) {
  const tech = new URL('../../docs/Tech/build-benchmarks.md',import.meta.url);
  const body = readFileSync(tech,'utf8').replaceAll('\r\n','\n');
  const region = /<!-- generated:measurements -->[\s\S]*?<!-- \/generated:measurements -->/g;
  if (body.match(region)?.length!==1) throw Error('Missing or duplicate benchmark markers');
  const updated = body.replace(region, ()=>'<!-- generated:measurements -->\n\n'+technicalReport()+'\n\n<!-- /generated:measurements -->');
  if (body!==updated) {
    if (check) throw Error('Stale '+tech.pathname);
    writeFileSync(tech,updated);
  }
  for (const en of [true,false]) {
    const book = new URL('../../docs/Manual/catalog.'+(en?'en':'zh-CN')+'.md',import.meta.url);
    const content = ['<!-- Generated by npm run docs:build. Edit tools/docs/catalog-examples.mjs and the source fixtures. -->',
      en?'# ConfigForge examples':'# ConfigForge 示例',
      ...(en?['## Validator recipes',englishRecipes(true)]:[]),recipeIndex(en),exportExamples(en)].join('\n\n')+'\n';
    let current;
    try { current = readFileSync(book,'utf8').replaceAll('\r\n','\n'); }
    catch (err) { if (err.code!=='ENOENT') throw err; }
    if (current!==content) {
      if (check) throw Error('Stale '+book.pathname);
      writeFileSync(book,content);
    }
    const file = new URL(en?'../../README.md':'../../README.zh-CN.md',import.meta.url);
    const source = readFileSync(file,'utf8').replaceAll('\r\n','\n');
    const before = source.split(start), after = source.split(end);
    if (before.length!==2 || after.length!==2 || !before[1].includes(end))
      throw Error('Missing or duplicate README markers in '+file.pathname);
    const next = before[0]+start+'\n\n'+showcase(en)+'\n\n'+end+after[1];
    if (source===next) continue;
    if (check) throw Error('Stale '+file.pathname+' · run npm run docs:build --prefix tools/docs');
    writeFileSync(file,next);
  }
}
