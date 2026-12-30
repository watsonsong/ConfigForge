// Use the tutorial's example row, visibility rule and live form selections.
function setupHome() {
  mountSword(byId('home').querySelector('.swordDemo'));
  const offline = location.protocol === 'file:';
  const privacy = byId('onlyServer');
  const client = byId('showClient');
  const server = byId('showServer');
  byId('sampleIcon').append(document.querySelector('.icon svg').cloneNode(true));
  const topicButtons = [...document.querySelectorAll('[data-topic]')];
  function chooseTopic(selected) {
    for (const button of topicButtons) button.setAttribute('aria-pressed', button === selected);
    let topic;
    for (const link of document.querySelectorAll('.courses a')) {
      const key = link.hash.slice(5);
      if (topicButtons.some(button => button.dataset.topic === key)) topic = key;
      link.hidden = topic !== selected.dataset.topic;
    }
  }
  for (const button of topicButtons) button.onclick = () => chooseTopic(button);
  chooseTopic(topicButtons[0]);

  const caseButtons = document.querySelectorAll('[data-case]');
  function chooseCase(button) {
    const id = button.dataset.case;
    const spec = labData.cases[id];
    caseButtons.forEach(b => b.setAttribute('aria-pressed',b === button));
    byId('caseIntro').textContent = spec.intro;
    const page = document.querySelector('article[data-page="zh-CN/'+id+'/"]');
    byId('caseLink').href = offline ? '#'+page.id : page.dataset.page;
    mountCase(spec,labData[spec.field]);
  }
  caseButtons.forEach(button => {
    button.onclick = () => chooseCase(button);
    for (const lang of ['zh-CN','en']) {
      const article = byId(lang+'-'+button.dataset.case);
      article?.querySelector('a[href="#case-gallery"]')?.addEventListener('click',()=>{
        if (button.getAttribute('aria-pressed') !== 'true') chooseCase(button);
      });
    }
  });
  chooseCase(caseButtons[0]);
  const inspect = byId('inspectItem');
  for (const row of labData.items) inspect.add(new Option(row.id + ' · ' + row.name, row.id));
  inspect.value = '2001';
  inspect.oninput = () => {
    const hits = labData.incoming[inspect.value];
    const labels = {game_rules:'初始道具', loot_pools:'掉落池', quests:'任务消耗'};
    const groups = new Map();
    for (const hit of hits) {
      if (!groups.has(hit.table)) groups.set(hit.table, []);
      groups.get(hit.table).push(hit);
    }
    byId('incoming').textContent = hits.length ? groups.size + ' 张表 · ' + hits.length + ' 处直接引用' : '未发现直接引用';
    const list = byId('refGroups');
    list.replaceChildren();
    list.hidden = !hits.length;
    byId('traceItem').hidden = !groups.has('loot_pools');
    function append(parent, tag, text) {
      const child = document.createElement(tag);
      child.textContent = text;
      parent.append(child);
      return child;
    }
    for (const [table, refs] of groups) {
      const group = append(list, 'details', '');
      const summary = append(group, 'summary', labels[table] || table);
      append(summary, 'b', refs.length + ' 处');
      append(summary, 'span', table);
      for (const hit of refs) {
        const row = append(group, 'div', '');
        if (hit.key !== '<object>') append(row, 'strong', hit.key);
        append(row, 'code', hit.field);
        append(row, 'span', hit.file + ':' + hit.row);
      }
    }
    byId('refCommand').textContent = 'config-forge refs --project standard/ConfigForge.toml --target client --table items --key ' + inspect.value;
  };
  inspect.oninput();
  byId('traceItem').onclick = () => {
    freshStart();
    byId('sourceItem').value = inspect.value;
  };
  const hide = byId('hideSkin');
  hide.onchange = refresh;
  byId('restoreSkin').onclick = () => { hide.checked = false; refresh(); hide.focus(); };
  byId('studyLink').onclick = () => {
    const clientView = target.value;
    const privateLimit = privacy.checked;
    freshStart();
    target.value = clientView;
    byId('private').checked = privateLimit;
    byId('restricted').checked = hide.checked;
  };
  function refresh() {
    const limit = visited.size ? byId('value').value : amount();
    const invalid = visited.size && cellFailure() !== 3;
    const row = itemFields(limit, '17', true);
    const visible = grantVisible();
    const result = itemFields(limit, '17', visible);
    privacy.checked = byId('private').checked;
    client.setAttribute('aria-pressed', target.value === 'client');
    server.setAttribute('aria-pressed', target.value === 'server');
    byId('sourceRow').replaceChildren(...[...Object.keys(row), ...Object.values(row)].map(value => {
      const span = document.createElement('span');
      span.textContent = value;
      return span;
    }));
    byId('sampleFile').textContent = target.value + '/items.json';
    const broken = target.value === 'client' && hide.checked;
    byId('restoreSkin').hidden = !broken || invalid;
    if (invalid) {
      byId('sampleHint').textContent = '暂停导出';
      byId('sampleData').textContent = '第 2 节的发放上限需要正整数。进入目标过滤实验可修复。';
      return;
    }
    if (broken) {
      byId('sampleHint').textContent = '外键检查失败';
      byId('sampleData').textContent = 'items[101].skin_id → skins[17] · 客户端看不到这行，停止导出';
      return;
    }
    byId('sampleHint').textContent = visible ? '包含发放上限' : '已过滤发放上限';
    byId('sampleData').textContent = JSON.stringify(result).replaceAll(',"', ', "');
  }
  client.onclick = () => { target.value = 'client'; refresh(); };
  server.onclick = () => { target.value = 'server'; refresh(); };
  privacy.onchange = () => { byId('private').checked = privacy.checked; refresh(); };
  return refresh;
}
