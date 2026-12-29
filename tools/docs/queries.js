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
