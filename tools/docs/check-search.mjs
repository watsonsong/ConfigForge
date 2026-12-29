import assert from 'node:assert/strict';
import { diagnostics } from './diagnostics.mjs';
import { searchIndex } from './reader.mjs';

// Use real chapter rows so a renamed heading cannot silently lose its rank.
export function checkSearch(rows,lang) {
  const find = searchIndex(rows);
  const start = performance.now();
  for (const {code} of diagnostics) {
    for (const query of [code, 'items.csv:3 ['+code+'] check item_id']) {
      assert.equal(find(query)[0]?.row[2],code,lang+' '+query);
    }
  }
  const tasks = [
    ['删道具影响哪些表','editing'],['Which tables reference an item?', 'editing'],
    ['空池漏检','group-coverage'],['Why was an empty pool missed?', 'group-coverage'],
    ['权重总和不对','validators'],['经验等级','index-cookbook'],
    ['--dry-run','cli'],['starter_item_ids','data-model'],['C++ 读取','runtime'],
    ['改完表游戏里还是旧数据','quick-start'],['Game still shows old data','quick-start'],
    ['客户端隐藏','target-validation'],['外键不存在','errors']
  ];
  for (const [query,page] of tasks) assert(find(query).slice(0,3).some(hit=>hit.row[0].startsWith(lang+'/'+page+'/')),lang+' '+query);
  console.log(lang+' search, '+rows.length+' entries, '+(performance.now()-start).toFixed(1)+' ms for '+(diagnostics.length*2+tasks.length)+' queries');
}
