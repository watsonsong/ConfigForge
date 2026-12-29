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
  const site = 'https://watsonsong.github.io/ConfigForge/' + t('zh-CN','en') + '/';
  const [id,name,attack] = swordCsv.split('\n')[1].split(',');
  const field = landingCfs.match(/attack: [^;]+;/)[0];
  const query = sourceFile('read_sword.lua').match(/^local sword = .+$/m)[0];
  if (!query.endsWith('get_by_id('+id+')') || !landingCfs.includes('export lua_table') ||
      !landingCfs.includes('export json')) throw Error('Check README against the sword project');
  const lookup = code(query);
  const result = code('sword.attack') + ' → **' + attack + '**';
  const error = '[`field.range_violation`](' + site + 'errors/#fieldrange_violation)';
  const {rows,words,setup,rowCount} = measurements(en);
  const exports = inventory.generators + t(' 种导出类型',' export types');
  const checks = inventory.rules.length + t(' 个内置校验器',' built-in validators');
  const commands = [swordCommand, swordRead('lua')].join('\n');
  for (const ext of ['lua','py']) {
    if (!swordRead(ext).endsWith(' '+attack)) throw Error('Wrong example attack in '+ext+' command');
  }
  return [
    '**['+exports+']('+site+'runtime/)** · **['+checks+']('+site+'validators/)**' +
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
    t('从同一个 [Release](https://github.com/watsonsong/ConfigForge/releases) 下载平台包和 `config-forge-<version>-examples.zip`，将 CLI 加入 PATH。在示例包根目录运行，第二行需要 Lua 5.3+。',
      'Get the CLI and `config-forge-<version>-examples.zip` from the same [release](https://github.com/watsonsong/ConfigForge/releases). Put the CLI on PATH and run from the examples root. The second line needs Lua 5.3+.'),
    '```sh\n'+commands+'\n```',
    t('没有 Lua？用 ','Without Lua, run ')+code(swordRead('py'))+t(' 验证 JSON。',' to check the JSON. ')+
      '['+t('完整 DSL 和错误演示','Full DSL and validation walkthrough')+']('+site+'quick-start/) · ['+
      t('查看 Lua 读取脚本','Lua reader')+'](tools/distribution/cases/read_sword.lua)',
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
