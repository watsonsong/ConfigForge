import { examples } from './downloads.mjs';
import { sourceFile } from './game-cases.mjs';

const commands = JSON.parse(sourceFile('review.json'));
const command = key => 'config-forge ' + commands[key];
const shell = (...lines) => ['```sh', ...lines, '```'].join('\n');

export function walkthrough(en) {
  const t = (zh, us) => en ? us : zh;
  return [
    '## Quest 5001',
    t('任务 5001 要把第一笔消耗从铁矿石换成药草。其他任务、初始背包和掉落池仍要用铁矿石，保留道具 2001。',
      'Replace the first cost of quest 5001 with a herb. Keep Iron Ore (2001) for other quests, starter items and loot.'),
    '[' + t('下载游戏案例','Download game examples') + '](' + examples + ') · ' +
      t('准备同版本 CLI、Python 3.9+、Lua 5.3+。在 examples.json 所在目录执行。每次换一个新目录名即可重建基线。',
        'Use the matching CLI, Python 3.9+ and Lua 5.3+. Run beside examples.json. Choose a fresh output directory to repeat the exercise.'),
    shell('python3 cases/run.py review --output ore-review', 'cd ore-review'),
    t('看到 `PASS review` 时，目录里已经是修复版。下面按顺序复盘。手动重做时，先用 `quests-before.csv` 覆盖 `data/quests.csv`，再执行第 1 步。',
      'After `PASS review` the copy contains the fix. To replay the steps below, first copy `quests-before.csv` over `data/quests.csv`.'),
    t('**1 · 保存客户端基线**　快照需要可见主索引。脚本仅在 `Review.toml` 的元数据副本中，给按序号读取的两张名字表复用姓氏表的 `by_value` 索引。前后快照用同一配置。查询、校验和导出沿用原工程。',
      '**1 · Capture the client baseline**　Snapshots need visible primary indexes. Only the metadata copy used by `Review.toml` adds the surname table’s `by_value` index to two ordinal name pools. Use this view for both snapshots and the original project for queries, validation and export.'),
    shell(command('snapshot')+' > before.json'),
    t('**2 · 对照直接引用**　客户端 4 处，服务端 3 处。任务 5002 仅客户端可见。两端都指向 `quests.csv` 第 3 行任务 5001 的 `costs[0].item_id`。',
      '**2 · Compare direct references**　Four client references and three server references. Quest 5002 is client-only. Both targets point to quest 5001 at `quests.csv` row 3, `costs[0].item_id`.'),
    shell(...['client','server'].map(k=>command(k)+' > '+k+'.json')),
    t('**3 · 追踪间接影响**　客户端快照中，任务 5002、5003 把 5001 作为前置任务（`depth = 2`）。5002 也直接消耗铁矿石，统计受影响任务时要去重。影响路径只表示依赖关系。',
      '**3 · Trace indirect impact**　Client quests 5002 and 5003 require 5001 (`depth = 2`). Quest 5002 also uses ore directly. Count it once. An edge indicates a dependency, not a confirmed data change.'),
    shell(command('impact')+' > impact.json'),
    t('**4 · 复现外键错误**　在 `data/quests.csv` 第 3 行的 `costs` 数组中，只把第一项的 `item_id` 从 2001 改成 404。保留奖励和其他行。预期退出码 1，在 `failure.json` 核对 `CF_VALIDATION_FOREIGN_KEY`、行号、字段和当前值。',
      '**4 · Break one foreign key**　In `data/quests.csv` row 3, change only the first `item_id` in `costs` from 2001 to 404. Leave rewards and other rows intact. Expect exit 1. Check `failure.json` for `CF_VALIDATION_FOREIGN_KEY`, row, field and current value.'),
    shell(command('check')+' 2> failure.json'),
    t('**5 · 修复并比较**　把同一项改成 2003，复检应成功。`diff.json` 只有任务 5001 一个字段从 2001 变到 2003。这里比较客户端可见记录，跳过了无效的 404 中间态。',
      '**5 · Repair and compare**　Set that same ID to 2003. Validation should pass. In `diff.json` only one field on quest 5001 changes from 2001 to 2003. This compares client-visible records and skips the invalid intermediate state.'),
    shell(command('check'), command('snapshot')+' > after.json', command('diff')+' > diff.json'),
    t('**6 · 从导出结果读回**　重新构建，再运行 `review.lua`。Lua 从 1 开始计数。预期输出 `5001  2003  Health Herb`，验证的是新生成的客户端模块。',
      '**6 · Read the export**　Rebuild and run `review.lua`. Lua arrays start at 1. Expect `5001  2003  Health Herb` from the newly generated client module.'),
    shell(command('build'), 'lua review.lua'),
    '```lua\n'+sourceFile('review.lua')+'\n```'
  ].join('\n\n');
}

export function reviewFix(en) {
  const link = en ? 'https://watsonsong.github.io/ConfigForge/en/editing/' : 'editing.md';
  return '['+(en?'Reproduce quest 5001':'复现任务 5001 的外键错误')+']('+link+'#quest-5001) · '+
    (en?'Retest in the repaired copy':'在修复后的副本中复检')+'\n\n'+shell(command('check'));
}
