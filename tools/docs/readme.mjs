import { recipeIndex } from './diagnostics.mjs';
import { exportExamples } from './catalog-examples.mjs';
import { englishRecipes, catalogRows } from './catalog.mjs';
import { readers } from './journey.mjs';
import { result as review } from './review.mjs';
import { ci } from './downloads.mjs';
import { readFileSync, writeFileSync } from 'node:fs';
import { landingCfs, swordCsv, swordCommand, swordRead, sourceFile, trialCommand } from './game-cases.mjs';
import { inventory, measurements } from './reference.mjs';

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
  const lookup = code(query);
  const result = code('sword.attack') + ' → **' + attack + '**';
  const error = code('CF_VALIDATION_RANGE_VIOLATION');
  const {headers,rows,intro,method,setup,archive,game,micro,paired,sampleLabel,rowCount,excelTime,parallel} = measurements(en);
  const exports = inventory.generators + t(' 种导出类型',' export types');
  const checks = inventory.rules.length + t(' 个内置校验器',' built-in validators');
  const commands = [swordCommand, swordRead('py')].join('\n');
  for (const ext of ['lua','py']) {
    if (!swordRead(ext).endsWith(' '+attack)) throw Error('Wrong example attack in '+ext+' command');
  }
  return [
    '**['+exports+']('+t('#导出类型','#export-types')+')** · **['+checks+']('+t('#内置校验器','#built-in-validators')+')**' +
      ' · **['+rowCount.toLocaleString('en-US')+t(' 行 Excel 首次导出 → 三种格式',' Excel rows → 3 formats on first export')+
      ' · '+excelTime+' ('+parallel+')]('+t('#构建性能','#build-performance')+')**',
    '## ' + t('一把铁剑，从表格到游戏','One iron sword, from spreadsheet to game'),
    table([t('步骤','Step'), t('道具','Item')+' '+id+' · '+name],[
      [t('定义 DSL','Define the DSL'), code(field)+' · '+code(landingCfs.match(/primary unique index [^;]+;/)[0])],
      [t('校验 CSV','Validate CSV'),t('第 2 行将攻击力填为 150，触发 '+error+'，改回 **'+attack+'** 后通过',
        'Setting attack to 150 on row 2 triggers '+error+'. Set attack to **'+attack+'** to pass.')],
      [t('生成数据与代码','Generate data and code'),code('items.json')+' + '+code('game/items.lua')+' · '+t('含主键查询','includes a primary-key lookup')],
      [t('游戏读取','Read in Lua'),lookup+' → '+result]
    ]),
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
    '## '+t('核心能力','Features'),
    t('按目标筛选客户端与服务端数据，在导出前检查引用、资源和跨表规则。[生成代码能力矩阵](docs/Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)',
      'Filter client and server data by target. Check references, assets and cross-table rules before export. [Code generation matrix](docs/Implementation/09-codegen-module-detail-design.md#941-codegen-backend-capability-matrix)'),
    '## '+t('内置校验器','Built-in validators'),
    t('按任务选择规则，点击规则名查看配置示例。','Choose a rule by task. Each rule links to a configuration example, a failing input and a fix.'),
    table([t('检查内容','What to check'),checks],catalogRows(en,'validators',inventory.rules,true)),
    t('[按错误码查规则与修复方法](docs/Manual/catalog.zh-CN.md#按错误码查规则)','[Find a rule and fix by error code](docs/Manual/catalog.en.md#diagnostics-by-rule)'),
    '## '+t('导出类型','Export types'),
    table([t('用途','Use'),exports],catalogRows(en,'exports',inventory.generatorNames,true)),
    '## '+t('构建性能','Build performance'),
    intro+' '+setup,
    '<details>\n<summary>'+t('Excel 明细、真实工程与 Criterion 微基准','Excel results, game project and Criterion benchmarks')+'</summary>',
    table(headers,rows),
    '<sub>'+method+' ['+sampleLabel+']('+archive+') · ['+
      t('复测方法','Method')+'](docs/Tech/build-benchmarks.md#更新公开样本)</sub>',
    '### '+game.title,
    table(game.headers,game.rows),
    '<sub>'+game.note+' ['+sampleLabel+']('+paired+')</sub>',
    '### '+micro.title+'\n\n'+micro.note+'\n\n'+table(micro.headers,micro.rows)+
      '\n\n['+t('微基准方案与命令','Benchmark setup and commands')+'](docs/Tech/build-benchmarks.md#criterion-微基准)\n\n</details>'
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
