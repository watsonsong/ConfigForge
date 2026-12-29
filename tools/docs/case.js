const slider = document.getElementById('query');
const result = document.getElementById('result');
const en = document.documentElement.lang === 'en';
function showResult() {
  const n = Number(slider.value);
  document.getElementById('current').textContent = n;
  if (slider.name === 'ore') {
    const cap = rows.find(r => r.id === 2001)['stack.max_stack'];
    const slots = Array.from({length:Math.ceil(n / cap)}, (_,i) => Math.min(cap,n - i * cap));
    result.textContent = slots.length + (en ? ' slots → ' : ' 格 → ') + slots.join(' + ');
  } else if (slider.name === 'side' || slider.name === 'job') {
    const side = slider.name === 'side' && n === 2 ? 'server' : 'client';
    const visible = rows.filter(r => !r.required_tags || r.required_tags === side);
    const hits = slider.name === 'side' ? visible : eligible(visible,3,true).filter(r =>
      (!r.required_class_id || r.required_class_id === n) && r.quest_id !== 5001 &&
      JSON.parse(r.prerequisite_quest_ids).every(id => id === 5001));
    result.textContent = side + ' → ' + (hits.map(r => r.quest_id).join(', ') || (en ? 'None':'无'));
  } else if (slider.name === 'xp') {
    result.textContent = [...new Set(rows.map(r => r.class_id))].map(id => {
      const {floor} = thresholds(rows, id, n);
      return (en ? 'Class ' : '职业 ') + id + ' → ' + (en ? 'Lv. ' : '等级 ') + (floor?.level ?? '—');
    }).join('   ·   ');
  } else {
    const hits = eligible(rows, n, true);
    result.textContent = [...new Set(rows.map(r => r.pool_id))].map(id => {
      const ids = hits.filter(r => r.pool_id === id).map(r => r.item_id);
      return (en ? 'Pool ' : '池 ') + id + ' → ' + (ids.join(', ') || (en ? 'No drops' : '无掉落'));
    }).join('   ·   ');
  }
}
slider.oninput = showResult;
showResult();
