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
  const ci = 'https://github.com/watsonsong/ConfigForge/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush';
  const source = t('#从源码试用铁剑','#try-the-sword-from-source');
  const [id,name,attack] = swordCsv.split('\n')[1].split(',');
  const field = landingCfs.match(/attack: [^;]+;/)[0];
  const query = sourceFile('read_sword.lua').match(/^local sword = .+$/m)[0];
  if (!query.endsWith('get_by_id('+id+')') || !landingCfs.includes('export lua_table') ||
      !landingCfs.includes('export json')) throw Error('Check README against the sword project');
  const lookup = code(query);
  const result = code('sword.attack') + ' → **' + attack + '**';
  const error = code('field.range_violation');
  const {rows,words,setup,rowCount} = measurements(en);
  const exports = inventory.generators + t(' 种导出类型',' export types');
  const checks = inventory.rules.length + t(' 个内置校验器',' built-in validators');
  const commands = [swordCommand, swordRead('lua')].join('\n');
  for (const ext of ['lua','py']) {
    if (!swordRead(ext).endsWith(' '+attack)) throw Error('Wrong example attack in '+ext+' command');
  }
  return [
    '**['+exports+']('+t('#核心能力','#features')+')** · **['+checks+']('+t('#查询内置校验器','#browse-built-in-validators')+')**' +
      ' · **['+rowCount.toLocaleString('en-US')+t(' 行校验与 JSON 导出实测',' rows validated and exported to JSON')+
      ' · '+rows[0][2]+' ('+words[5]+')]('+t('#构建性能','#build-performance')+')**',
    '## ' + t('一把铁剑，从表格到游戏','One iron sword, from spreadsheet to game'),
    table([t('步骤','Step'), t('道具','Item')+' '+id+' · '+name],[
      [t('定义 DSL','Define the DSL'), code(field)+' · '+code(landingCfs.match(/primary unique index [^;]+;/)[0])],
      [t('校验 CSV','Validate CSV'),t('第 2 行将攻击力填为 150，触发 '+error+'，改回 **'+attack+'** 后通过',
        'Setting attack to 150 on row 2 triggers '+error+'. Set attack to **'+attack+'** to pass.')],
      [t('生成数据与代码','Generate data and code'),code('items.json')+' + '+code('game/items.lua')+' · '+t('含主键查询','includes a primary-key lookup')],
      [t('游戏读取','Read in Lua'),lookup+' → '+result]
    ]),
    t('**下载试用**　登录 GitHub，打开 [main 的 CI 构建]('+ci+')。选一次成功运行，同时下载 `config-forge-dev-<sha>-<平台>` 和 `config-forge-dev-<sha>-examples`。附件过期或没有账号时可[直接从源码试用]('+source+')。',
      '**Download a build.** Sign in to GitHub and pick a successful [main CI run]('+ci+'). Download `config-forge-dev-<sha>-<platform>` and `config-forge-dev-<sha>-examples` from that run. For expired artifacts or access without an account, [try the source checkout]('+source+').'),
    t('解开两份附件及其中的归档，将 CLI 所在目录加入 PATH。进入含 `examples.json` 的目录，核对 `config-forge --version` 与清单版本。正式版可从[同一版本](https://github.com/watsonsong/ConfigForge/releases)取平台包和示例包。',
      'Unpack both artifacts and the archives inside. Add the CLI directory to PATH. Beside `examples.json`, match `config-forge --version` to its version. For stable builds, take both archives from [one release](https://github.com/watsonsong/ConfigForge/releases).'),
    t('先导出。退出成功后，若清单 `readers` 含 `cases/read_sword.lua` 且已安装 Lua 5.3+，再执行第二行。','Export first. Run the second line only after success, with Lua 5.3+ and `cases/read_sword.lua` listed in `readers`.'),
    '```sh\n'+commands+'\n```',
    t('没有 Lua 或旧包不含 Lua 脚本时，若清单含 `cases/read_sword.py`，用 ','Without Lua or its script, if `cases/read_sword.py` is listed, run ')+code(swordRead('py'))+
      t(' 验证 JSON。更早版本请按随包手册操作。',' to verify JSON. For older packages follow the bundled manual.'),
    '### '+t('从源码试用铁剑','Try the sword from source'),
    t('在源码仓库根目录用 Rust 和 Python 3.9+ 运行。脚本从手册提取 DSL 与 CSV，在临时目录验证导出、越界和恢复。有 Lua 时还会运行[生成代码的查询示例](tools/distribution/cases/read_sword.lua)。',
      'From the repository root with Rust and Python 3.9+, run the following. The script extracts the DSL and CSV into a temporary directory and tests export, rejection and recovery. With Lua installed it also runs the [generated lookup](tools/distribution/cases/read_sword.lua).'),
    '```sh\ncargo build --locked\npython3 tools/distribution/try_sword.py\n```',
    '## '+t('构建性能','Build performance'),
    t('第一组检查主键、跨表引用和各组的数量合计，第二组一次生成三种数据格式和两种语言的代码。',
      'The first workload checks keys, references and group totals. The second emits three data formats and code for two languages in one build.'),
    table(words.slice(3,6),rows),
    '<sub>'+setup+' · '+words[6]+' ['+words[8]+'](tools/docs/benchmark.json)</sub>'
  ].join('\n\n');
}

// Only the marked region belongs to the generator. Preserve all other edits.
export function updateReadmes(check) {
  for (const en of [true,false]) {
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
