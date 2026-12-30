'use strict';
const byId = id => document.getElementById(id);
const steps = [...document.querySelectorAll('.steps a')];
const target = byId('controls').elements.target;
const current = element => element.setAttribute('aria-current', 'page');
const visited = new Set();
let active;

// A fragment opened in a new tab starts with valid inputs for all earlier lessons.
// Within this tab the form is the scratchpad, including the mistakes being explored.
const amount = () => byId('amount').value;
const grantField = () => byId('rename').checked ? 'daily_limit' : 'grant_limit';
function setLimit() {
  const option = byId('fromTable');
  option.value = amount();
  option.textContent = amount() + '（第 1 节）';
  option.hidden = amount() === '3';
  byId('value').value = amount();
}
function cellFailure() {
  const raw = byId('value').value;
  return !raw ? 0 : !Number.isInteger(Number(raw)) ? 1 : Number(raw) < 1 ? 2 : 3;
}
function resetLesson() {
  resetIndexLab(active.slice(4));
  switch (active) {
    case 'lab-sword': byId('attack').value = '10'; break;
    case 'lab-bare':
      byId('amount').value = '3';
      byId('shared').checked = false;
      byId('gift').value = byId('raid').value = '2';
      byId('order').value = 'gift';
      setLimit();
      break;
    case 'lab-types':
      byId('correctId').checked = false;
      byId('value').value = '三';
      break;
    case 'lab-forge':
      target.value = 'client';
      byId('private').checked = true;
      break;
    case 'lab-visibility':
      target.value = 'client';
      byId('fk').value = '17';
      byId('restricted').checked = true;
      break;
    case 'lab-generate':
      byId('rename').checked = true;
      break;
    case 'lab-forgecheck':
      byId('failure').checked = true;
      byId('stage').value = '3';
      break;
  }
  preview();
}

// This is one controlled example, not a validator for arbitrary project data.
function showComparison({ caption, status, warning, rows, label, output, explanation }) {
  byId('scope').textContent = caption;
  byId('status').textContent = status;
  byId('preview').classList.toggle('broken', warning);
  byId('outTitle').textContent = label;
  byId('json').textContent = output;
  byId('explain').textContent = explanation;
  const panel = byId('comparison');
  panel.replaceChildren();
  for (const row of rows) {
    const line = document.createElement('div');
    for (const value of row) {
      const field = document.createElement('span');
      if (typeof value === 'number') {
        field.className = 'bottles';
        for (let n = 0; n < value; n++) field.append(document.querySelector('.icon svg').cloneNode(true));
      } else {
        field.textContent = value;
        if (value === 'v2') field.className = 'updated';
      }
      line.append(field);
    }
    panel.append(line);
  }
}

function limits() {
  const shared = byId('shared').checked;
  const cap = Number(amount());
  const names = {gift:'签到', raid:'副本'};
  const order = byId('order').value === 'gift' ? ['gift','raid'] : ['raid','gift'];
  let total = 0;
  byId('capCount').textContent = cap + ' 瓶';
  byId('quotaRule').textContent = '药剂表 · 101　每日上限 ' + cap;
  byId('quotaLedger').textContent = shared ? '服务器按账号、日期、药剂共用一份记录' : '服务器按入口分开记账 · 两份已领记录';
  const rows = order.map((id,i) => {
    const wanted = Number(byId(id).value);
    byId(id+'Rule').textContent = names[id]+' → 101 × '+wanted;
    byId(id+'Count').textContent = wanted + ' 瓶';
    const left = cap - (shared ? total : 0);
    const sent = Math.min(left, wanted);
    total += sent;
    return [(i+1)+' · '+names[id], sent || '无剩余额度', '可领 '+left+'，发 '+sent];
  });
  const extra = Math.max(total-cap,0);
  showComparison({
    caption: '同一账号 · 同一天 · 药剂 101',
    status: extra ? '超发 '+extra+' 瓶' : '合计 '+total+' / '+cap+' 瓶',
    warning: extra>0, rows,
    label: '两次领取后 · 服务器记录',
    output: shared ? '101 · 已领 '+total+' 瓶，剩余 '+(cap-total)+' 瓶' : order.map(id=>names[id]+'已领 '+Math.min(cap,Number(byId(id).value))).join('　+　')+'　=　'+total+' 瓶',
    explanation: shared ? '第一笔发完，第二笔只能用余下的 '+(cap-Math.min(cap,Number(byId(order[0]).value)))+' 瓶额度。交换顺序再看每笔的实际发放。' :
      (extra ? '两个入口都以为自己有完整额度。勾选共用记录，保持表中上限不变。' : '本次没有超发，但两个入口仍各算各的。试把两份赠送之和调到上限以上。')
  });
}

function replayReport() {
  const fixed = byId('correctId').checked;
  byId('errors').textContent = fixed ? '0 个错误 · 允许导出' : '1 个错误 · 阻止导出';
  byId('errorCode').textContent = fixed ? 'issues 为空' : 'CF_DATA_INVALID_TYPE';
  byId('physical').textContent = fixed ? 'B5 → 101' : 'B5 → wrong';
  byId('artifact').textContent = fixed ? 'out/items.json 中的 id 为 "101"。' : '编号要求整数，未生成本次数据。';
}
byId('correctId').addEventListener('change', replayReport);
function validateCell() {
  replayReport();
  const raw = byId('value').value;
  const failed = cellFailure();
  const rules = [['必填', 'required'], ['整数', 'int'], ['至少为 1', 'range']];
  showComparison({
    caption: '字段规则  /  Meta', status: failed === 3 ? '通过' : '停止导出',
    warning: failed !== 3,
    rows: rules.map(([name, rule], i) => [name, rule, i < failed ? '通过' : i === failed ? '失败' : '未执行']),
    label: '示例输入', output: 'grant_limit = ' + (raw || '空值'),
    explanation: ['必填字段不能留空。', '“三”无法按整数读取，换成数字 3。', '0 是整数，但低于本例约定的最小值。', raw + ' 符合全部条件，下一节将用这个数值生成视图。'][failed]
  });
}

function codegen(limit) {
  const renamed = byId('rename').checked;
  const name = grantField();
  const read = '读到 ' + limit;
  showComparison({
    caption: '读取上限  /  Rust', status: renamed ? '旧读取器失配' : '字段一致',
    warning: renamed,
    rows: [['数据字段', name, limit], ['手写查找', 'grant_limit', renamed ? '找不到' : read], ['重新生成', name, read]],
    label: '生成字段示意', output: 'pub ' + name + ': i64',
    explanation: renamed ? '按旧字符串读取会漏掉新列。重新生成的类型只暴露新字段，业务代码仍需同步改名。'
      : '两种读取方式都能访问旧列，差异会在结构变化时出现。'
  });
}

function publish(limit) {
  const step = Number(byId('stage').value);
  const failed = byId('failure').checked;
  const staged = step === 3 && !failed ? 'v2' : 'v1';
  const problem = failed && step >= 2;
  const note = byId('private').checked ? '仅服务端' : '两端均有';
  showComparison({
    caption: ['构建前', '客户端生成完成', '服务端校验与生成', '正式目录结果'][step],
    status: problem ? '服务端校验失败' : step === 3 ? '发布完成' : '过程演示',
    warning: problem,
    rows: [['写入模式', '客户端', '服务端'],
           ['direct', step > 0 ? 'v2' : 'v1', step >= 2 && !failed ? 'v2' : 'v1'],
           ['temp-commit', staged, staged]],
    label: 'v2 计划内容',
    output: note + '  ' + grantField() + ' = ' + limit + '　·　默认模式' +
      ['保留旧版', '暂存客户端文件', failed ? '停止构建' : '已暂存两端文件', failed ? '未发布新版' : '替换正式文件并更新清单'][step],
    explanation: problem ? '在这个例子里，直接写入已经覆盖了客户端文件。暂存模式下，旧版两份 JSON 都保留下来。'
      : ['从两个已存在的旧文件开始。','直接写入立即改动正式文件，默认模式先写临时目录。','直接写入已完成，默认模式还要确认本次全部产物可以一起交付。','两种模式都留下 v2。这里展示完成后的结果，提交中途仍可能看到新旧文件。'][step]
  });
}

function grantVisible() {
  return target.value !== 'client' || !byId('private').checked;
}
function itemFields(limit, ref, showGrant) {
  const fields = { id: '101', skin_id: ref };
  if (showGrant) fields.grant_limit = limit;
  return fields;
}

function projection(limit) {
  const client = target.value === 'client';
  const checking = active === 'lab-visibility';
  const ref = checking ? byId('fk').value : '17';
  const rowHidden = checking && byId('restricted').checked && client;
  const showGrant = grantVisible();
  const mapped = ref === '17' && !rowHidden;
  byId('sourceKey').textContent = 'items.skin_id = ' + ref;
  const result = ref === '17' ? '通过 · 找到 17' : '失败 · 源表没有 99';
  byId('clientCheck').textContent = ref === '17' && byId('restricted').checked ?
    '失败 · 17 被过滤' : result;
  byId('serverCheck').textContent = result;
  const fields = itemFields(limit, ref, showGrant);
  byId('scope').textContent = '目标视图  /  ' + target.value;
  byId('preview').classList.toggle('broken', !mapped);
  byId('relationName').textContent = checking ? '外键' : '关联';
  byId('status').textContent = checking ? (mapped ? '✓ 关联有效' : '× 外键无效') :
    (byId('private').checked ? '上限仅发给服务端' : '客户端也会收到上限');
  byId('visible').textContent = rowHidden ? '行被过滤' : '可见';
  byId('skin').classList.toggle('unavailable', rowHidden);
  byId('grant').textContent = showGrant ? limit : '已过滤';
  byId('ref').textContent = ref;
  byId('repair').hidden = mapped;
  byId('outTitle').textContent = mapped ? '道具行预览' : '停止生成';
  byId('json').textContent = mapped ? JSON.stringify(fields) : 'items.skin_id → skins.id';
  let feedback;
  if (ref !== '17') feedback = '外观表只有 17，找不到 99。改回 17 后还要确认目标可见。';
  else if (rowHidden) feedback = '客户端看不到外观 17。切换服务端作对照，再让这行对两端都可见。';
  else if (checking && byId('restricted').checked) feedback = '服务端能找到 17，客户端仍缺这行。切换到客户端对照，再修复关联。';
  else if (checking) feedback = '两端的药剂都能找到外观 17，可以继续生成读取代码。';
  else if (!client) feedback = '服务端可读取发放上限 ' + limit + '。切到客户端检查哪些字段留在服务端。';
  else if (!showGrant) feedback = '客户端保留了外观引用，发放上限被过滤。源数据没有改变。';
  else feedback = '现在客户端也得到了发放上限 ' + limit + '。若它是私有字段，应限定为服务端可见。';
  byId('explain').textContent = feedback;
}

function preview() {
  const raw = byId('value').value;
  const views = active === 'lab-forge' || active === 'lab-visibility';
  const later = active === 'lab-generate' || active === 'lab-forgecheck';
  const badCell = (views || later) && cellFailure() !== 3;
  const badLink = later && visited.has('lab-visibility') &&
    (byId('fk').value !== '17' || byId('restricted').checked);
  const paused = badCell || badLink;
  byId('status').classList.toggle('exposed', active === 'lab-forge' && !byId('private').checked && !paused);
  const summary = ['萤光药剂 101', '每日上限 ' + (active === 'lab-bare' ? amount() : raw || '未填')];
  if (views || later) summary.push(byId('private').checked ? '上限仅服务端可见' : '上限两端可见');
  if (active === 'lab-visibility' || later) summary.push('外观 ' + byId('fk').value);
  byId('carry').textContent = summary.join('　·　');
  document.querySelectorAll('[data-lessons]').forEach(el => {
    el.hidden = paused || !el.dataset.lessons.split(' ').includes(active.slice(4));
  });
  byId('comparison').hidden = views && !paused;
  byId('hold').hidden = !paused;
  byId('resetLesson').hidden = paused;
  byId('repair').hidden = !paused;
  byId('repair').textContent = badCell ? '填回 ' + amount() : '修复关联';
  if (renderIndexLab(active.slice(4))) return;
  if (paused) {
    const missing = byId('fk').value !== '17';
    byId('revisit').href = badCell ? '#lab-types' : '#lab-visibility';
    byId('revisit').textContent = badCell ? '返回第 2 节检查数值' : '返回第 4 节对照两端';
    return showComparison({
      caption: '继续使用前面的输入', status: '本节演示暂停', warning: true,
      rows: badCell ? [['上限', raw || '空值', '未通过'], ['需要', '至少为 1', '整数']] :
        [['客户端', '外观 ' + byId('fk').value, '找不到'], ['服务端', '外观 ' + byId('fk').value, missing ? '找不到' : '找到']],
      label: '修复预览', output: badCell ? 'grant_limit = ' + amount() : 'skin_id = 17 · 外观 17 对两端可见',
      explanation: '为贯穿同一份样例，后续演练需要有效的双端数据。单独生成类型只需相应的结构声明。'
    });
  }
  if (active === 'lab-sword') {
    byId('carry').textContent = '道具表 · 第一行数据';
    const attack = byId('attack').value.trim();
    const ok = validSwordAttack(attack);
    return showComparison({
      caption:'items · 1001', status:ok ? '通过' : '整数检查失败', warning:!ok,
      rows:[['id','name','attack'],['1001','铁剑',attack || '空值']],
      label:ok ? '导出预览' : '停止导出',
      output:ok ? JSON.stringify({id:'1001',name:'Iron Sword',attack}) : 'items.csv 第 2 行 · attack · CF_VALIDATION_RANGE_VIOLATION · 需要 1～99 的整数',
      explanation:ok ? '游戏模拟 · get_by_id(1001) · 铁剑　攻击力 +' + attack : '修正后再读取新数据。'
    });
  }
  if (active === 'lab-bare') return limits();
  if (active === 'lab-types') return validateCell();
  if (active === 'lab-generate') return codegen(raw);
  if (active === 'lab-forgecheck') return publish(raw);
  projection(raw);
}
byId('controls').addEventListener('input', event => {
  if (event.target.id === 'amount') setLimit();
  preview();
});
byId('resetLesson').addEventListener('click', resetLesson);
for (const [id, value] of [['invalidAttack','150'],['validAttack','15']]) {
  byId(id).onclick = () => { byId('attack').value = value; preview(); };
}
function freshStart() {
  resetIndexLab('tickets');
  resetIndexLab('exclusion');
  byId('controls').reset();
  byId('correctId').checked = false;
  visited.clear();
}
byId('standalone').onclick = () => { freshStart(); route(); };
byId('resetAll').addEventListener('click', () => {
  freshStart();
  location.hash = 'lab-sword';
  if (active === 'lab-sword') route();
});
byId('repair').addEventListener('click', () => {
  if (cellFailure() !== 3) setLimit();
  else {
    byId('fk').value = '17';
    byId('restricted').checked = false;
  }
  preview();
  if (byId('repair').hidden) {
    const id = {'lab-forge': 'private', 'lab-visibility': 'fk', 'lab-generate': 'rename', 'lab-forgecheck': 'stage'};
    byId(id[active]).focus({ preventScroll: true });
  }
});
// Derive the searchable outline from rendered headings, preserving all section IDs.
const chapters = [...document.querySelectorAll('#contents a')].map(link => {
  const article = byId(link.hash.slice(1));
  const details = document.createElement('details');
  const summary = document.createElement('summary');
  link.replaceWith(details);
  summary.append(link);
  details.append(summary);
  const entries = [...article.querySelectorAll('h2, h3')].map(heading => {
    const entry = document.createElement('a');
    entry.href = '#' + heading.id;
    entry.textContent = heading.textContent;
    entry.className = heading.localName;
    details.append(entry);
    return entry;
  });
  return { article, details, link, entries };
});
const search = byId('filterTitles');
search.hidden = false;
search.addEventListener('input', () => {
  const q = search.value.trim().toLowerCase();
  const matches = link => link.textContent.toLowerCase().includes(q);
  let count = 0;
  for (const { article, details, link, entries } of chapters) {
    const full = matches(link);
    entries.forEach(entry => { entry.hidden = !full && !matches(entry); });
    details.hidden = article.hidden || (!full && entries.every(entry => entry.hidden));
    details.open = q ? !details.hidden : details.hasAttribute('data-current');
    if (!details.hidden) count++;
  }
  for (const title of document.querySelectorAll('#contents .taskTitle')) {
    let entry = title.nextElementSibling;
    while (entry?.localName === 'details' && entry.hidden) entry = entry.nextElementSibling;
    title.hidden = entry?.localName !== 'details';
  }
  byId('empty').hidden = count > 0;
});
search.addEventListener('keydown', event => {
  if (event.key === 'Enter') {
    const match = chapters.find(c => !c.details.hidden);
    if (!match) return;
    const titleMatches = match.link.textContent.toLowerCase().includes(search.value.trim().toLowerCase());
    const result = titleMatches ? match.link : match.entries.find(a => !a.hidden);
    result?.click();
  }
});

// Directory links start from a clean example. Next/back and keyboard arrows
// stay in the current exercise, including any intentionally invalid data.
document.addEventListener('click', event => {
  const link = event.target.closest('a[href^="#lab-"]');
  if (!link || event.defaultPrevented || event.ctrlKey || event.metaKey || event.shiftKey ||
      event.altKey || event.button !== 0 || !link.closest('.steps,.courses,main,.actions')) return;
  freshStart();
  if (link.hash === location.hash) route();
});
for (const row of labData.items) byId('sourceItem').add(new Option(row.id, row.id, row.id === 2001, row.id === 2001));
const home = byId('home');
const refreshHome = home ? setupHome() : null;
let readingLanguage;
function route(protocol = location.protocol) {
  let id;
  try { id = decodeURIComponent(location.hash.slice(1)); } catch { id = ''; }
  id ||= home && /^https?:$/.test(protocol) ? 'home' : document.body.dataset.start || 'lab-bare';
  const index = steps.findIndex(step => step.hash === '#' + id);
  const english = byId(id)?.closest('article')?.lang === 'en';
  if (home && english !== readingLanguage) {
    readingLanguage = english;
    document.documentElement.lang = english ? 'en' : 'zh-CN';
    for (const {article} of chapters) article.hidden = (article.lang === 'en') !== english;
    search.placeholder = english ? 'Filter chapter titles' : '筛选目录标题';
    search.setAttribute('aria-label',search.placeholder);
    search.closest('nav').setAttribute('aria-label',english ? 'Contents' : '手册目录');
    byId('empty').textContent = english ? 'No matching chapters' : '未找到匹配章节';
    byId('learn').textContent = english ? 'Tutorial' : '互动教程';
    byId('read').textContent = english ? 'Manual' : '用户手册';
    byId('learn').href = english ? '#en-tutorial' : '#lab-sword';
    byId('read').href = english ? '#en-quick-start' : '#design-0';
    search.value = '';
    search.dispatchEvent(new Event('input'));
  }
  document.querySelectorAll('[aria-current]').forEach(el => el.removeAttribute('aria-current'));
  byId('learn').hidden = false;
  byId('lab').hidden = index < 0;
  document.body.classList.toggle('learning', index >= 0);
  if (home) {
    home.hidden = !['home','case-gallery','try-sword','try-quest','try-readers'].includes(id);
    document.body.classList.toggle('landing', !home.hidden);
    document.title = !home.hidden ? 'ConfigForge · 游戏配置工具' :
      'ConfigForge · ' + (index < 0 ? (english ? 'User manual' : '用户手册') : steps[index].textContent.trim());
    if (!home.hidden) {
      refreshHome();
      if (id !== 'home') byId(id).scrollIntoView();
      else window.scrollTo(0, 0);
      return;
    }
  }
  if (index < 0) {
    current(byId('read'));
    const section = byId(id);
    for (const { article, details, link, entries } of chapters) {
      const selected = article.contains(section);
      details.toggleAttribute('data-current', selected);
      if (selected) {
        current(entries.find(a => a.hash === location.hash) || link);
        if (!search.value) details.open = true;
      } else if (!search.value) details.open = false;
    }
    if (id === 'design-0') window.scrollTo(0, 0);
    else if (section) section.scrollIntoView();
    return;
  }

  current(byId('learn'));
  current(steps[index]);
  const next = steps[index + 1];
  byId('next').href = next?.hash || '#design-0';
  byId('next').textContent = next ? '下一节 · ' + next.lastChild.textContent.trim() + ' →' : '阅读设计手册 →';
  byId('back').hidden = !index;
  byId('back').href = steps[index - 1]?.hash || '#lab-bare';
  byId('learn').href = steps[index].hash;
  active = steps[index].hash.slice(1);
  if (!visited.size) {
    setLimit();
    if (active === 'lab-types') byId('value').value = '三';
  }
  visited.add(active);
  document.querySelectorAll('.lesson').forEach(el => { el.hidden = el.id !== active; });
  document.querySelectorAll('.insight').forEach(el => { el.hidden = el.dataset.for !== active; });
  preview();
  window.scrollTo(0, 0);
}
window.addEventListener('keydown', event => {
  if (byId('lab').hidden || event.defaultPrevented || event.altKey || event.ctrlKey ||
      event.metaKey || event.shiftKey || event.target.closest('input, select, textarea')) return;
  const offset = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
  const step = steps.findIndex(link => link.hash === (location.hash || '#' + (document.body.dataset.start || 'lab-bare')));
  if (offset && steps[step + offset]) {
    event.preventDefault();
    location.hash = steps[step + offset].hash;
  }
});
initIndexLabs();
window.addEventListener('hashchange', () => route());
route();
