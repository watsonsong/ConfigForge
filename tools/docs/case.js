function mountCase(spec,rows) {
  const slider = document.getElementById('query');
  const result = document.getElementById('result');
  const demo = slider.parentElement;
  const options = demo.querySelector('.options');
  const diagram = demo.querySelector('.diagram');
  document.getElementById('caseTitle').textContent = spec.title;
  options.replaceChildren();
  Object.assign(slider, {name:spec.name,min:spec.min,max:spec.max,defaultValue:spec.value,value:spec.value});
  demo.hidden = false;
  const en = document.documentElement.lang === 'en';
  const tr = (zh,english) => en ? english : zh;
  const unique = field => [...new Set(rows.map(r => r[field]))];
  function add(parent, tag, text, cls) {
    const el = document.createElement(tag);
    el.textContent = text;
    if (cls) el.className = cls;
    parent.append(el);
    return el;
  }
  function control(id, caption, type, value, max) {
    const label = add(options,'label','');
    const input = add(label,'input','');
    input.id = id;
    input.type = type;
    if (type === 'checkbox') input.defaultChecked = value;
    else {
      input.min = 1;
      input.max = max;
      input.defaultValue = value;
    }
    label.append(caption);
    input.oninput = showResult;
    return input;
  }
  function card(parent, title, note, active) {
    const box = add(parent,'div','',active ? 'card active':'card');
    add(box,'b',title);
    add(box,'span',note);
    return box;
  }
  function meter(parent, value, max) {
    const bar = add(parent,'progress','');
    bar.max = max;
    bar.value = value;
    bar.setAttribute('aria-label',parent.textContent);
  }
  const cap = rows.find(r=>r.id === 2001)?.['stack.max_stack'];
  const held = slider.name === 'ore' && control('held',tr('已有','Start with ') + (cap-1) + tr(' 块矿石',' ore'),'checkbox',false);
  const badLink = slider.name === 'side' && control('badLink',tr('让 5003 依赖 5002','Make 5003 require 5002'),'checkbox',false);
  const done = slider.name === 'job' && control('done',tr('已完成 5001','Completed 5001'),'checkbox',true);
  const level = slider.name === 'job' && control('questLevel',tr('玩家等级','Level'),'range',3,15);
  const picked = [];
  function inventory(n) {
    const prior = held.checked ? cap-1 : 0;
    const rejected = prior+n > 3*cap;
    const total = rejected ? prior : prior+n;
    const slots = [];
    const grid = add(diagram,'div','','slotGrid');
    for (let i=0;i<3;i++) {
      const size = Math.max(0,Math.min(cap,total-i*cap));
      if (size) slots.push(size);
      const slot = card(grid,tr('格 ','Slot ')+(i+1),size+' / '+cap,!!size);
      meter(slot,size,cap);
    }
    return rejected ? tr('容量不足，整笔取消。保留 ','Bag full. Grant rejected. Kept ')+prior :
      slots.length + tr(' 格 → ',' slots → ') + slots.join(' + ');
  }
  const visible = side => rows.filter(r=>!r.required_tags || r.required_tags === side);
  function targets(n) {
    const grid = add(diagram,'div','','twoCols');
    const sides = ['client','server'];
    for (const side of sides) {
      const view = visible(side);
      const column = add(grid,'div','','side');
      add(column,'b',side+(side === sides[n-1]?' ●':''));
      for (const r of rows) {
        const missing = badLink.checked && r.quest_id === 5003 && !view.some(v=>v.quest_id===5002);
        const shown = view.includes(r);
        const item = card(column,r.quest_id,!shown ? tr('已过滤','Filtered') : missing ?
          tr('缺少 5002','Missing 5002') : r.title,shown);
        if (missing) item.className = 'card conflict';
      }
    }
    const side = sides[n-1];
    return side+' → '+visible(side).map(r=>r.quest_id).join(', ')+(badLink.checked ?
      tr(' · 服务端外键失效',' · Invalid server reference'):'');
  }
  function quests(n) {
    const lv = Number(level.value);
    add(diagram,'b',tr('等级 ','Level ')+lv);
    card(diagram,'5001 · '+rows.find(r=>r.quest_id===5001).title,done.checked?tr('已完成','Complete'):tr('未完成','Incomplete'),done.checked);
    const branches = add(diagram,'div','','twoCols branches');
    const unlocked = [];
    for (const r of visible('client')) {
      const requires = JSON.parse(r.prerequisite_quest_ids);
      if (!requires.includes(5001)) continue;
      const reasons = [];
      if (!requires.every(id=>id === 5001 && done.checked)) reasons.push(tr('需完成 5001','Finish 5001'));
      if (r.required_class_id && r.required_class_id !== n) reasons.push(tr('需职业 ','Class ')+r.required_class_id);
      if (!eligible([r],lv,true).length) reasons.push(tr('需等级 ','Level ')+r.min_player_level+'–'+r.max_player_level);
      if (!reasons.length) unlocked.push(r.quest_id);
      card(branches,'↳ '+r.quest_id+' · '+r.title,reasons.join(' · ') || tr('✓ 可接取','✓ Available'),!reasons.length);
    }
    return tr('可接任务','Available')+' → '+(unlocked.join(', ') || tr('无','None'));
  }
  function growth(n) {
    return unique('class_id').map(id=>{
      const {floor,next,rows:levels} = thresholds(rows,id,n);
      const title = tr('职业 ','Class ')+id+' → '+tr('等级 ','Lv. ')+floor.level;
      const box = card(diagram,title,next ? (next.min_exp-n)+tr(' 经验后升级',' XP to next level') : tr('已达最高等级','Max level'),!next);
      const track = add(box,'div','','track');
      const last = levels.at(-1).min_exp;
      meter(track,n,last);
      for (const row of levels) {
        const tick = add(track,'span',row.min_exp,'tick');
        tick.style.left = row.min_exp/last*100+'%';
      }
      return title;
    }).join('   ·   ');
  }
  function loot(n) {
    const hits = eligible(rows,n,true);
    return unique('pool_id').map(pool=>{
      const candidates = hits.filter(r=>r.pool_id===pool);
      const draws = picked.filter(r=>r.pool_id===pool);
      const left = unpicked(candidates,draws,'group');
      const total = totalWeight(left);
      const heading = tr('池 ','Pool ')+pool;
      const section = card(diagram,heading,draws.length ? tr('抽取记录 ','Draws ')+draws.map(r=>r.item_id).join(' → ') :
        candidates.length ? tr('同组只取一次','One reward per group') : tr('无掉落','No drops'),!!total);
      for (const r of candidates) {
        const line = add(section,'div','','odds');
        add(line,'span',r.item_id+' · '+tr('组 ','Group ')+r.reward_group);
        const percent = left.includes(r) ? 100*r.weight/total : 0;
        meter(line,percent,100);
        add(line,'b',percent ? Number(percent.toFixed(1))+'%' : draws.includes(r) ? tr('已抽','Won'):tr('互斥','Excluded'));
      }
      if (total) {
        const draw = add(section,'button',tr('抽取一次','Draw once'));
        draw.type = 'button';
        draw.onclick = () => {
          picked.push(byTicket(left,Math.floor(Math.random()*total)));
          showResult();
          diagram.querySelectorAll('.card')[unique('pool_id').indexOf(pool)].querySelector('button')?.focus({preventScroll:true});
        };
      }
      return heading+' → '+(candidates.map(r=>r.item_id).join(', ') || tr('无掉落','No drops'));
    }).join('   ·   ');
  }
  function showResult() {
    const n = Number(slider.value);
    document.getElementById('current').textContent = n;
    diagram.replaceChildren();
    result.textContent = ({ore:inventory,side:targets,job:quests,xp:growth,level:loot})[slider.name](n);
  }
  slider.oninput = () => {picked.length = 0; showResult();};
  document.getElementById('resetCase').onclick = () => {
    for (const input of demo.querySelectorAll('input')) {
      if (input.type === 'checkbox') input.checked = input.defaultChecked;
      else input.value = input.defaultValue;
    }
    slider.oninput();
  };
  showResult();
}
