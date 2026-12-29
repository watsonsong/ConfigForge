'use strict';
const pool100 = labData.drops.filter(r => r.pool_id === 100);
const valueOfInput = id => byId(id).value;
const num = id => Number(valueOfInput(id));
const itemName = id => labData.items.find(r => r.id === id).name;
let picked = [];
let frequencies = [];

function resetIndexLab(key) {
  if (key === 'fragments') setFragments(0);
  if (key === 'tickets') frequencies = [];
  if (key === 'exclusion') picked = [];
  document.querySelectorAll('.indexLab[data-lessons="' + key + '"] :is(input,select)').forEach(el => {
    if (el.tagName === 'SELECT') el.selectedIndex = 0;
    else if (el.type === 'checkbox') el.checked = el.defaultChecked;
    else {
      if (el.id === 'ticket' || el.id === 'drawTicket') el.max = totalWeight(pool100) - 1;
      el.value = el.defaultValue;
    }
  });
}

function renderIndexLab(key) {
  byId('ticketBar').hidden = true;
  const render = { lookup, growth, tickets, exclusion, intervals, origins, dense, cost, enums, costs, fragments }[key];
  if (!render) return false;
  byId('carry').textContent = '标准工程 · 默认目标 client · 各节可独立重置';
  if (key === 'dense' || key === 'cost') byId('carry').textContent = '存储实验 · 独立估算，不分配模拟表';
  render();
  return true;
}

function displayRows(caption, status, rows, output, explanation, warning = false) {
  showComparison({ caption, status, rows: rows.map(row => row.slice(0, 3).map(String)),
    label: warning ? '校验' : '查询', output, explanation, warning });
  rows.forEach((row, i) => {
    if (row[3]) byId('comparison').children[i].classList.add('hit');
  });
}

function visibleFields(mode, fields) {
  for (const [id, key] of Object.entries(fields)) byId(id).closest('label').hidden = mode !== key;
}

function lookup() {
  const mode = valueOfInput('lookupKey');
  visibleFields(mode, { itemId: 'id', duplicate: 'id', quality: 'rarity', lookupPool: 'pool' });
  if (mode === 'pool') {
    const pool = num('lookupPool');
    const entries = labData.drops.filter(r => r.entry_id === 1);
    displayRows('复合主键', '命中 ' + entries.find(r => r.pool_id === pool).item_id,
      entries.map(r => ['池 ' + r.pool_id, '条目 1', r.item_id, r.pool_id === pool]),
      'drops.get_by_pool_entry(' + pool + ', 1)', '切换池号后，条目号仍然为 1。');
    return;
  }
  const unique = mode === 'id';
  const bad = unique && byId('duplicate').checked;
  const key = num(unique ? 'itemId' : 'quality');
  const results = labData.items.filter(r => unique ? r.id === key : r.rarity_id === key);
  const rows = bad ? Array(2).fill(labData.items.find(r => r.id === 2001)) : results;
  displayRows(unique ? '唯一主键' : '按品质分组', bad ? '重复键' : results.length + ' 行',
    rows.map(r => [r.id, r.name, '品质 ' + r.rarity_id, !bad]),
    bad ? 'by_id 冲突 · 2001' : (unique ? 'items.get_by_id(' : 'items.iter_by_rarity(') + key + ')',
    bad ? '导出前先解决重复键，整个表都不能发布。' : !results.length ? 'None · 没有这条记录。' :
      unique ? '唯一键最多命中一条。' : '相同品质允许多行，按组遍历。', bad);
}

function growth() {
  const job = num('job'), xp = num('xp'), method = valueOfInput('neighbor');
  const {rows, floor, next} = thresholds(labData.levels, job, xp);
  const hit = { floor, next, ceil: rows.find(r => r.min_exp >= xp), prev: rows.findLast(r => r.min_exp < xp) }[method];
  displayRows(xp + ' 经验 · 当前 ' + floor.level + ' 级', hit ? method + ' → ' + hit.level + ' 级' : 'None',
    rows.map(r => [r.level + ' 级', r.min_exp + ' 经验', r === hit ? '命中' : '—', r === hit]),
    'levels.' + method + '_by_class_exp(' + job + ', ' + xp + ')',
    next ? '距离下一级还差 ' + (next.min_exp - xp) + ' 经验。' : '已达到本表最后一级。');
}

// Prefix sums are exclusive upper bounds. Record the comparisons for replay.
function locateTicket(ends, ticket, trace) {
  let lo = 0, hi = ends.length;
  while (lo < hi) {
    const mid = Math.floor((lo + hi) / 2);
    trace?.push(ticket + (ticket < ends[mid] ? ' < ' : ' ≥ ') + ends[mid]);
    if (ticket < ends[mid]) hi = mid;
    else lo = mid + 1;
  }
  return lo;
}

function tickets(sample = false) {
  const weights = pool100.map((_, i) => num('weight' + i));
  const invalid = weights.some(w => !Number.isInteger(w) || w < 1 || w > 100);
  byId('simulate').disabled = byId('ticket').disabled = invalid;
  if (invalid) return displayRows('池 100', '权重无效', [], '请填写 1～100 的整数',
    '权重必须为正，本演示将单项上限设为 100。', true);
  let total = 0;
  const ends = weights.map(w => total += w);
  byId('ticket').max = total - 1;
  const ticket = num('ticket');
  const trace = [];
  let hit;
  if (valueOfInput('strategy') === 'prefix') hit = locateTicket(ends, ticket, trace);
  else {
    let rest = ticket;
    hit = weights.findIndex(w => {
      if (rest < w) { trace.push(rest + ' < ' + w); return true; }
      trace.push(rest + ' − ' + w + ' = ' + (rest - w));
      rest -= w;
      return false;
    });
  }
  if (sample) {
    const count = num('samples');
    const counts = weights.map(() => 0);
    for (let i = 0; i < count; i++) counts[locateTicket(ends, Math.floor(Math.random() * total))]++;
    frequencies = counts.map(n => (100 * n / count).toFixed(1) + '%');
  }
  const bar = byId('ticketBar');
  bar.hidden = false;
  bar.style.setProperty('--pin', (ticket + .5) / total * 100 + '%');
  bar.replaceChildren(...weights.map(w => {
    const part = document.createElement('span');
    part.style.flex = w;
    return part;
  }));
  displayRows('票号 ' + ticket + ' / 总权重 ' + total, '命中 ' + pool100[hit].item_id,
    pool100.map((r,i) => [r.item_id, '[' + (ends[i-1] || 0) + ', ' + ends[i] + ')',
      (weights[i] * 100 / total).toFixed(1) + '%' + (frequencies.length ? ' · 实测 ' + frequencies[i] : ''), i === hit]),
    trace.join(' → '), total === 100 ? '合计 100，符合标准工程校验。' : '可模拟抽取，但标准工程要求权重合计 100，当前不能导出。');
}

function remaining() {
  return unpicked(pool100,picked,valueOfInput('policy'));

}

function exclusion() {
  const policy = valueOfInput('policy'), count = num('quantity');
  const rows = remaining(), total = totalWeight(rows);
  const insufficient = policy === 'group' && count > new Set(pool100.map(r => r.reward_group)).size;
  const done = picked.length === count;
  byId('drawOne').disabled = byId('drawTicket').disabled = insufficient || done;
  byId('drawTicket').max = Math.max(0, total - 1);
  const ticket = num('drawTicket');
  let end = 0;
  const api = {repeat:'choose_by_pool', row:'choose_unique_by_pool', group:'choose_unique_by_family'}[policy];
  displayRows('剩余权重 ' + total, insufficient ? 'None · 组数不足' : done ? '抽取完成' : '票号 ' + ticket,
    pool100.map(r => {
      const start = end;
      if (rows.includes(r)) end += r.weight;
      return [r.item_id, start === end ? '已移除' : '[' + start + ', ' + end + ')', '组 ' + r.reward_group,
        !insufficient && !done && ticket >= start && ticket < end];
    }), 'drops.' + api, insufficient ? '只有两组，不消耗随机数。' :
      '已抽取 ' + (picked.map(r => r.item_id).join(' → ') || '无') + '。每轮按剩余权重重新编号。');
}

function intervals() {
  const pool = num('levelPool'), level = num('playerLevel');
  const closed = valueOfInput('bounds') === 'closed';
  const rows = labData.drops.filter(r => r.pool_id === pool);
  const invalid = byId('forbid').checked && rows.some((r,i) => rows.slice(i+1).some(s => {
    const gap = Math.max(r.min_player_level,s.min_player_level) - Math.min(r.max_player_level,s.max_player_level);
    return closed ? gap <= 0 : gap < 0;
  }));
  const matched = eligible(rows, level, closed);
  displayRows('池 ' + pool + ' · ' + level + ' 级', invalid ? '区间重叠' : matched.length + ' 行有效',
    rows.map(r => [r.item_id, '[' + r.min_player_level + ', ' + r.max_player_level + (closed ? ']' : ')'),
      invalid ? '冲突' : matched.includes(r) ? '有效' : level < r.min_player_level ? '未开始' : '已过期', !invalid && matched.includes(r)]),
    invalid ? 'overlap = "forbid"' : 'drops.iter_active_by_eligible(' + pool + ', ' + level + ')',
    invalid ? '同池区间相交，无法导出。' : '仅检查起点会保留 ' + rows.filter(r => level >= r.min_player_level).length + ' 行，还需检查终点。', invalid);
}

function origins() {
  const mode = valueOfInput('relationKind');
  visibleFields(mode, {sourceItem:'reverse', prerequisite:'inverted', questTarget:'inverted', itemPrice:'condition'});
  if (mode === 'reverse') {
    const id = num('sourceItem');
    const rows = labData.drops.filter(r => r.item_id === id);
    displayRows(itemName(id), rows.length + ' 个来源', rows.map(r => [id, '池 ' + r.pool_id, '条目 ' + r.entry_id, true]),
      'item.drop_entries(data)?', '查找外键指向道具 ' + id + ' 的掉落记录。空列表表示没有来源。');
  } else if (mode === 'inverted') {
    const id = num('prerequisite'), side = valueOfInput('questTarget');
    byId('carry').textContent = '标准工程 · ' + side;
    const rows = labData.quests.filter(r => JSON.parse(r.prerequisite_quest_ids).includes(id));
    const visible = r => !r.required_tags || r.required_tags === side;
    displayRows('前置 ' + id, rows.filter(visible).length + ' 个后继',
      rows.map(r => [r.quest_id, r.title, visible(r) ? '命中' : '目标过滤', visible(r)]),
      'quests.iter_by_prerequisite(' + id + ')', '只查直接后继。5002 要求 client 标签。');
  } else {
    const price = num('itemPrice');
    const rows = labData.items.filter(r => r.price === price);
    displayRows('价格 ' + price, rows.filter(r => r.rarity_id === 2).length + ' 行命中',
      rows.map(r => [r.id, r.name, '品质 ' + r.rarity_id, r.rarity_id === 2]),
      'items.iter_by_common_price(' + price + ')', '这里只收录品质 2，其他同价记录仍保留在原表。');
  }
}

function denseLimit() {
  return Math.min(4 * num('rowCount'), 16777216);
}

function dense() {
  const n = num('rowCount'), span = num('spanSize'), low = num('lowId');
  const limit = denseLimit();
  if (!Number.isInteger(span) || span < n || span > 100000000)
    return displayRows('唯一整数键', '跨度无效', [], '请输入 ' + n + '～100000000 的整数',
      '跨度小于行数时放不下所有唯一键。实验最大跨度为一亿。', true);
  const ok = span <= limit;
  displayRows('ID ' + low + ' … ' + (low + span - 1), ok ? '可用 dense' : '超过上限',
    [['利用率', n + ' / ' + span, (100 * n / span).toFixed(1) + '%', ok],
     ['空洞', span - n, '个槽位'],
     ['槽位字节', span + ' × 8', span * 8]],
    'min(' + n * 4 + ', 16777216) = ' + limit,
    ok ? '最小键只影响偏移。每个空洞也要保留一个槽位。' : '跨度超过 ' + limit + '。保留业务 ID，省略 storage。', !ok);
}

function cost() {
  const n = num('poolSize'), draws = num('drawCount');
  const dynamic = byId('dynamicPool').checked;
  const comparisons = Math.ceil(Math.log2(n + 1));
  displayRows('单池 ' + n + ' 行 · ' + draws + ' 抽', dynamic ? '需重算候选' : '静态池',
    [['线性', '最坏定位比较', n * draws],
     ['前缀和', '建表累加', n],
     ['二分', '最坏定位比较', dynamic ? '不适用' : comparisons * draws, !dynamic],
     ['前缀缓存', '额外字节', n * 8]],
    dynamic ? 'choose_filtered' : draws + ' × ' + comparisons + ' 次二分比较上限',
    dynamic ? '过滤后需按实际候选重新累计，不能沿用原票号。' :
      '假设一表一池。只比较定位步骤，线性法每次还需求总权重。累加和比较的耗时不同，不能直接相加预测性能。');
}

function initIndexLabs() {
  initModels();
  byId('spanLimit').onclick = () => { byId('spanSize').value = denseLimit(); preview(); };
  byId('rowCount').oninput = () => { byId('spanSize').value = num('rowCount'); };
  function restart() {
    picked = [];
    byId('drawTicket').value = 0;
  }
  byId('controls').addEventListener('input', event => {
    if (event.target.closest('.weights') || event.target.id === 'samples') frequencies = [];
    if (['policy','quantity'].includes(event.target.id)) restart();
  }, true);
  byId('restartDraw').onclick = () => { restart(); preview(); };
  byId('simulate').onclick = () => tickets(true);
  byId('drawOne').onclick = () => {
    picked.push(byTicket(remaining(),num('drawTicket')));
    byId('drawTicket').value = 0;
    preview();
  };
}

// Modeling exercises evaluate only the selected rule in the standard project.
function initModels() {
  for (const key of [...labData.kinds.map(k => k.name), 'stroy']) {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = key;
    button.onclick = () => { byId('kindText').value = key; preview(); };
    byId('kindChoices').append(button);
  }
  const second = labData.costs[1];
  for (const id of [second.item_id,404]) byId('secondItem').add(new Option(String(id),id));
  byId('secondAmount').defaultValue = second.amount;
  labData.variants.forEach((v,i) => byId('itemSource').add(new Option(v.path,i)));
  for (const name of new Set(labData.variants.flatMap(v => v.fragments))) {
    const label = document.createElement('label');
    label.className = 'toggle';
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.value = name;
    box.defaultChecked = labData.variants[0].fragments.includes(name);
    label.append(box,name);
    byId('fragmentChoices').append(label);
  }
  byId('itemSource').oninput = () => setFragments(num('itemSource'));
}
function setFragments(i) {
  for (const box of byId('fragmentChoices').querySelectorAll('input'))
    box.checked = labData.variants[i].fragments.includes(box.value);
}
function modelResult(caption, rows, output, issue, explanation) {
  byId('carry').textContent = '标准工程 · 局部规则模拟';
  showComparison({caption, rows, warning:!!issue, status:issue || '通过', label:'字段与规则', output, explanation});
}
function enums() {
  const value = valueOfInput('kindText');
  const kind = labData.kinds.find(k => k.name === value);
  modelResult('任务 5001 · QuestType',labData.kinds.map(k => [k.name,k.desc,k === kind ? '✓ 命中':'—']),
    'enum QuestType { ' + labData.kinds.map(k=>k.name).join(', ') + ' }',
    kind ? '' : '未知枚举值',kind ? '当前选择为' + kind.desc + '确认它符合任务设计。' : '名称不匹配，试试 story。');
}
function costs() {
  const entries = [labData.costs[0],{item_id:num('secondItem'),amount:num('secondAmount')}];
  const {item_id,amount} = entries[1];
  const issue = !labData.items.some(r => r.id === item_id) ? '引用不存在' :
    !Number.isSafeInteger(amount) || amount < labData.minimum ? '数量无效' : '';
  modelResult('任务 5002 · QuestCost[]',entries.map((e,i)=>['costs['+i+']', 'ID '+e.item_id,'× '+e.amount]),
    'costs[1].' + (issue === '引用不存在' ? 'item_id → items.id' : 'amount ≥ ' + labData.minimum),
    issue, issue ? '检查第二项，第一项仍然保留。' : '同一个列表元素中的编号和数量一起读取。');
}
function fragments() {
  const boxes = [...byId('fragmentChoices').querySelectorAll('input')];
  const on = name => boxes.some(b => b.checked && b.value === name);
  const rules = labData.presence.flatMap(r => ['requires','excludes'].flatMap(op =>
    (r[op] || []).map(other => ({text:r.fragment+' '+op+' '+other,
      invalid:on(r.fragment) && (op === 'requires' ? !on(other) : on(other))}))));
  const broken = rules.find(r => r.invalid);
  const source = labData.variants[num('itemSource')];
  modelResult(source.path,boxes.map(b=>[b.value,source.fragments.includes(b.value)?'默认启用':'默认关闭',b.checked?'✓ 启用':'关闭']),
    rules.map(r=>r.text).join(' · '),broken ? '组合冲突' : '',
    broken ? '不符合规则：' + broken.text : '当前片段之间没有依赖或互斥冲突。');
}
