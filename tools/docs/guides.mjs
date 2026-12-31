import { walkthrough } from './review.mjs';
import { runtimeLanguages, supportMarkdown } from './journey.mjs';
import { commandReference } from './cli-commands.mjs';
import { optionReference } from './cli-reference.mjs';
import { cfsExample } from './cfs.mjs';
import { repo } from './downloads.mjs';
import { consumerCommands, landingCfs, swordCsv, swordCommand, swordRead, scenarios, sourceFile, pageName } from './game-cases.mjs';
import { dictionary } from './diagnostics.mjs';
import { englishRecipes } from './catalog.mjs';
import { reference, validatorCatalog } from './reference.mjs';
import { readFileSync } from 'node:fs';
import { Marked } from 'marked';

const md = new Marked();
const fence = (lang, text) => '```' + lang + '\n' + text + '\n```';
const read = name => readFileSync(new URL('../../docs/Manual/' + name, import.meta.url), 'utf8').replaceAll('\r\n', '\n');

export function guides(pages, labData, site) {
  const fixture = 'https://github.com/watsonsong/ConfigForge/tree/main/tests/fixtures/standard_project/';
  const source = key => pages.get(key).source;
  function code(key, lang, contains) {
    const token = md.lexer(source(key)).find(t => t.type === 'code' && t.lang === lang && t.text.includes(contains));
    if (!token) throw Error('Missing shared example ' + key + ': ' + contains);
    return token.text;
  }
  const tasks = ['Task','---','Read offline','Validate or export','Try game examples','Integrate your game','Edit in Zed','Edit in VS Code','Use an agent'];
  const packages = md.lexer(source('Quick-Start')).find(t=>t.type==='table' && t.raw.includes('runtime.zip'));
  const downloadTable = packages.raw.trim().split('\n').map((line,i)=>
    i===0 ? '| Task | Download | After extraction |' : line.replace(/^\| [^|]+\|/, '| '+tasks[i]+' |'));
  if (downloadTable.length!==tasks.length) throw Error('Update English package tasks');
  const checks = code('Quick-Start', 'sh', 'standard/ConfigForge.toml');
  const build = checks.split('\n')[0].replace(' --dry-run', '');
  const editing = code('Editing', 'bash', 'config-forge refs');
  const first = text => code('First-Project', 'bash', text);
  const exports = code('Engine-Mappings', 'toml', 'name = "unity_csharp"').split('[[targets.exports]]');
  function engineExport(name) {
    const block = exports.find(part => part.trimStart().startsWith('name = "' + name + '"'));
    if (!block) throw Error('Missing engine export ' + name);
    return fence('toml', '[[targets.exports]]' + block.split('[[targets]]')[0].trimEnd());
  }
  const fixtureText = path => readFileSync(new URL('../../tests/fixtures/' + path, import.meta.url), 'utf8')
    .replaceAll('\r\n', '\n').trim();
  const gameplay = fixtureText('standard_project/meta/gameplay.toml');
  function excerpt(text, start, end) {
    const a = text.indexOf(start);
    const b = text.indexOf(end, a + start.length);
    if (a < 0 || b < 0) throw Error('Missing English example ' + start);
    return fence('toml', text.slice(a,b).replace(/^desc = .*\n/gm,'').trim());
  }
  const snippets = {
    productOverview: supportMarkdown(true),
    languageSupport: runtimeLanguages.map(({label,anchors})=>'['+label+'](#'+anchors[1]+')').join(' · '),
    commands: commandReference(true), buildOptions: optionReference(true),
    workbook: fence('toml',code('First-Project','toml','game.xlsx')),
    questKind: excerpt(gameplay, '[[enums]]', '[[enums]]'),
    questCost: excerpt(gameplay, '[[structs]]', '[[structs.fields]]\nname = "scope"'),
    questField: excerpt(gameplay, '[[tables.fields]]\nname = "costs"', '[[tables.fields]]\nname = "quest_id"'),
    questRules: excerpt(gameplay, '[[tables.validators]]\nkind = "no_cycle"', '# '),
    poolRule: excerpt(gameplay, '[[tables.validators]]\nkind = "sum"', '[[tables.validators]]'),
    coverageRule: excerpt(fixtureText('pool_counts.toml'), '[[tables.foreign_keys]]', 'report='),
    parents: fence('csv', fixtureText('pool_counts/pools.csv')),
    details: fence('csv', fixtureText('pool_counts/entries.csv')),
    coverageRun: fence('sh', 'config-forge --project cases/coverage/ConfigForge.toml --target client --dry-run'),
    xpRows: fence('csv', ['class_id,level,min_exp', ...labData.levels.filter(r=>r.class_id===2)
      .map(r => [r.class_id,r.level,r.min_exp].join(','))].join('\n')),

    unityExport: engineExport('unity_csharp'), unrealExport: engineExport('unreal_cpp'),
    fullRelease: '[matching release](https://github.com/watsonsong/ConfigForge/releases/latest)',
    readSwordLua: fence('sh', swordRead('lua')),
    readSword: fence('sh', swordRead('py')),
    readPrice: fence('sh', code('Quick-Start','sh','cases/read_sword.lua 15 80')),
    readChanged: fence('sh', code('Quick-Start','sh','cases/read_sword.py 16')),
    yamlCheck: fence('sh', code('Quick-Start','sh','yaml/ConfigForge.yaml')),
    editorCheck: fence('sh', code('Quick-Start','sh','editor/ConfigForge.cfs')),
    downloadTable: downloadTable.join('\n'), buildLink: '[one build]('+repo+'/releases/latest)',
    consumerCommands: fence('sh',consumerCommands.join('\n')),
    runtimeDownload: '[Download the sword and runtime examples](' + site + 'game-systems.zip)',
    validatorCatalog: validatorCatalog(),
    caseLinks: scenarios.map(([id,s]) => '- [' + s.en[0] + '](' + site + 'en/' + id + '/)').join('\n'),
    showcase: fence('sh', first('standard/Validators.toml')),
    ...Object.fromEntries([
      ['csharp','csharp','GameData'], ['cpp','cpp','GameData'], ['typescript','ts','lookupItemId'],
      ['lua','lua','items.get_by_id(404)'], ['java','java','ReferenceGameConfig.GameData'],
      ['kotlin','kotlin','val ore = checkNotNull']
    ].flatMap(([reader,lang,needle]) => [
      [reader + 'Run', fence('sh', code('Runtime', 'sh', 'cases/run.py ' + reader + ' --output demo-'))],
      [reader + 'Read', fence(lang, code('Runtime', lang, needle))]
    ])),
    runtimeOrigin: fence('toml', code('Runtime', 'toml', 'name = "origin"')),
    runtimeRefs: fence('sh', code('Runtime', 'bash', '--table loot_pools')),
    runtimeSource: '[Standard project sources](' + fixture + 'harness/)',
    swordPath: '[Export with CFS](' + site + 'en/quick-start/) → [DSL reference](' + site + 'en/dsl/)',
    swordCsv: fence('csv',swordCsv), swordCfs: fence('cfs',landingCfs), swordBuild: fence('sh',swordCommand),
    ...Object.fromEntries(['defaults','enum Rarity','collection drops','rules {','target client'].map((part,i) =>
      ['dsl'+i, fence('cfs',code('DSL','cfs',part))])),
    cfs: fence('cfs', cfsExample),
    reference: reference(true), diagnostics: dictionary(true),
    recipes: englishRecipes(),
    checks: fence('sh', checks), build: fence('sh', build),
    buildReport: fence('sh', 'cd standard\n' + build.replace('standard/', '') + ' --report html --report-output client-report.html'),
    review: walkthrough(true), editing: fence('sh', editing), dictionary: fence('sh', editing.split('\n')[0]),
    csv: fence('csv', code('First-Project', 'csv', 'Iron Sword')),
    meta: fence('toml', code('First-Project', 'toml', '[[asset_kinds]]').replace(/^desc = .*\n?/gm, '')),
    project: fence('toml', code('First-Project', 'toml', 'client_json_shipping')),
    preview: fence('sh', first('client_json_shipping --scope export') + '\n' + first('client_json_shipping --dry-run'))
  };
  for (const [key, method] of Object.entries({lookup:'get_by_pool_entry',growth:'floor_by_class_exp',
    tickets:'choose_by_pool',exclusion:'choose_unique_by_family',intervals:'iter_active_by_eligible',origins:'drop_entries'}))
    snippets[key] = fence('rust', code('Index-Cookbook', 'rust', method));

  const entries = new Map();
  for (const block of read('english.md').split(/^## /m).slice(1)) {
    const [key, title] = block.split('\n')[0].split(' | ');
    if (!pages.has(key) || !title || entries.has(key)) throw Error('Unknown or duplicate English guide ' + key);
    const body = block.slice(block.indexOf('\n')).trim().replace(/{{(\w+)}}/g, (_, name) => {
      if (name.startsWith('lab_')) return '[Interactive lab (Chinese)](' + site + '#lab-' + name.slice(4) + ')';
      if (!Object.hasOwn(snippets, name)) throw Error('Missing snippet ' + name);
      return snippets[name];
    });
    entries.set(key, {title, body});
  }
  if (entries.size !== pages.size) throw Error('Incomplete English guide catalog');

  const cases = new Map();
  const tables = {class_levels:labData.levels, loot_pools:labData.drops, quests:labData.quests, materials:labData.materials};
  const caseLabs = {inventory:'lookup', targets:'visibility', leveling:'growth', loot:'intervals', quests:'origins'};
  for (const [id, scenario] of scenarios) {
    const {file, row, field, bad, error} = scenario;
    const rows = tables[file];
    const columns = Object.keys(rows[0]);
    const table = [columns.join(' | '), columns.map(() => '---').join(' | '),
      ...rows.map(record => columns.map(k => record[k]).join(' | '))].join('\n');
    const original = rows[row - 3][field];
    if (original === undefined) throw Error('Missing case field ' + field);
    const dual = id === 'targets';
    const pair = {};
    for (const lang of ['en','zh-CN']) {
      const en = lang === 'en';
      const [title, intro, explanation] = scenario[en ? 'en':'zh'];
      const dir = 'demo-' + id + '/' + id;
      const body = [intro, en ? '## Run independently' : '## 独立运行',
        '[' + (en ? 'Download the game examples' : '下载标准工程和案例') + '](' + site + 'game-systems.zip) (ZIP)',
        en ? 'Install the matching config-forge CLI on PATH, Python 3.9+ and Rust 1.85+ with Cargo. Extract the ZIP. Run beside cases/ and standard/ with a new output directory. Cargo may download dependencies on first use.' :
          '安装同版 config-forge CLI 并加入 PATH，准备 Python 3.9+ 和带 Cargo 的 Rust 1.85+。解压后在 cases/ 和 standard/ 所在目录执行，输出目录须尚未创建。首次运行 Cargo 可能联网下载依赖。',
        fence('sh', 'python3 cases/run.py ' + id + ' --output demo-' + id),
        (en ? 'The runner checks the expected error on a copy, restores the CSV, exports Rust and JSON and runs assertions. Expect ' :
          '脚本在副本中验证指定错误，恢复 CSV，再导出 Rust 和 JSON，编译并执行断言。成功时显示 ') + '`PASS ' + id + (en ? '`.' : '`。'),
        '## data/' + file + '.csv', table,
        en ? '## Reproduce and fix the error' : '## 复现与修复',
        (en ? 'CSV line ' : 'CSV 行号 ') + row + ' · `' + field + '` · `' + original + '` → `' + bad + '` → [`' + error + '`](' + site + lang + '/errors/#' + error.toLowerCase().replaceAll('.','') + ') · `failure.json`',
        explanation, en ? '## Export configuration' : '## 导出配置',
        (en ? 'Open the saved project at ' : '打开保留的工程 ') + '`' + dir + (en ? '`. ' : '`。') +
          (en ? 'Play.toml imports the standard schema and validators. Rebuild from this directory after editing.' : 'Play.toml 复用标准工程的表定义和校验规则。改表后在该目录重新导出并验证。'),
        fence('toml',sourceFile('Play.toml')), fence('sh','config-forge --project Play.toml --target play_client' +
          (dual ? ' --target play_server':'') + '\ncargo run' + (dual ? ' --features dual':'')),
        en ? '## Verify generated code at runtime' : '## 验证生成代码与运行结果',
        (en ? 'main.rs loads JSON through the generated reader. The game rules and assertions below live in example.rs.' :
          'main.rs 使用生成的读取器加载 JSON。下面的游戏规则和断言来自 example.rs。'),
        '`out/client/game.rs` · `out/client/json/`' + (dual ? ' · `out/server/game.rs` · `out/server/json/`':''),
        fence('rust',sourceFile('main.rs')), fence('rust',sourceFile(id + '.rs')),
        '[' + (en ? 'Full schema' : '完整表定义') + '](' + fixture + 'meta/) · [' +
          (en ? 'Interactive lab (Chinese)' : '互动实验') + '](' + site + '#lab-' + caseLabs[id] + ')'
      ].join('\n\n');
      pair[lang] = {title, body};
    }
    cases.set(pageName(id), pair);
  }
  return {entries, cases};
}
