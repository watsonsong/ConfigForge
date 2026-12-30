// Shared by the offline lessons and both languages of the published examples.
function thresholds(levels, job, xp) {
  const rows = levels.filter(r => r.class_id === job).sort((a,b) => a.min_exp - b.min_exp);
  return {rows, floor: rows.findLast(r => r.min_exp <= xp), next: rows.find(r => r.min_exp > xp)};
}
function eligible(rows, level, closed) {
  return rows.filter(r => level >= r.min_player_level && (closed ? level <= r.max_player_level : level < r.max_player_level));
}
function unpicked(rows, picked, policy) {
  return rows.filter(r => policy === 'repeat' || !picked.some(p =>
    policy === 'row' ? p === r : p.reward_group === r.reward_group));
}
function byTicket(rows, ticket) {
  return rows.find(r => (ticket -= r.weight) < 0);
}
function totalWeight(rows) {
  return rows.reduce((sum, r) => sum + r.weight, 0);
}

function validSwordAttack(value) {
  return /^([1-9]|[1-9][0-9])$/.test(value);
}
function costIssue(data, itemId, amount) {
  if (!data.items.some(row => row.id === itemId)) return 'item_id';
  return Number.isSafeInteger(amount) && amount >= data.minimum ? '' : 'amount';
}
function fragmentRules(presence, on) {
  return presence.flatMap(r => ['requires','excludes'].flatMap(op =>
    (r[op] || []).map(other => ({text:r.fragment+' '+op+' '+other,
      invalid:on(r.fragment) && (op === 'requires' ? !on(other) : on(other))}))));
}

function mountSword(form) {
  const en = form.lang === 'en';
  const field = form.elements.namedItem('attack');
  const output = form.querySelector('output');
  const {item:id,name} = form.dataset;
  function update() {
    const attack = field.value.trim();
    const valid = validSwordAttack(attack);
    output.classList.toggle('conflict', !valid);
    const next = form.querySelector('.questNext');
    if (next) next.hidden = !valid;
    output.textContent = valid
      ? 'items.json\n' + JSON.stringify({id,name,attack}) +
        '\n\ngame/items.lua\nget_by_id(' + id + ') → ' + name + ' +' + attack
      : (en ? 'Export stopped · items.csv row 2' : '停止导出 · items.csv 第 2 行') +
        '\nattack · CF_VALIDATION_RANGE_VIOLATION\n' + (en ? 'Enter an integer from 1 to 99.' : '请输入 1 到 99 的整数。');
  }
  for (const button of form.querySelectorAll('[data-value]')) button.onclick = () => {
    field.value = button.dataset.value;
    update();
  };
  form.oninput = update;
  form.onreset = () => queueMicrotask(update);
  form.onsubmit = event => event.preventDefault();
  form.hidden = false;
  update();
}
