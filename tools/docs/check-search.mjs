import { ruleRoutes } from './catalog.mjs';
import { commands } from './cli-commands.mjs';
import { buildFlags } from './cli-reference.mjs';
import assert from 'node:assert/strict';
import { diagnostics } from './diagnostics.mjs';
import { searchIndex } from './reader.mjs';

// Use real chapter rows so a renamed heading cannot silently lose its rank.
export function checkSearch(rows,lang) {
  let count = 0;
  const lookup = searchIndex(rows);
  const find = q => { count++; return lookup(q); };
  const start = performance.now();
  for (const {code} of diagnostics) {
    for (const query of [code, 'items.csv:3 ['+code+'] check item_id']) {
      assert.equal(find(query)[0]?.row[2],code,lang+' '+query);
    }
  }
  for (const {name,key,anchor} of ruleRoutes) {
    const route = lang==='en'?'en/validation-recipes/#'+name:'zh-CN/'+key.toLowerCase()+'/#'+anchor;
    for (const term of [name,'@'+name]) assert.equal(find(term)[0]?.row[0],route,lang+' '+term);
  }
  for (const {flag,usage} of buildFlags) {
    for (const q of [flag,...(usage.includes('<') ? [flag+'=value',flag+' value'] : [])]) {
      assert.equal(find(q)[0]?.row[0],lang+'/cli/#'+flag,lang+' '+q);
    }
  }
  assert.equal(find('items.csv:3 CF_VALIDATION_FOREIGN_KEY --jobs 2')[0]?.row[2],'CF_VALIDATION_FOREIGN_KEY');
  for (const [cn,en,part] of [
    ['改完表游戏里还是旧数据','Game still shows old data',/读回|Read back/],
    ['怎么安装 VS Code 插件','How do I install the VS Code extension?',/在 VS Code 中修复|Install the VS Code/],
    ['Excel 公式没更新','Excel formula results are stale',/使用 XLSX|Read an XLSX/],
    ['客户端隐藏字段','Filter rows on the client',/ExportView 过滤规则|Filter rows and fields/],
    ['怎么设置并发线程数','How many workers can I use?',/^--jobs$/],
    ['如何保护旧文件','How do I prevent overwriting files?',/^--write-mode$/],
    ['报告保存到哪个路径','Where can I save the report?',/^--report-output$/],
    ['怎么限制导入','Restrict imports',/^--restrict-imports$/],
    ['如何隔离输入','Isolate inputs',/^--isolate-inputs$/],
    ['只校验不写文件','Validate without writing files',/^--dry-run$/]
  ]) for (const q of [cn,en]) assert(find(q).slice(0,3).some(hit=>part.test(hit.row[2])),lang+' '+q);
  for (const [pattern,...queries] of [
    [/在 Zed|Install the Zed/,'Zed','安装Zed插件','Zed extension'],
    [/升级版本|Upgrade ConfigForge/,'升级版本','upgrade ConfigForge'],
    [/给铁剑新增|Add a column/,'怎么新增一列','添加字段','how to add a new column'],
    [/使用 XLSX|Read an XLSX/,'公式没更新','formula not updating'],
    [/用 CFS 导出|Export and test/,'铁剑','Iron Sword'],
    [/如何配置文档导出|Configure dictionary/,'导出表字典','publish a table dictionary'],
    [/search paths|Configure asset/,'资源路径','missing icon'],
    [/先确定|Check the query/,'索引查不到','empty index']
  ]) for (const q of queries) assert.match(find(q)[0]?.row[2],pattern,lang+' '+q);
  assert.equal(find('新增字段 --jobs 4')[0]?.row[2],'--jobs');
  assert.equal(find('升级版本 CF_VALIDATION_FOREIGN_KEY')[0]?.row[2],'CF_VALIDATION_FOREIGN_KEY');
  const commandPath = name => lang+'/cli/#config-forge-'+name;
  for (const {name,examples,flags} of commands) {
    for (const q of [name,'config-forge '+name+' --help', 'cargo run -- '+name+' --help',
      ...examples.filter(e=>e.args[0]===name).map(e=>e.args.join(' ')), ...flags.map(f=>name+' '+f)]) {
      assert.equal(find(q)[0]?.row[0],commandPath(name),lang+' '+q);
    }
  }
  for (const flag of new Set(commands.flatMap(c=>c.flags))) {
    const paths = commands.filter(c=>c.flags.includes(flag)).map(c=>commandPath(c.name));
    const offset = Number(buildFlags.some(f=>f.flag===flag));
    const matches = find(flag).slice(offset,offset+paths.length).map(hit=>hit.row[0]);
    assert.deepEqual(matches.sort(),paths.sort(),lang+' '+flag);
  }
  assert.equal(find('config-forge refs --table items CF_VALIDATION_FOREIGN_KEY')[0]?.row[2],'CF_VALIDATION_FOREIGN_KEY');
  assert.equal(find('如何比较两个版本')[0]?.row[0],commandPath('diff'));
  assert.equal(find('compare snapshots')[0]?.row[0],commandPath('diff'));
  for (const q of ['版本比较','version comparison']) assert.equal(find(q)[0]?.row[0],commandPath('diff'));
  for (const q of ['任务 5001 改消耗','change quest 5001 cost']) assert.equal(find(q)[0]?.row[2],'Quest 5001');
  for (const q of ['runtime.zip','runtime.json','--runtime']) assert.match(find(q)[0]?.row[2],/使用 Runtime 包|Use the Runtime package/);
  for (const q of ['下载哪个包','which package should I download']) assert.match(find(q)[0]?.row[2],/选择下载与安装|Choose a download/);
  const tasks = [
    ['Unity 读取','engine-mappings'],['Load data in Unity','engine-mappings'],['Unreal 接入','engine-mappings'],
    ['删道具影响哪些表','editing'],['Which tables reference an item?', 'editing'],
    ['空池漏检','group-coverage'],['Why was an empty pool missed?', 'group-coverage'],
    ['权重总和不对','validators'],['经验等级','index-cookbook'],
    ['--dry-run','cli'],['starter_item_ids','data-model'],['C++ 读取','runtime'],
    ['改完表游戏里还是旧数据','quick-start'],['Game still shows old data','quick-start'],
    ['客户端隐藏','target-validation'],['外键不存在','errors']
  ];
  for (const [query,page] of tasks) assert(find(query).slice(0,3).some(hit=>hit.row[0].startsWith(lang+'/'+page+'/')),lang+' '+query);
  console.log(lang+' search, '+rows.length+' entries, '+(performance.now()-start).toFixed(1)+' ms for '+count+' queries');
}
