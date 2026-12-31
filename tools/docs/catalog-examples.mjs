import { readFileSync } from 'node:fs';
import { parse } from 'smol-toml';

// Only the localized teaching notes live here. Use the exact recipe declarations
// from Design and the complete client export blocks from the standard project.
export const fixes = {
  arithmetic:'50,000 per level × 100,000 levels exceeds u32. Correct a unit error to 5,000 per level for a total of 500,000,000.',
  at_least_one:'Both item quantity and coins are missing. Set coins to 10. Supplying both is also valid.',
  color:'A team color has red = 12. Raise it to 20 to meet the channel minimum.',
  compare:'A purchase of 12 exceeds the row limit of 10. Reduce the amount to 10.',
  continuous:'Levels 1 and 3 leave a gap. Insert level 2 to restore a continuous sequence.',
  cross_table_compare:'A pack of 12 exceeds the referenced item stack limit of 10. Split it into stacks of 10 and 2.',
  date_range:'The start and end resolve to the same instant in different time zones. Move the end one hour later.',
  exactly_one:'Both coins and item quantity are set. Clear coins and keep the quantity. Clearing both also fails.',
  foreign_key:'A reward points to an existing item with enabled = false. Reference an enabled item instead.',
  fragment_presence:'One instance activates equipment and stack. Remove stack from that piece of equipment.',
  interval_coverage:'Ranks 2–100 leave rank 1 uncovered. Extend the first tier down to 1.',
  list_length:'Six units exceed the party limit. Keep five to meet the allowed size of 1–5.',
  max_depth:'A crafting chain has seven edges. Remove accidental intermediate dependencies to bring its depth down to five.',
  monotonic:'XP by level is 100, 120, 110. Change the third value to 130 to restore increasing order.',
  mutually_exclusive:'Both coins and item quantity are present. Keep only coins. Both may also be absent.',
  no_cycle:'Quest 1 requires 2 and 2 requires 1. Remove the second edge to break the cycle.',
  no_gap:'[1,10) and [11,20) omit 10. Start the second tier at 10.',
  no_isolated:'Talent 8 has no incoming or outgoing edge. Connect it to its intended prerequisite.',
  no_overlap:'Events [8,12) and [11,14) overlap. Start the second event at 12.',
  placeholder:'The source has {count} and the translation has {num}. Use {count} once in each.',
  range:'A critical chance of 125 exceeds 100 percent. If the input was per mille, convert it to 12.5 percent for a decimal field.',
  reachable:'Stage 8 cannot be reached from entrance 1. Add a route from a reachable stage to 8.',
  regex:'Boss-A contains capitals and a hyphen. Rename the asset to boss_a.',
  required_when:'The reward is enabled but has no amount. Supply an amount of 1.',
  string_length:'A 33-character title exceeds the cap. Shorten the displayed title to 32 characters.',
  sum:'Loot weights 40, 30, 20 total 90. Change the last weight to 30 to reach 100.',
  unique_within_list:'Skills [7,8,7] repeat the first skill. Replace the last entry with 9.',
  vector:'Offset (80,80,0) has length greater than 100. Use (60,80,0) for length 100.',
  weighted_sum:'In one pool (amount, weight) pairs (10,20) and (5,20) yield 300. Change 5 to 7 to reach 340 without dividing by total weight.',
  same_length:'Three goods have only two original and sale prices. Add the missing pair of prices so all lengths are three.',
  list_contains:'Set 42 contains [7,42]. Remove 42 from its own parts list to satisfy expected = false.',
  unique_across_lists:'For item 8, [CN,JP] and [JP,US] both price JP. Remove JP from the second row.',
  group_count:'A class has weapons but no default. Mark exactly one weapon as the default for that class.',
  symmetric_relation:'A excludes B but B does not exclude A in the same match. Add A to the exclusion list of B.'
};

// Paths relative to each configured output directory. Validate them with
// the same client build used by check-cli.mjs.
const outputs = {
  angelscript_unreal:['ClientTables.as','预览脚本类型和唯一键查询，需自行提供行数据。','Preview script types and unique lookups with caller-supplied rows.'],
  json:['items.json','用 JSON 解析器读取 rows，按 id 查找 1001。','Parse rows and find item 1001 by id.'],
  bin:['items.bin','将二进制目录交给 C++ 或 C# 加载器，按主键查询道具。','Pass the binary directory to the C++ or C# loader and look up an item by key.'],
  messagepack:['items.msgpack','用 MessagePack 解码器解包道具表，检查首条记录。','Use a MessagePack decoder to inspect the first record of the item table.'],
  lua_table:['reference_game_config/items.lua','把输出目录加入 Lua 搜索路径，用 require("reference_game_config").items().get_by_id(1001) 读取铁剑。','Add the output directory to the Lua module path. Read the sword with require("reference_game_config").items().get_by_id(1001).'],
  rust:['reference_game_config.rs','作为模块编译，提供全局翻译函数，再通过 GameData 查询道具。','Compile as a module, provide the global translation function and query items through GameData.'],
  cpp:['reference_game_config.hpp','将头文件与配套 .cpp 加入工程，用二进制加载器构造 GameData。','Compile the companion .cpp, include the header and load GameData with the binary loader.'],
  cpp_unreal:['reference_game_config.h','将 .h 和 .cpp 放入 Unreal 模块，按模块名配置导出宏后编译。','Add the header and .cpp to the Unreal module. Set its API macro before compiling.'],
  csharp:['reference_game_config.cs','把生成文件和运行时加入项目，使用 GameData.Load 加载客户端数据。','Include the generated file and runtime in the project. Load client data with GameData.Load.'],
  python:['client_config.py','加载 JSON、bin 或 MessagePack 后调用 data.items.get_by_id(2001)。','Load JSON, bin or MessagePack and call data.items.get_by_id(2001).'],
  go:['config_gen.go','使用 Go Runtime 加载并调用 Items().ByID(2001)。','Load with the Go runtime and call Items().ByID(2001).'],
  gdscript:['game_config.gd','用 Godot 加载生成脚本和配套读取器。','Load the generated script and matching reader in Godot.'],
  typescript:['reference_game_config.ts','提供配置的翻译模块，编译生成文件并调用 getById 查询。','Provide the configured translation module, compile the generated file and query with getById.'],
  java:['ReferenceGameConfig.java','按 package 放置源文件，编译后用 getItems().getById(1001) 读取道具。','Compile under the configured package. Use getItems().getById(1001) to read the sword.'],
  gettext_pot:['reference_game_config.pot','把模板合并到各语言 PO，保留上下文和来源。','Merge into each locale’s PO file and preserve context and source references.'],
  asset_manifest:['client_assets.json','读取资源清单和来源位置，交给打包工具收集资源。','Read asset paths and source locations for the packager. The manifest does not copy assets.'],
  schema_doc:['items.md','从 index.md 打开道具表字典，核对字段类型和约束。','Follow the item link from index.md to inspect field types and constraints.'],
  validation_report:['validation.html','用浏览器打开报告，按表定位问题，再修复源数据。','Open the report in a browser, locate the affected table and fix the source data.']
};
const project = readFileSync(new URL('../../tests/fixtures/standard_project/ConfigForge.toml',import.meta.url),'utf8').replaceAll('\r\n','\n');
export const artifacts = new Map();
const client = project.split(/^\[\[targets\]\]/m).find(block=>/^name = "client"$/m.test(block));
for (const block of client.split(/^\[\[targets\.exports\]\]/m).slice(1)) {
  const text = '[[targets.exports]]'+block.trimEnd();
  const {type,output} = parse(text).targets.exports[0];
  if (artifacts.has(type)) continue;
  const [file,zh,en] = outputs[type];
  artifacts.set(type,{text,path:output+'/'+file,zh,en});
}
export function exportExamples(en) {
  const intro = en ?
    'Run the client target once from the extracted examples directory. Each block below is already in `standard/ConfigForge.toml`. Paths are relative to `standard/`. Each task corresponds to an `export` inside a DSL `target`.' :
    '在解压的示例包根目录运行一次客户端构建。以下配置已包含在 `standard/ConfigForge.toml` 中，产物路径相对 `standard/`。每项对应 DSL 的 `target` 内一条 `export` 任务。';
  return [en?'## Export examples':'## 导出示例',intro,
    '```sh\nconfig-forge --project standard/ConfigForge.toml --target client\n```',
    ...[...artifacts].map(([id,a])=>['### export `'+id+'`','```toml\n'+a.text+'\n```',
      (en?'Output':'产物')+' · `'+a.path+'`\n\n'+(en?a.en:a.zh)].join('\n\n'))].join('\n\n');
}
