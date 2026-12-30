import { readFileSync } from 'node:fs';
import { examples } from './downloads.mjs';
import { sourceFile, trialCommand } from './game-cases.mjs';

export const result = JSON.parse(readFileSync(new URL('review-result.json',import.meta.url),'utf8'));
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
    shell(trialCommand('review'), 'cd ore-review'),
    t('看到 `PASS review` 时，目录里已经是修复版。下面按顺序复盘。手动重做时，先用 `quests-before.csv` 覆盖 `data/quests.csv`，再执行第 1 步。',
      'After `PASS review` the copy contains the fix. To replay the steps below, first copy `quests-before.csv` over `data/quests.csv`.'),
    t('**1 · 保存客户端基线**　快照需要可见主索引。脚本仅在 `Review.toml` 的元数据副本中，给按序号读取的两张名字表复用姓氏表的 `by_value` 索引。前后快照用同一配置。查询、校验和导出沿用原工程。',
      '**1 · Capture the client baseline**　Snapshots need visible primary indexes. Only the metadata copy used by `Review.toml` adds the surname table’s `by_value` index to two ordinal name pools. Use this view for both snapshots and the original project for queries, validation and export.'),
    shell(command('build'),command('snapshot')+' > before.json'),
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
    t(`对比两次导出的客户端数据和 Lua 模块，${result.changed.length} 个文件更新，${result.unchanged} 个文件内容与修改时间未变。打开 \`review-result.json\` 查看清单。这里验证的是写盘结果，不能据此推断跳过了解析或校验。`,
      `Compare the two client builds. ${result.changed.length} data or Lua files changed and ${result.unchanged} kept their contents and timestamps. See \`review-result.json\` for the list. File reuse alone does not show whether parsing or validation ran.`),
    '```lua\n'+sourceFile('review.lua')+'\n```'
  ].join('\n\n');
}

export function reviewFix(en) {
  const link = en ? 'https://watsonsong.github.io/ConfigForge/en/editing/' : 'editing.md';
  return '['+(en?'Reproduce quest 5001':'复现任务 5001 的外键错误')+']('+link+'#quest-5001) · '+
    (en?'Retest in the repaired copy':'在修复后的副本中复检')+'\n\n'+shell(command('check'));
}

// Keep the recorded evidence in the HTML. Switching steps never runs a shell.
function mountReview(root) {
  const cost = root.querySelector('select');
  const steps = [...root.querySelectorAll('[data-step]')];
  const panels = [...root.querySelectorAll('[data-panel]')];
  const next = root.querySelector('.reviewNext');
  const targets = [...root.querySelectorAll('[data-side]')];
  let index;
  function side(name) {
    for (const button of targets) button.setAttribute('aria-pressed', button.dataset.side === name);
    for (const item of root.querySelectorAll('[data-only]')) item.hidden = item.dataset.only !== name;
  }
  function show(i) {
    index = i;
    cost.selectedIndex = Math.min(i,2);
    steps.forEach((step,n) => step.setAttribute('aria-pressed', n===i));
    panels.forEach((panel,n) => panel.hidden = n!==i);
    next.textContent = steps[i].dataset.step;
    root.querySelector('.readerNext').hidden = i!==steps.length-1;
    if (!i) side('client');
  }
  targets.forEach(button => button.onclick = () => side(button.dataset.side));
  steps.forEach((button,i) => button.onclick = () => show(i));
  cost.onchange = () => show(cost.selectedIndex);
  next.onclick = () => show((index+1)%steps.length);
  show(0);
}

export function reviewPanel(en, data, guide, error) {
  const t = (zh, us) => en ? us : zh;
  const esc = v => String(v).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
  const {quest, change, serverKeys, dependents, invalid, code, changed, unchanged, runtime} = result;
  const {before,after,path} = change;
  const refs = data.incoming[before];
  const source = refs.find(hit=>hit.key==='quest_id='+quest && hit.field===path);
  const item = id => data.items.find(r=>String(r.id)===id).name;
  if (serverKeys.some(key=>!refs.some(hit=>hit.key===key)) || runtime.join(' ')!==[quest,after,item(after)].join(' '))
    throw Error('Review does not match the standard project');
  const labels = [
    [t('查引用','References'),t('试填','Try')+' '+invalid+' →'],
    [t('定位报错','Locate error'),t('改为','Fix with')+' '+after+' →'],
    [t('比较修复','Compare'),t('查看增量导出','Inspect export')+' →'],
    [t('增量导出','Export'),t('用 Lua 读回','Read with Lua')+' →'],
    [t('运行时','Runtime'),t('重新体验','Start over')+' ↺']
  ];
  const row = refs.map(hit=>`<li ${serverKeys.includes(hit.key)?'':'data-only="client"'} class="${hit===source?'selected':''}">
    <b>${esc(hit.table)}${hit.key.startsWith('quest_id=')?' · '+esc(hit.key.split('=')[1]):''}</b>
    <span>${esc(hit.field)}</span><span>${esc(hit.file)}:${hit.row}</span></li>`).join('');
  const file = esc(source.file)+':'+source.row;
  return `<section id="try-quest" tabindex="-1" class="questReview" aria-label="Quest ${quest}">
    <small>02　/　QUEST ${quest}　/　${t('标准工程实测回放','Recorded project run')}</small>
    <h2>${t('只改一笔任务消耗，会影响谁？','What changes when one quest cost changes?')}</h2>
    <p>${t('把第一笔消耗从铁矿石换成药草，保留原奖励。','Replace Iron Ore with Health Herb in the first cost. Keep the reward intact.')}</p>
    <div class="reviewSteps">${labels.map(([label,action],i)=>`<button type="button" data-step="${action}">${i+1} · ${label}</button>`).join('')}</div>
    <label class="reviewCost"><b>${file}</b> ${esc(path)}
      <select>
        <option value="${before}">${before} · ${esc(item(before))}</option>
        <option value="${invalid}">${invalid} · ${t('不存在的道具','Missing item')}</option>
        <option value="${after}">${after} · ${esc(item(after))}</option>
      </select>
    </label>
    <div class="reviewBody" aria-live="polite">
      <div data-panel>
        <div class="reviewSides"><strong>${before} · ${esc(item(before))}</strong>
          <button type="button" data-side="client">${t('客户端','Client')} · ${refs.length}</button>
          <button type="button" data-side="server">${t('服务端','Server')} · ${serverKeys.length}</button></div>
        <ul>${row}</ul>
        <p data-only="client">${t('客户端间接影响','Client dependencies')} ${quest} → <b>${dependents.join(' / ')}</b> · ${t('有依赖的任务未必需要改表。','A dependency does not imply a data change.')}</p>
        <p hidden data-only="server">${t('任务 5002 仅客户端可见。这里展示服务端直接引用。','Quest 5002 is client-only. These are direct server references.')}</p>
      </div>
      <div data-panel hidden>
        <b>${t('预检未通过 · 客户端','Preview failed · Client')}</b>
        <p class="reviewError">${before} → ${invalid}　<a href="${error}">${code} ↗</a></p>
        ${t('道具表中没有这个 ID。预检失败，原有游戏数据保持不变。','The item ID does not exist. Preview failed and the previous game files remain intact.')}
      </div>
      <div data-panel hidden>
        <b>${t('快照差异 · 客户端','Snapshot diff · Client')}</b>
        <p class="reviewDiff"><del>− ${before} · ${esc(item(before))}</del> <ins>+ ${after} · ${esc(item(after))}</ins></p>
        ${t('复检通过。对比两次有效的客户端快照，仅此字段改变。奖励中的铁矿石仍然保留。','Validation passed. This is the only field changed between valid client snapshots. The reward still includes Iron Ore.')}
      </div>
      <div data-panel hidden>
        <strong>${changed.length} ${t('个文件更新','updated')} · ${unchanged} ${t('个未重写','untouched')}</strong>
        <div class="reviewFiles">${changed.map(file=>'<span>'+esc(file.split('/').at(-1))+'</span>').join('')}</div>
        ${t('重新构建客户端。仅统计数据与 Lua 输出。其余文件的内容与修改时间均未变化。','Rebuilt the client. Counts cover data and Lua outputs only. All other files in those folders retained their contents and modification times.')}
      </div>
      <div data-panel hidden>
        <b>${t('Lua 读回客户端产物','Lua readback from the generated client')}</b>
        <p class="reviewOutput">${esc(runtime.join('　→　'))}</p>
        ${t('按任务 ID 查第一笔消耗，再按道具 ID 查名称。两次查询都经过生成的代码。','Look up the first cost by quest ID, then the item name by ID. Both lookups use generated code.')}
      </div>
    </div>
    <div class="reviewActions"><button class="reviewNext" type="button"></button>
      <a href="${guide}">${t('用 CLI 和 Lua 复现','Reproduce with CLI and Lua')} →</a></div>
    <a class="readerNext" href="#try-readers" hidden>${t('下一步 · 用 C# 或 C++ 验证任务消耗','Next · Check the cost in C# or C++')} →</a>
    <script>(${mountReview.toString()})(document.currentScript.parentElement)</script>
  </section>`;
}
