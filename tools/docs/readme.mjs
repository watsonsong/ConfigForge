import { exportExamples } from './catalog-examples.mjs';
import { englishRecipes, catalogRows } from './catalog.mjs';
import { sourceCommands } from './cli-commands.mjs';
import { ci } from './downloads.mjs';
import { readFileSync, writeFileSync } from 'node:fs';
import { landingCfs, swordCsv, swordCommand, swordRead, sourceFile } from './game-cases.mjs';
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
  const commands = [swordCommand, swordRead('lua')].join('\n');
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
    t('准备 Rust 和 Python 3.9+，在含 `Cargo.toml` 的仓库根目录运行。脚本从手册提取 DSL 与 CSV，在临时目录验证导出、越界和恢复。有 Lua 时还会运行[生成代码的查询示例](tools/distribution/cases/read_sword.lua)。',
      'With Rust and Python 3.9+, run these commands beside `Cargo.toml` in the repository root. The script extracts the DSL and CSV into a temporary directory and tests export, rejection and recovery. With Lua installed it also runs the [generated lookup](tools/distribution/cases/read_sword.lua).'),
    '```sh\ncargo build --locked\npython3 tools/distribution/try_sword.py\n```',
    t('预期看到 `PASS Iron Sword 1001`。没有账号也可以[下载源码](https://github.com/watsonsong/ConfigForge/archive/refs/heads/main.zip)后解压试用。',
      'Look for `PASS Iron Sword 1001`. You can also [download the source ZIP](https://github.com/watsonsong/ConfigForge/archive/refs/heads/main.zip) without signing in and extract it first.'),
    '### '+t('下载 CLI 和示例','Download the CLI and examples'),
    t('登录 GitHub，打开 [main 的成功构建]('+ci+')。查看成功运行摘要的 **Ready / 可试用** 清单，同时下载 `config-forge-dev-<sha>-<平台>` 和 `config-forge-dev-<sha>-examples`。缺少清单、目标平台、附件过期或没有账号时可[直接从源码试用]('+source+')。',
      'Sign in to GitHub and pick a successful [main CI run]('+ci+'). Check the **Ready** list in its summary. Download `config-forge-dev-<sha>-<platform>` and `config-forge-dev-<sha>-examples` from that run. If the list or platform is missing, artifacts expired or you cannot sign in, [try the source checkout]('+source+').'),
    t('按操作系统和 CPU 选择平台包，解开两份附件及其中的归档，将 CLI 所在目录加入 PATH。进入含 `examples.json` 的目录，核对 `config-forge --version` 与清单版本。有正式版后可从[同一版本](https://github.com/watsonsong/ConfigForge/releases)取平台包和示例包。',
      'Choose the build for your OS and CPU. Unpack both artifacts and the archives inside. Add the CLI directory to PATH. Beside `examples.json`, match `config-forge --version` to its version. For stable builds, take both archives from [one release](https://github.com/watsonsong/ConfigForge/releases).'),
    t('接入游戏工程时，从同一次 CI 或同一版本 Release 下载 `config-forge-<version>-runtime.zip`。核对 `runtime.json` 的 version 与 CLI 版本，按[接入步骤](tools/distribution/cases/README.md)验证 C# 或 C++。只跑示例无需另装 Runtime。',
      'For game integration, download `config-forge-<version>-runtime.zip` from the same CI run or release. Match the version in `runtime.json` to the CLI and follow the [C# or C++ integration steps](tools/distribution/cases/README.md). The examples run independently.'),
    t('先导出。退出成功后，若清单 `readers` 含 `cases/read_sword.lua` 且已安装 Lua 5.3+，再执行第二行。','Export first. Run the second line only after success, with Lua 5.3+ and `cases/read_sword.lua` listed in `readers`.'),
    '```sh\n'+commands+'\n```',
    t('没有 Lua 或旧包不含 Lua 脚本时，若清单含 `cases/read_sword.py`，用 ','Without Lua or its script, if `cases/read_sword.py` is listed, run ')+code(swordRead('py'))+
      t(' 验证 JSON。更早版本请按随包手册操作。',' to verify JSON. For older packages follow the bundled manual.'),
    '### '+t('查错和下一步','Troubleshooting and next steps'),
    table([t('任务','Task'),t('入口','Start here')],[
      [t('查错误码','Look up an error'), t('下载 '+manual+' 原文件并打开，按 `Ctrl/⌘ + K`，粘贴 '+error+'。修复后重新预检。','Use **Download raw file** on '+manual+', open it and select English. Press `Ctrl/⌘ + K` and paste '+error+'. Fix the value and preview again.')],
      [t('查引用','Find references'),t('在手册搜索 `refs`，查看哪些表引用铁矿石 2001。','Search the manual for `refs` to find uses of Iron Ore 2001.')],
      [t('运行游戏案例','Run game examples'),t('在含 `examples.json` 的解压目录按[案例说明](tools/distribution/cases/README.md)运行。','Follow the [case guide](tools/distribution/cases/README.md) in the extracted folder containing `examples.json`.')],
      [t('编辑 .cfs','Edit .cfs files'),t('同一次 CI 提供 [VS Code](editors/vscode/README.md) 和 [Zed](editors/zed/INSTALL.md) 插件，请搭配同版 CLI。','Get the [VS Code](editors/vscode/README.md) or [Zed](editors/zed/INSTALL.md) extension and CLI from the same CI run.')]
    ]),
    '<details>\n<summary>'+t('源码用户：预检标准工程并反查铁矿石','Source checkout · preview the standard project and find uses of Iron Ore')+'</summary>\n\n'+
      t('在含 `Cargo.toml` 的仓库根目录运行。去掉第一行的 `--dry-run` 可生成客户端文件。','Run at the repository root containing `Cargo.toml`. Remove `--dry-run` from the first line to write client files.')+
      '\n\n```sh\n'+sourceCommands.join('\n')+'\n```\n\n</details>',
    '## '+t('内置校验器','Built-in validators'),
    t('按任务选择规则，点击规则名查看配置示例。','Choose a rule by task. Each rule links to a configuration example, a failing input and a fix.'),
    table([t('检查内容','What to check'),checks],catalogRows(en,'validators',inventory.rules,true)),
    t('用 `config-forge validators list` 核对本机版本，用 `config-forge validators describe range` 查看一条规则的参数。',
      'Run `config-forge validators list` to check your build or `config-forge validators describe range` for one rule’s parameters.'),
    '## '+t('导出类型','Export types'),
    table([t('用途','Use'),exports],catalogRows(en,'exports',inventory.generatorNames,true)),
    t('在 DSL 的 `target` 中使用这些标识，例如 `export json { output = "out"; }`。详见 [DSL 导出配置](docs/Manual/dsl.md#选择目标并导出)。',
      'Use these identifiers inside a DSL `target`, for example `export json { output = "out"; }`. See the [DSL export example](docs/Manual/dsl.md#选择目标并导出) (Chinese).'),
    '## '+t('构建性能','Build performance'),
    intro,
    table(headers,rows),
    '<sub>'+setup+' · '+method+' ['+sampleLabel+']('+archive+') · ['+
      t('复测方法','Method')+'](docs/Tech/build-benchmarks.md#更新公开样本)</sub>',
    '### '+game.title,
    table(game.headers,game.rows),
    '<sub>'+game.note+' ['+sampleLabel+']('+paired+')</sub>',
    '<details>\n<summary>'+micro.title+'</summary>\n\n'+micro.note+'\n\n'+table(micro.headers,micro.rows)+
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
      ...(en?['## Validator recipes',englishRecipes(true)]:[]),exportExamples(en)].join('\n\n')+'\n';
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
