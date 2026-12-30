import { inventory } from './reference.mjs';
import { runtimeLanguages } from './journey.mjs';
import { commands } from './cli-commands.mjs';
import { scenarios } from './game-cases.mjs';
import { buildFlags } from './cli-reference.mjs';
// Exercise the generated offline page with real form, navigation and reset events.
import { mkdirSync, readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';

function exercise() {
  const el = id => document.getElementById(id);
  function expect(id, text) {
    if (!el(id).textContent.includes(text)) throw Error(id + ' expected ' + text + ', got ' + el(id).textContent);
  }
  function go(key) {
    location.hash = 'lab-' + key;
    route();
    if (el('lab-' + key).hidden || document.documentElement.scrollWidth > innerWidth)
      throw Error('Hidden or overflowing lesson ' + key);
  }
  function set(id, value) {
    el(id).value = value;
    el(id).dispatchEvent(new Event('input', {bubbles:true}));
  }
  if (document.body.dataset.start) {
    if (!el('lab').hidden || !el('design-0').textContent.includes('快速开始')) throw Error('Manual landing');
    if (!el('dsl').querySelector('.language-cfs') || !el('design-0').textContent.includes('sword/ConfigForge.cfs')) throw Error('CFS path');
    set('filterTitles','注解与业务规则');
    if (document.querySelectorAll('#contents .taskTitle:not([hidden])').length !== 1) throw Error('Task search');
    set('filterTitles','');
    if (!el('home').hidden) throw Error('Offline manual opened home');
    route('https:');
    if (el('home').hidden || document.documentElement.scrollWidth > innerWidth ||
        document.querySelector('.layout').offsetWidth) throw Error('Online landing');
    if (el('sampleData').textContent.includes('grant_limit')) throw Error('Private field exposed');
    const note = document.querySelector('.measureNote');
    if (parseFloat(getComputedStyle(note).fontSize) >= parseFloat(getComputedStyle(document.body).fontSize))
      throw Error('Missing caption hierarchy');
    const demo = el('home').querySelector('.swordDemo');
    demo.querySelector('[data-value="150"]').click();
    if (!demo.innerText.includes('CF_VALIDATION_RANGE_VIOLATION')) throw Error('Sword range check');
    demo.querySelector('[data-value="15"]').click();
    if (!demo.innerText.includes('get_by_id(1001) → Iron Sword +15')) throw Error('Sword readback');
    const cases = document.querySelectorAll('[data-case]');
    if (cases.length !== 5) throw Error('Missing demos');
    for (const button of cases) {
      button.click();
      const id = button.dataset.case;
      if (!el('result').textContent || el('caseLink').hash !== '#zh-CN-' + id ||
          document.documentElement.scrollWidth > innerWidth) throw Error('Offline preview: ' + id);
      for (const lang of ['zh-CN','en']) {
        const article = el(lang+'-'+id);
        location.hash = article.id;
        window.dispatchEvent(new Event('hashchange'));
        if (article.hidden || !article.offsetWidth || !article.innerText.includes('cases/run.py '+id) ||
            !article.innerText.includes('PASS ') || !article.querySelector('.language-toml') ||
            !article.querySelector('.language-rust')) throw Error('Incomplete local case '+article.id);
        if (lang==='zh-CN' && document.querySelector('.switchDocs').hash !== '#en-'+id)
          throw Error('Offline language peer '+id);
      }
      el('en-'+id).querySelector('[href="#en-quick-start-runnable-game-examples"]').click();
      route();
      const back = el('en-quick-start').querySelector('[href="#en-'+id+'"]');
      if (el('en-quick-start').hidden || !back) throw Error('English case list '+id);
      back.click();
      window.dispatchEvent(new Event('hashchange'));
      if (el('en-'+id).hidden) throw Error('English case return '+id);
      document.querySelector('.switchDocs').click();
      window.dispatchEvent(new Event('hashchange'));
      cases[(Array.from(cases).indexOf(button)+1)%cases.length].click();
      el('zh-CN-'+id).querySelector('[href="#case-gallery"]').click();
      route();
      if (el('home').hidden || button.getAttribute('aria-pressed')!=='true') throw Error('Case return '+id);
    }
    const links = [...el('home').querySelectorAll('.proofLinks a')];
    if (links.length !== 3 || links.some(link => !el(decodeURIComponent(link.hash.slice(1)))) ||
        !links[0].textContent.includes('4 处引用'))
      throw Error('Missing product evidence');
    if (links[0].hash !== '#editing-quest-5001' ||
        !el('error-codes').querySelector('a[href="#editing-quest-5001"]') ||
        !el('en-errors').querySelector('a[href="#en-editing-quest-5001"]')) throw Error('Local review links');
    expect('design-0','cases/read_sword.py 16');
    expect('incoming','4 处直接引用');
    expect('incoming','3 张表');
    const refs = el('refGroups');
    if (refs.querySelector('[open]') || refs.children.length !== 3) throw Error('Reference summary');
    refs.lastElementChild.querySelector('summary').click();
    if (!refs.innerText.includes('quests.csv:3') || document.documentElement.scrollWidth > innerWidth) throw Error('Reference details');
    if (/yaml/i.test(el('home').innerText)) throw Error('Unexpected format on landing page');
    set('inspectItem',2003);
    expect('incoming','1 张表 · 1 处直接引用');
    set('inspectItem',3002);
    expect('refCommand','--key 3002');
    expect('incoming','未发现直接引用');
    if (refs.children.length || !el('traceItem').hidden) throw Error('Stale references');
    el('hideSkin').click();
    expect('sampleHint','外键检查失败');
    el('showServer').click();
    expect('sampleHint','包含发放上限');
    el('showClient').click();
    el('restoreSkin').click();
    expect('sampleHint','已过滤');
    el('showServer').click();
    expect('sampleData', 'grant_limit');
    el('showClient').click();
    el('onlyServer').click();
    expect('sampleData', 'grant_limit');
    go('forge');
    expect('json', 'grant_limit');
    el('private').click();
    document.querySelector('.wordmark').click();
    route();
    if (!el('onlyServer').checked || el('home').hidden) throw Error('Return from lesson');
    go('types');
    set('value', '三');
    location.hash = 'home';
    route();
    expect('sampleHint', '暂停导出');
    go('forge');
    el('repair').click();
    location.hash = 'home';
    route();
    expect('sampleHint', '已过滤');
    const topics = document.querySelectorAll('[data-topic]');
    for (const [i, size] of [7,3,6,2].entries()) {
      topics[i].click();
      if (document.querySelectorAll('.courses a:not([hidden])').length !== size)
        throw Error('Incorrect topic ' + i);
    }
    document.querySelector('.manualLinks a').click();
    route();
    if (!el('home').hidden || !document.querySelector('.layout').offsetWidth) throw Error('Home to manual');
    el('filterTitles').value = 'Agent Skill';
    el('filterTitles').dispatchEvent(new Event('input'));
    if (!el('empty').hidden) throw Error('Skill topic not searchable');
    el('filterTitles').value = '';
    el('filterTitles').dispatchEvent(new Event('input'));
  }
  go('sword');
  expect('explain','+10');
  el('invalidAttack').click();
  expect('outTitle','停止导出');
  el('validAttack').click();
  expect('explain','+15');
  go('types');
  set('value', '三');
  el('next').click();
  route();
  if (el('hold').hidden) throw Error('Lost prior invalid value');
  el('standalone').click();
  if (!el('hold').hidden) throw Error('Independent start blocked');
  go('visibility');
  set('fk', '99');
  el('next').click();
  route();
  if (el('hold').hidden) throw Error('Missing prior FK error');
  for (const step of document.querySelectorAll('.steps a')) {
    step.click();
    route();
    if (!el('hold').hidden || el(step.hash.slice(1)).hidden)
      throw Error('Cannot open independently: ' + step.hash);
  }
  go('forgecheck');
  expect('next', '查询入口');
  go('lookup');
  expect('comparison', 'Iron Ore');
  set('itemId', 404);
  expect('explain', 'None');
  el('duplicate').click();
  expect('status', '重复键');
  set('lookupKey', 'rarity');
  expect('status', '4 行');
  set('lookupKey', 'pool');
  set('lookupPool', 200);
  expect('status', '3001');
  go('growth');
  expect('scope', '当前 3 级');
  set('job', 2);
  expect('explain', '50 经验');
  set('xp', 400);
  set('neighbor', 'ceil');
  expect('status', '3 级');
  set('neighbor', 'next');
  expect('status', 'None');
  go('tickets');
  for (const strategy of ['prefix', 'linear']) {
    set('strategy', strategy);
    for (const [ticket, item] of [[49,2001],[50,2002],[79,2002],[80,2003]]) {
      set('ticket', ticket);
      expect('status', String(item));
    }
  }
  [5,3,2].forEach((n,i) => set('weight'+i,n));
  expect('explain', '不能导出');
  el('simulate').click();
  expect('comparison', '实测');
  set('weight1',0);
  expect('status','无效');
  el('resetLesson').click();
  expect('scope', '票号 50');
  go('exclusion');
  for (const [mode,second] of [['repeat',2001],['row',2002],['group',2003]]) {
    set('policy', mode);
    el('drawOne').click();
    el('drawOne').click();
    expect('explain','2001 → '+second);
  }
  set('quantity',3);
  expect('status','None');
  if (!el('drawOne').disabled) throw Error('Draw should be blocked');
  go('intervals');
  expect('status','0 行');
  set('playerLevel',20);
  expect('status','3 行');
  set('bounds','left_closed');
  expect('status','0 行');
  set('levelPool',200);
  expect('status','2 行');
  el('forbid').click();
  expect('status','重叠');
  go('origins');
  expect('comparison','池 100');
  set('sourceItem',3002);
  expect('status','0 个');
  set('relationKind','inverted');
  expect('status','2 个');
  set('questTarget','server');
  expect('status','1 个');
  set('relationKind','condition');
  set('itemPrice',8);
  expect('status','0 行');
  go('dense');
  set('lowId', 1001);
  expect('scope', '1003');
  set('spanSize', 12);
  expect('comparison', '25.0%');
  set('spanSize', 13);
  expect('status', '超过上限');
  set('rowCount', 5000000);
  el('spanLimit').click();
  expect('status', '可用 dense');
  set('spanSize', 16777217);
  expect('status', '超过上限');
  set('spanSize', 3);
  expect('status', '跨度无效');
  el('resetLesson').click();
  expect('comparison', '100.0%');
  go('enums');
  set('kindText','stroy');
  expect('status','未知枚举值');
  el('resetLesson').click();
  expect('status','通过');
  go('costs');
  expect('comparison','2002');
  set('secondAmount',0);
  expect('status','数量无效');
  set('secondAmount',3);
  set('secondItem',404);
  expect('status','引用不存在');
  el('resetLesson').click();
  expect('status','通过');
  go('fragments');
  set('itemSource',1);
  expect('status','通过');
  const attr = document.querySelector('#fragmentChoices input[value=attributes]');
  attr.click();
  expect('explain','skill requires attributes');
  attr.click();
  document.querySelector('#fragmentChoices input[value=stack]').click();
  expect('explain','stack excludes attributes');
  el('resetLesson').click();
  expect('status','通过');
  expect('scope','materials.csv');
  go('cost');
  expect('json', '1 × 10');
  set('drawCount', 10000);
  expect('json', '10000 × 10');
  set('poolSize', 3);
  expect('json', '10000 × 2');
  el('dynamicPool').click();
  expect('comparison', '不适用');
  el('resetAll').click();
  go('exclusion');
  expect('explain','已抽取 无');
}

async function exerciseLesson() {
  const form = name => document.querySelector('[data-lesson="' + name + '"]');
  const change = (name, key, value, expected) => {
    const field = form(name).elements.namedItem(key);
    if (field.type === 'checkbox') field.checked = value;
    else field.value = value;
    field.dispatchEvent(new Event('input', {bubbles:true}));
    const output = form(name).querySelector('output');
    if (!output.offsetWidth || !output.textContent.includes(expected)) throw Error(name + ': ' + output.textContent);
  };
  if (form('sword')) {
    change('sword','attack','15','+15');
    change('sword','attack','150','CF_VALIDATION_RANGE_VIOLATION');
    change('sword','attack','abc','CF_VALIDATION_RANGE_VIOLATION');
    change('sword','attack','16','+16');
  }
  if (form('kind')) {
    change('kind','quest_type','stroy','CF_DATA_INVALID_TYPE');
    change('kind','quest_type','side','Valid');
    change('cost','amount',0,'CF_VALIDATION_RANGE_VIOLATION');
    change('cost','amount',3,'× 3');
    change('cost','item_id',404,'CF_VALIDATION_FOREIGN_KEY');
    change('fragments','attributes',false,'skill requires attributes');
    change('fragments','attributes',true,'passed');
    change('fragments','stack',true,'stack excludes attributes');
  }
  for (const entry of document.querySelectorAll('form[data-lesson]')) {
    entry.querySelector('button[type=reset]').click();
    await Promise.resolve();
    if (entry.querySelector('.conflict') || document.documentElement.scrollWidth > innerWidth)
      throw Error('Lesson reset or width: ' + entry.dataset.lesson);
  }
}

function exerciseReview(languages) {
  const initial = location.href;
  const sword = document.querySelector('#try-sword');
  const advance = sword.querySelector('.questNext');
  const local = !!document.querySelector('#contents');
  if (local) route('https:');
  const names = [...document.querySelectorAll('.support .languages span')];
  const actions = document.querySelector(local?'.pitch .actions':'.buttons');
  if (document.querySelector('.support a') || names.length!==languages.length || names.some((name,i)=>{
    const rect = name.getBoundingClientRect();
    return name.textContent!==languages[i] || !name.offsetWidth || rect.left<0 || rect.right>innerWidth ||
      rect.bottom>Math.min(innerHeight,actions.getBoundingClientRect().top);
  })) throw Error('Missing or clipped language in the first viewport');
  if (actions.querySelectorAll('a').length!==2 || actions.getBoundingClientRect().bottom>innerHeight)
    throw Error('Missing first-screen demo actions');
  sword.querySelector('[data-value="150"]').click();
  if (!advance.hidden) throw Error('Quest offered after failed export');
  sword.querySelector('[data-value="15"]').click();
  if (advance.hidden || advance.hash!=='#try-quest') throw Error('Missing quest preview');
  function follow(link) {
    link.click();
    if (local) route();
    const panel = document.querySelector(link.hash);
    if (!panel.offsetWidth || panel.scrollWidth>panel.clientWidth+1) throw Error('Hidden or clipped '+link.hash);
  }
  follow(advance);
  const root = document.querySelector('.questReview');
  const pick = selector => root.querySelector(selector);
  const cost = pick('select');
  const next = pick('.reviewNext');
  const check = (index, value, token) => {
    const visible = [...root.querySelectorAll('[data-panel]')].filter(el=>!el.hidden);
    if (visible.length!==1 || visible[0]!==root.querySelectorAll('[data-panel]')[index] ||
        cost.value!==value || !visible[0].textContent.includes(token) || root.scrollWidth>root.clientWidth+1)
      throw Error('Quest review step '+index+' '+value);
  };
  check(0,'2001','quests.csv:3');
  if (root.querySelectorAll('li:not([hidden])').length!==4) throw Error('Client references');
  pick('[data-side=server]').click();
  if (root.querySelectorAll('li:not([hidden])').length!==3 || !pick('li[data-only]').hidden)
    throw Error('Server reference visibility');
  next.click();
  check(1,'404','CF_VALIDATION_FOREIGN_KEY');
  if (!pick('.reviewError a').hash.endsWith('cf_validation_foreign_key')) throw Error('Diagnostic link');
  cost.value = '2003';
  cost.dispatchEvent(new Event('change'));
  check(2,'2003','Health Herb');
  next.click();
  check(3,'2003','quests.lua');
  if (root.querySelectorAll('.reviewFiles span').length!==4) throw Error('Quest files');
  next.click();
  check(4,'2003','Health Herb');
  if (!pick('.reviewActions a').hash.endsWith('quest-5001')) throw Error('Review guide');
  if (pick('.readerNext').hidden || pick('.readerNext').hash!=='#try-readers') throw Error('Missing reader handoff');
  follow(pick('.readerNext'));
  const trial = document.querySelector('#try-readers');
  for (const lang of ['cpp','csharp']) {
    const button = trial.querySelector('[data-reader='+lang+']');
    button.click();
    const panel = trial.querySelector('[data-language='+lang+']');
    const anchor = panel.querySelector('a');
    const details = panel.querySelector('details');
    details.open = true;
    if (!panel.offsetWidth || trial.querySelectorAll('[data-language]:not([hidden])').length!==1 ||
        button.getAttribute('aria-pressed')!=='true' || !panel.textContent.includes('PASS '+lang) ||
        !panel.textContent.includes('cases/run.py '+lang+' --output demo-'+lang) ||
        !details.textContent.includes('LookupItemId(data)') || trial.scrollWidth>trial.clientWidth+1 ||
        !anchor.hash || (local && !document.getElementById(decodeURIComponent(anchor.hash.slice(1)))))
      throw Error('Reader handoff '+lang);
    details.open = false;
  }
  history.replaceState(null,'',initial);
  if (local) route();
  next.click();
  check(0,'2001','5003');
  if (pick('li[data-only]').hidden) throw Error('Review did not reset');
  pick('[data-step]:last-child').click();
  cost.value='404';
  cost.dispatchEvent(new Event('change'));
  check(1,'404','CF_VALIDATION_FOREIGN_KEY');
  pick('[data-step]').click();
}

function exerciseCase() {
  const input = document.getElementById('query');
  const result = document.getElementById('result');
  if (document.documentElement.scrollWidth > innerWidth || !result.offsetWidth) throw Error('Case layout');
  function check(value, text) {
    input.value = value;
    input.dispatchEvent(new Event('input'));
    if (!result.textContent.includes(text)) throw Error('Case result: ' + result.textContent);
  }
  const en = document.documentElement.lang === 'en';
  if (input.name === 'ore') {
    check(999, '→ 999');
    check(1001, '999 + 2');
    document.getElementById('held').click();
    check(3, '999 + 2');
    check(2000, en ? 'rejected' : '整笔取消');
    if (document.querySelector('.slotGrid progress').value !== 998) throw Error('Grant mutated full bag');
  } else if (input.name === 'side') {
    check(1, '5001, 5002, 5003');
    check(2, '5001, 5003, 5004');
    document.getElementById('badLink').click();
    if (document.querySelectorAll('.conflict').length !== 1) throw Error('Expected one invalid server reference');
  } else if (input.name === 'job') {
    check(1, en ? 'None' : '无');
    check(2, '5002');
    check(3, '5003');
    const lv = document.getElementById('questLevel');
    lv.value = 2;
    check(3, en ? 'None' : '无');
    lv.value = 3;
    document.getElementById('done').click();
    check(3, en ? 'None' : '无');
  } else if (input.name === 'xp') {
    check(350, en ? 'Class 2 → Lv. 2' : '职业 2 → 等级 2');
    if (!document.querySelector('.diagram').textContent.includes(en?'50 XP':'50 经验')) throw Error('Missing XP progress');
    check(400, en ? 'Class 2 → Lv. 3' : '职业 2 → 等级 3');
  } else {
    check(20, '2001, 2002, 2003');
    const pool = () => document.querySelector('.diagram .card');
    pool().querySelector('button').click();
    if (!pool().textContent.includes('100%') && !pool().textContent.includes('62.5%')) throw Error('Weight normalization');
    pool().querySelector('button').click();
    if (pool().querySelector('button') || !pool().textContent.includes(en?'Excluded':'互斥')) throw Error('Reward group exclusion');
    check(23, en ? 'No drops' : '无掉落');
    check(23, '3001, 4001');
  }
  document.getElementById('resetCase').click();
  if (input.value !== input.defaultValue || document.documentElement.scrollWidth > innerWidth)
    throw Error('Case reset or width');
}

const dir = mkdtempSync(path.join(process.env.AGENT_WORK, 'labs-'));
const browser = process.env.CHROME || (process.platform === 'darwin'
  ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' : 'google-chrome');
async function exerciseReader(edition, flags, commands, catalogs) {
  const pick = s => document.querySelector(s);
  const local = !!pick('#contents');
  if (['Manual','en','zh-CN'].includes(edition)) {
    const links = [...document.querySelectorAll('.proofLinks a')].slice(1);
    const english = edition === 'en';
    const destinations = english ? ['built-in-validators','filter-rows-and-fields-by-target'] : ['内置校验器','52-exportview-过滤规则'];
    if (links.length!==2 || links.some((link,i)=>decodeURIComponent(link.hash)!=='#'+(local?['parameters-','design-5-'][i]:'')+destinations[i]))
      throw Error('Incorrect validation link '+edition);
    const groups = [...document.querySelectorAll('.benchGroup')];
    if (groups.length!==2) throw Error('Missing performance details');
    for (const [i,group] of groups.entries()) {
      group.open = true;
      if (group.querySelectorAll('tbody tr').length!==[6,18][i] || group.scrollWidth>group.clientWidth+1)
        throw Error('Performance details '+edition+' '+i);
      group.open = false;
    }
    const detail = pick('.excelDetail');
    detail.open = true;
    const table = detail.querySelector('.measurements');
    const rows = [...table.tBodies[0].rows];
    const bars = [...document.querySelectorAll('.benchChart .duration')];
    const max = Math.max(...rows.map(row=>parseFloat(row.cells[2].textContent)));
    if (bars.length!==rows.length || bars.some((bar,i)=>{
      const time = rows[i].cells[2].textContent;
      return bar.querySelector('strong').textContent!==time || bar.scrollWidth>bar.clientWidth+1 ||
        Math.abs(parseFloat(bar.querySelector('i').style.width)-100*parseFloat(time)/max)>.02;
    })) throw Error('Chart differs from measured medians '+edition);
    if (rows.length < 3 || !table.tHead.textContent.includes('Excel') || !table.tHead.textContent.includes('RSS') ||
        rows.some(row => row.cells.length !== 7 || !/^[0-9.]+ [MG]iB$/.test(row.cells[4].textContent) ||
          [...row.cells].some(cell => cell.clientWidth && cell.scrollWidth > cell.clientWidth + 1)))
      throw Error('Missing or clipped benchmark values');
    detail.open = false;
  }
  if (edition==='Manual' || edition.endsWith('/quick-start')) {
    const input = pick('.packageCheck input');
    const manifest = {cwd:'.',version:'0.0.1',projects:['sword/ConfigForge.cfs'],readers:['cases/read_sword.py']};
    const check = async data => {
      const files = new DataTransfer();
      const json = JSON.stringify(data);
      files.items.add(new File([json],'examples.json'));
      input.files = files.files;
      // Avoid a race between Blob IPC and headless Chrome's virtual clock.
      input.files[0].text = async () => json;
      await input.onchange();
      return input.closest('details').querySelector('[role=status]').textContent;
    };
    const old = await check(manifest);
    const pinned = pick('main small')?.textContent.match(/^ConfigForge (\S+)$/)?.[1];
    if (pinned) {
      if (!old.includes('≠') || old.includes('read_sword')) throw Error('Mismatched version');
      manifest.version = pinned;
    }
    const compatible = await check(manifest);
    if (compatible.includes('read_sword.lua') || !compatible.includes('read_sword.py 15')) throw Error('Old manifest '+compatible);
    manifest.readers.push('cases/read_sword.lua','unsafe.sh');
    const current = await check(manifest);
    if (!current.includes('read_sword.lua 15') || current.includes('unsafe.sh')) throw Error('Unexpected commands');
    const readers = {json:'json_reader',bin:'binary_reader',messagepack:'messagepack_reader'};
    const sdk = {version:manifest.version,package:'runtime',runtimeReaderContract:'1.0',languages:{cpp:{...readers,json:'rapidjson_reader',messagepack:'msgpackc_reader'},csharp:readers}};
    if (!(await check(sdk)).includes('Runtime '+sdk.version)) throw Error('Runtime manifest');
    const link = input.closest('details').querySelector('[role=status] a');
    if (!link || (local && !document.getElementById(decodeURIComponent(link.hash.slice(1))))) throw Error('Runtime route');
    delete sdk.languages.cpp;
    await check(sdk);
    if (input.closest('details').querySelector('[role=status] a')) throw Error('Accepted missing C++ readers');
    if ((await check({})).includes('read_sword')) throw Error('Stale command list');
  }
  if (edition==='Manual' || edition.endsWith('/parameters')) {
    for (const en of local ? [false,true] : [edition.startsWith('en/')]) {
      const prefix = local ? (en?'en-parameters-':'parameters-') : '';
      for (const [i,heading] of (en?['built-in-validators','export-types']:['内置校验器','导出类型']).entries()) {
        const table = document.getElementById(prefix+heading).nextElementSibling;
        const links = [...table.querySelectorAll('a')];
        if (links.map(a=>a.textContent).sort().join()!==catalogs[i].slice().sort().join())
          throw Error('Incomplete example links '+heading);
        for (const link of links) {
          const id = decodeURIComponent(link.hash.slice(1));
          if (!id || (local && !link.getAttribute('href').startsWith('#'))) throw Error('External example '+link.href);
          if (!local && !i) continue;
          const section = document.getElementById(id);
          let node = section?.nextElementSibling, code = '', diagnostic;
          while (node && !/^H[1-6]$/.test(node.tagName)) {
            code += node.textContent;
            diagnostic ||= node.querySelector('a[href*="cf_validation_"]');
            node = node.nextElementSibling;
          }
          if (!code.includes((i?'type':'kind')+' = "'+link.textContent+'"') ||
              (!i && !document.getElementById(diagnostic?.hash.slice(1))))
            throw Error('Wrong example or diagnostic '+id);
        }
      }
    }
  }
  if (edition.endsWith('/parameters') || edition.endsWith('/cli')) {
    const tables = [...document.querySelectorAll('table')];
    if (edition.endsWith('/parameters') && tables.length<10) throw Error('Missing parameter tables');
    if (document.documentElement.scrollWidth>innerWidth || tables.some(t=>t.getBoundingClientRect().right>innerWidth+1))
      throw Error('Wide reference '+edition);
    if (innerWidth<600 && [...document.querySelectorAll('pre')].some(pre=>pre.scrollWidth>pre.clientWidth+1))
      throw Error('Command does not wrap');
    if (edition.endsWith('/parameters')) return;
  }
  if (!local && /\/(tutorial|index-tutorial|modeling|relations|engine-mappings|validators|validation-recipes|configuration|assets|indexes|index-operations|validation-report|schema-docs|first-project)$/.test(edition)) {
    const paired = document.querySelectorAll('main [data-peer]');
    if (paired.length<2) throw Error('Missing section peers '+edition);
    for (const section of paired) {
      location.hash = section.id;
      window.dispatchEvent(new Event('hashchange'));
      if (section.dataset.peerPage && !pick('header a[lang]').pathname.includes('/'+section.dataset.peerPage+'/'))
        throw Error('Cross-chapter reader '+section.id);
      if (decodeURIComponent(pick('header a[lang]').hash.slice(1)) !== section.dataset.peer ||
          document.documentElement.scrollWidth>innerWidth) throw Error('Page peer '+section.id);
    }
    return;
  }
  const copy = pick('.codeTools button');
  if (!copy) throw Error('Missing copy button');
  let copied;
  Object.defineProperty(navigator,'clipboard',{configurable:true,value:{
    writeText: async text => { copied = text; }
  }});
  await copy.onclick();
  if (!copied || copied !== copy.parentElement.nextElementSibling.querySelector('code').textContent)
    throw Error('Clipboard text differs');
  const press = (el,key,ctrlKey=false) => el.dispatchEvent(new KeyboardEvent('keydown',{key,ctrlKey,bubbles:true,cancelable:true}));
  if (edition.endsWith('/cli') || edition==='Manual') {
    if (edition==='Manual') {
      location.hash='design-6---jobs';
      window.dispatchEvent(new Event('hashchange'));
    }
    const write = navigator.clipboard.writeText;
    const exec = document.execCommand;
    navigator.clipboard.writeText = async () => {throw Error('Clipboard disabled');};
    document.execCommand = () => false;
    const sample = [...document.querySelectorAll('.codeTools button')].find(button=>button.offsetWidth);
    await sample.onclick();
    const code = sample.closest('.codePanel').querySelector('code');
    if (!getSelection().containsNode(code,true) || !getSelection().toString()) throw Error('Manual code selection');
    getSelection().removeAllRanges();
    const share = edition==='Manual' ? pick('#design-6---jobs .shareTopic') : pick('#--jobs .shareTopic');
    share.click();
    await Promise.resolve();
    const field = pick('.shareNotice input');
    if (document.activeElement!==field || field.selectionStart!==0 || field.selectionEnd!==field.value.length ||
        !field.value.endsWith('/cli/#--jobs')) throw Error('Manual link selection');
    pick('.shareNotice button').click();
    navigator.clipboard.writeText = write;
    document.execCommand = exec;
  }
  press(window,'k',true);
  const dialog = pick('.docFinder');
  const query = text => {
    const input = dialog.querySelector('input');
    input.value = text;
    input.dispatchEvent(new Event('input'));
    return dialog.querySelector('a');
  };
  if (!local) {
    for (let i=0;i<30 && !window.configForgeSearch;i++) await new Promise(resolve=>setTimeout(resolve,10));
    if (!window.configForgeSearch) throw Error('Missing local search index');
  }
  const input = dialog.querySelector('input');
  if (document.activeElement!==input) throw Error('Search shortcut');
  const firstHit = query('item');
  press(input,'ArrowDown');
  if (document.activeElement!==firstHit) throw Error('Focus first result');
  press(firstHit,'ArrowDown');
  if (document.activeElement!==firstHit.nextElementSibling) throw Error('Focus next result');
  press(document.activeElement,'ArrowUp');
  press(document.activeElement,'ArrowUp');
  if (document.activeElement!==input) throw Error('Return to search input');
  if (!query('@range')?.hash.endsWith('range') || !query('--dry-run') || !pick('.finderResults mark')) throw Error('Full-text search');
  if (query('no_such_code_6578')) throw Error('Stale hits');
  function checkCommands(prefix) {
    for (const name of commands) {
      for (const phrase of [name,'config-forge '+name+' --help']) {
        if (query(phrase)?.hash !== '#'+prefix+'config-forge-'+name) throw Error('Command lookup '+prefix+phrase);
      }
    }
    if (query('refs --table items')?.hash !== '#'+prefix+'config-forge-refs') throw Error('Scoped flag');
  }
  if (edition !== 'Design') {
    checkCommands(local?'design-6-':'');
    for (const [q,zh,en] of [
      ['怎么新增一列','给铁剑新增一列','add-a-column-to-the-sword'],
      ['Zed','在-zed-中编辑-cfs','install-the-zed-extension'],
      ['升级版本','升级版本并检查旧数据','upgrade-configforge-safely']
    ]) {
      const hash = decodeURIComponent(query(q)?.hash || '');
      if (!hash.endsWith(edition.startsWith('en') ? en : zh))
        throw Error(edition+' task '+q+' '+hash);
    }
    for (const flag of flags) {
      const expected = local ? '#design-6-'+flag : '#'+flag;
      if (query(flag)?.hash !== expected) throw Error('Option lookup '+flag+' '+query(flag)?.hash);
    }
    if (!query('floor_by_class_exp')) throw Error('Reader example lookup');
    for (const [phrase,page] of [['删道具影响哪些表','editing'],['Why was an empty pool missed?','group-coverage'],['空池漏检','group-coverage'],['客户端隐藏','target-validation'],['--dry-run','cli']]) {
      const result = query(phrase);
      const route = local ? document.getElementById(decodeURIComponent(result?.hash.slice(1)))?.closest('article')?.dataset.page : result?.pathname;
      if (!route?.includes('/'+page+'/')) throw Error(phrase + ' ' + result?.href);
    }
    if (!query('任务 5001 改消耗')?.hash.endsWith('quest-5001')) throw Error('Quest review lookup');
    if (!query('Error CF_VALIDATION_FOREIGN_KEY: row 3')?.hash.endsWith('cf_validation_foreign_key')) throw Error('Pasted diagnostic');
    const hit = query('CF_DATA_INVALID_FOREIGN_KEY');
    if (!hit?.hash.endsWith('cf_data_invalid_foreign_key')) throw Error('Diagnostic rank ' + hit?.href);
    if (local && !document.getElementById(hit.hash.slice(1))) throw Error('Diagnostic anchor');
    if (!local && !hit.href.includes('/errors/index.html#')) throw Error('File preview link');
    if (dialog.scrollWidth > dialog.clientWidth) throw Error('Overflowing search');
  }
  dialog.close();
  if (edition === 'Manual') {
    pick('.findDocs').click();
    query('CF_VALIDATION_RANGE_VIOLATION').click();
    route();
    if (!location.hash.endsWith('cf_validation_range_violation') || dialog.open || document.body.classList.contains('landing'))
      throw Error('Search result navigation');
    const code = pick('#error-codes h3:target');
    if (!code || document.documentElement.scrollWidth > innerWidth) throw Error('Error code layout');
    code.querySelector('.shareTopic').click();
    if (copied !== 'https://watsonsong.github.io/ConfigForge/zh-CN/errors/#cf_validation_range_violation') throw Error('Share '+copied);
    window.dispatchEvent(new Event('hashchange'));
    const peer = pick('.switchDocs');
    if (peer.hash !== '#en-errors-cf_validation_range_violation') throw Error('Missing English peer '+peer.hash);
    location.hash = peer.hash;
    window.dispatchEvent(new Event('hashchange'));
    if (document.documentElement.lang !== 'en' || pick('#en-errors').hidden || peer.hash !== '#error-codes-cf_validation_range_violation') throw Error('Language switch');
    pick('.findDocs').click();
    checkCommands('en-cli-');
    if (query('add a new column')?.hash !== '#en-quick-start-add-a-column-to-the-sword') throw Error('English field lookup');
    if (query('change quest 5001 cost')?.hash !== '#en-editing-quest-5001') throw Error('English quest lookup');
    if (query('Which tables reference an item?')?.hash !== '#en-editing') throw Error('English search');
    for (const flag of flags) {
      if (query(flag)?.hash !== '#en-cli-'+flag) throw Error('English option lookup '+flag);
    }
    const first = query('item');
    const list = dialog.querySelector('.finderResults');
    list.scrollTop = 120;
    const oldTop = list.scrollTop;
    first.click();
    history.back();
    for (let i=0;i<40 && !dialog.open;i++) await new Promise(resolve=>setTimeout(resolve,10));
    if (!dialog.open || dialog.querySelector('input').value !== 'item' || !oldTop || list.scrollTop !== oldTop)
      throw Error('Search history '+dialog.open+' '+oldTop+' '+list.scrollTop);
    dialog.close();
    for (const name of commands) {
      location.hash = 'design-6-config-forge-'+name;
      window.dispatchEvent(new Event('hashchange'));
      if (peer.hash !== '#en-cli-config-forge-'+name) throw Error('Missing command peer '+name);
    }
    for (const id of ['design-6---jobs','en-cli---jobs']) {
      location.hash = id;
      window.dispatchEvent(new Event('hashchange'));
      if (peer.hash !== (id.startsWith('en')?'#design-6---jobs':'#en-cli---jobs')) throw Error('CLI peer '+peer.hash);
    }
    for (const section of ['quick-start-add-a-column-to-the-sword','first-project-install-the-zed-extension',
      'configuration-import-files-and-control-visibility','assets-configure-asset-search-paths',
      'indexes-ordered-queries','index-operations-check-the-query-scope',
      'validation-report-generate-a-report','schema-docs-inspect-dictionary-output']) {
      const target = '#en-'+section;
      location.hash = target;
      window.dispatchEvent(new Event('hashchange'));
      const paired = document.getElementById(decodeURIComponent(peer.hash.slice(1)));
      if (!paired?.matches('h2,h3,h4,h5,h6')) throw Error('Missing offline peer '+target);
      peer.click();
      window.dispatchEvent(new Event('hashchange'));
      if (peer.hash !== target) throw Error('Offline return '+target);
    }
    for (const step of document.querySelectorAll('.lesson[id]')) {
      location.hash = step.id;
      window.dispatchEvent(new Event('hashchange'));
      if (!peer.hash.startsWith('#en-') || !document.getElementById(peer.hash.slice(1))?.matches('h3'))
        throw Error('Missing lesson peer '+step.id+' '+peer.hash);
      peer.click();
      window.dispatchEvent(new Event('hashchange'));
      if (peer.hash !== '#'+step.id || document.documentElement.scrollWidth>innerWidth)
        throw Error('Lesson return '+step.id+' '+peer.hash);
    }
    location.hash = 'en-tutorial-compare-two-targets';
    window.dispatchEvent(new Event('hashchange'));
    if (document.documentElement.scrollWidth>innerWidth) throw Error('Chapter fallback width');
    if (!peer.textContent.includes('Top') || peer.hash !== '#lab-sword') throw Error('Missing chapter fallback');
  } else if (edition.endsWith('/cli')) {
    for (const flag of flags) {
      location.hash = flag;
      window.dispatchEvent(new Event('hashchange'));
      if (pick('header a[lang]').hash !== '#'+flag) throw Error('CLI peer '+flag);
    }
    const last = document.getElementById('--diagnostic-format');
    last.scrollIntoView();
    // Headless virtual time may end before a second paint. Flush the scroll
    // handler synchronously so the assertion tests its actual selection.
    const frame = window.requestAnimationFrame;
    try {
      window.requestAnimationFrame = callback => callback(performance.now());
      window.dispatchEvent(new Event('scroll'));
    } finally {
      window.requestAnimationFrame = frame;
    }
    if (pick('header a[lang]').hash !== '#'+last.id) throw Error('Scrolled CLI peer');
    document.getElementById('--jobs').querySelector('.shareTopic').click();
    if (!copied.endsWith('/'+edition+'/#--jobs')) throw Error('CLI share '+copied);
  } else if (edition.endsWith('/runtime')) {
    const java = [...document.querySelectorAll('h2,h3')].find(h=>h.textContent.startsWith('Java'));
    location.hash = java.id;
    window.dispatchEvent(new Event('hashchange'));
    java.querySelector('.shareTopic').click();
    if (!decodeURI(copied).endsWith('/'+edition+'/#'+java.id) || !pick('header a[lang]').hash.startsWith('#java')) throw Error('Java peer '+copied);
  }
}

// Reload the actual file with an English fragment, then reopen without one.
async function exerciseResume() {
  const wait = () => new Promise(resolve=>setTimeout(resolve,80));
  await wait();
  if (!document.querySelector('.needsPackage') || !document.querySelector('a[data-online]') ||
      !document.body.textContent.includes('ConfigForge 1.2.3')) throw Error('Offline edition and availability labels');
  const topic = document.getElementById('en-editing-quest-5001');
  if (location.search.startsWith('?0')) {
    const link = document.querySelector('.resumeDocs');
    if (link?.hash !== '#'+topic.id || location.hash) throw Error('Resume prompt '+link?.hash);
    link.click();
    await wait();
    if (!topic.offsetWidth || document.documentElement.lang!=='en' ||
        Math.abs(topic.getBoundingClientRect().top+96)>3) throw Error('Resume language or offset '+topic.getBoundingClientRect().top);
    return true;
  }
  if (!location.hash) {
    const rule = document.getElementById('design-9a-商品包与套装');
    const peer = document.querySelector('.switchDocs');
    location.hash = rule.id;
    await wait();
    if (peer.hash!=='#en-validation-recipes-same_length') throw Error('Missing cross-chapter peer');
    peer.click();
    await wait();
    if (decodeURIComponent(peer.hash)!=='#'+rule.id) throw Error('Reverse cross-chapter peer');
    peer.click();
    await wait();
    window.scrollBy(0,50);
    await wait();
    const y = scrollY;
    const jump = rule.nextElementSibling.querySelector('a');
    jump.click();
    await wait();
    const error = document.getElementById('error-codes-cf_validation_same_length');
    if (!error.offsetWidth || location.hash!=='#'+error.id) throw Error('Rule diagnostic');
    history.back();
    await wait();
    if (Math.abs(y-scrollY)>2 || !rule.offsetWidth) throw Error('History offset '+y+' '+scrollY);
    history.forward();
    await wait();
    if (location.hash!=='#'+error.id) throw Error('History diagnostic');
    const back = error.parentElement.querySelector('a[href="#'+rule.id+'"]');
    back.click();
    await wait();
    if (Math.abs(y-scrollY)>2 || !rule.offsetWidth) throw Error('Return offset '+y+' '+scrollY+' '+JSON.stringify(history.state));
    location.hash = topic.id;
    await wait();
    window.scrollBy(0,topic.getBoundingClientRect().top+96);
    await wait();
    history.replaceState({...history.state,expected:scrollY},'');
    location.reload();
    return false;
  }
  if (Math.abs(history.state?.expected-scrollY)>2 || !history.state?.expected ||
      !topic.offsetWidth || !document.querySelector('.switchDocs').hash.endsWith('editing-quest-5001'))
    throw Error('Reload position '+scrollY+' '+JSON.stringify(history.state));
  location.replace(location.pathname+'?0'+innerWidth);
  return false;
}

// Follow the generated links across documents, preserving the Pages hierarchy.
async function exerciseRoundtrip() {
  const wait = () => new Promise(resolve=>setTimeout(resolve,100));
  await wait();
  const id = decodeURIComponent(location.hash.slice(1));
  const heading = document.getElementById(id);
  const peer = document.querySelector('header a[lang]');
  if (!heading?.offsetWidth) throw Error('Missing target '+location.href);
  if (id==='商品包与套装') {
    if (!window.name) {
      window.name = 'return';
      scrollBy(0,heading.getBoundingClientRect().top-54);
      await wait();
      heading.nextElementSibling.querySelector('a').click();
    } else {
      if (Math.abs(heading.getBoundingClientRect().top-54)>2)
        throw Error('Pages offset '+heading.getBoundingClientRect().top+' '+JSON.stringify(history.state));
      peer.click();
    }
  } else if (id==='cf_validation_same_length') {
    if (!history.state?.origin) throw Error('Missing recipe position');
    [...document.querySelectorAll('main a')].find(a=>decodeURIComponent(a.hash)==='#商品包与套装').click();
  } else if (id==='same_length' && peer.pathname.endsWith('/zh-CN/relations/index.html') &&
             decodeURIComponent(peer.hash)==='#商品包与套装') parent.postMessage('LABS_OK','*');
  else throw Error('Pages peer '+location.href+' '+peer.href);
}

const games = ['en','zh-CN'].flatMap(lang=>[lang,...scenarios.map(([id])=>lang+'/'+id)])
  .concat('en/tutorial','en/index-tutorial');
const cases = [...games,'en/modeling','zh-CN/modeling','zh-CN/tutorial','zh-CN/index-tutorial',
  ...['configuration','assets','indexes','index-operations','validation-report','schema-docs','first-project',
      'relations','engine-mappings','validators','validation-recipes','parameters','cli','quick-start','runtime']
  .flatMap(page=>['en/'+page,'zh-CN/'+page])];
const site = new URL('../../target/public-docs/pages/', import.meta.url);
for (const name of ['reader.js','search-en.js','search-zh-CN.js'])
  writeFileSync(path.join(dir,name),readFileSync(new URL(name, site)));
const css = readFileSync(new URL('guides.css', site),'utf8');
writeFileSync(path.join(dir,'guides.css'),css);
const printCSS = css.replaceAll('@media print','@media all');
writeFileSync(path.join(dir,'configforge-icon.svg'),readFileSync(new URL('configforge-icon.svg',site)));
const editions = process.argv.includes('--manual-only') ? ['Manual','Resume'] :
  process.argv.includes('--cli-only') ? ['Manual', ...cases.filter(name=>name.endsWith('/cli'))] :
  ['Design', 'Manual','Resume', ...cases, 'Roundtrip'];
const start = process.argv.find(arg=>arg.startsWith('--from='))?.slice(7) || editions[0];
if (!editions.includes(start)) throw Error('Unknown edition '+start);
const selected = editions.slice(editions.indexOf(start));
for (const edition of selected) {
  if (edition==='Roundtrip') {
    for (const chapter of ['zh-CN/relations','zh-CN/errors','en/validation-recipes']) {
      mkdirSync(path.join(dir,chapter),{recursive:true});
      // file: has no directory index resolution.
      const page = readFileSync(new URL(chapter+'/index.html',site),'utf8')
        .replace(/(href="\.\.\/\.\.\/(?:zh-CN|en)\/[\w-]+\/)(?=["#])/g,'$1index.html');
      writeFileSync(path.join(dir,chapter,'index.html'),page.replace('</body>',()=>`<script>
        (${exerciseRoundtrip})().catch(e=>parent.postMessage('LABS_FAILED '+e.stack,'*'));
      </script></body>`));
    }
    continue;
  }
  const isCase = cases.includes(edition);
  const source = isCase ? new URL(edition + '/index.html', site) :
    new URL(`../../docs/${edition==="Resume"?"Manual":edition}/html/index.html`, import.meta.url);
  let content = readFileSync(source,'utf8');
  if (edition==='Resume') {
    const pinned = spawnSync(process.platform==='win32'?'python':'python3',
      [fileURLToPath(new URL('../distribution/edition.py',import.meta.url)),'1.2.3'],{input:content,encoding:'utf8',maxBuffer:16*1024*1024});
    if (pinned.status!==0) throw Error(pinned.stderr || pinned.error);
    content = pinned.stdout;
  }
  const html = content.replace(/(?:\.\.\/)+(guides\.css|reader\.js|configforge-icon\.svg)/g, '$1')
    .replace(/data-base="[^"]*"/, 'data-base="./"');
  writeFileSync(path.join(dir, selected.indexOf(edition)+'.html'), html.replace('</body>', () => `<script>
  (async () => {try {
    if (innerWidth !== Number(location.search.slice(1))) throw Error('Unexpected viewport ' + innerWidth);
    if (${edition==='Resume'}) {
      if (await (${exerciseResume})()) parent.postMessage('LABS_OK','*');
      return;
    }
    if (${!isCase || !edition.includes('/')}) {
      const colors = ['keyword','string','constant','entity'].map(kind =>
        getComputedStyle(document.querySelector('.cfs-' + kind)).color);
      if (new Set(colors).size !== colors.length) throw Error('Missing CFS colors');
    }
    if (${['Manual','en','zh-CN'].includes(edition)}) (${exerciseReview})(${JSON.stringify(runtimeLanguages.map(lang=>lang.label))});
    if (${isCase}) {
      if (${!edition.includes('/')} && !document.querySelector('form.swordDemo')) throw Error('No sword preview');
      await (${exerciseLesson})();
      if (${games.includes(edition)}) (${exerciseCase})();
    } else (${exercise})();
    await (${exerciseReader})(${JSON.stringify(edition)},${JSON.stringify(buildFlags.map(row=>row.flag))},${JSON.stringify(commands.map(c=>c.name))},${JSON.stringify([inventory.rules,inventory.generatorNames])});
    if (${edition.endsWith('/parameters') || edition.endsWith('/cli')}) {
      const style = document.createElement('style');
      style.textContent = ${JSON.stringify(printCSS)};
      document.head.append(style);
      if (document.querySelector('header').offsetWidth || document.querySelector('nav').offsetWidth ||
          document.querySelector('.codeTools')?.offsetWidth || document.documentElement.scrollWidth>innerWidth)
        throw Error('Print controls or overflow');
    }
    parent.postMessage('LABS_OK', '*');
  } catch(e) { parent.postMessage('LABS_FAILED ' + e.stack, '*'); }})();
  </script></body>`));
}

// Run one browser per viewport. Replace the iframe between chapters to isolate
// history, focus and globals without repeatedly starting and stopping Chrome.
const env = process.platform === 'linux' ? {...process.env, TMPDIR: '/tmp'} : process.env;
for (const width of [1280,390]) {
  const page = path.join(dir, 'check.html');
  writeFileSync(page, `<!doctype html><body><script>
    const editions = ${JSON.stringify(selected)};
    let index = 0, frame;
    function next() {
      frame = document.createElement('iframe');
      frame.width = ${width};
      frame.height = 900;
      frame.src = editions[index]==='Roundtrip' ? 'zh-CN/relations/index.html#商品包与套装' : index + '.html?${width}';
      document.body.replaceChildren(editions[index], frame);
    }
    window.onmessage = e => {
      if (e.source !== frame.contentWindow) return;
      if (e.data !== 'LABS_OK') document.body.textContent = editions[index] + ' ' + e.data;
      else if (++index === editions.length) document.body.textContent = 'LABS_OK';
      else next();
    };
    next();
  </script>`);
  const result = spawnSync(browser, ['--headless','--host-resolver-rules=MAP * ~NOTFOUND','--disable-background-networking','--disable-gpu',
    '--no-first-run','--no-default-browser-check','--user-data-dir='+path.join(dir,'profile-'+width),
    '--window-size='+width+',900','--virtual-time-budget='+3000*selected.length,
    '--dump-dom',pathToFileURL(page).href], {env,encoding:'utf8',timeout:90000,maxBuffer:8*1024*1024});
  if (result.error || result.status !== 0 || !result.stdout.includes('>LABS_OK</body>')) {
    const reason = result.error?.message ?? result.signal ?? 'exit ' + result.status;
    throw Error(['Chrome failed at width '+width+' ('+reason+')', result.stderr?.slice(-1400),
      result.stdout?.slice(-800)].join('\n'));
  }
  console.log(selected.length + ' editions passed at width ' + width);
}
