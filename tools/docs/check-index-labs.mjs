// Exercise the generated offline page with real form, navigation and reset events.
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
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
    el('filterTitles').value = 'Agent Skill';
    el('filterTitles').dispatchEvent(new Event('input'));
    if (!el('empty').hidden) throw Error('Skill topic not searchable');
    el('filterTitles').value = '';
    el('filterTitles').dispatchEvent(new Event('input'));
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

const dir = mkdtempSync(path.join(process.env.AGENT_WORK, 'labs-'));
const browser = process.env.CHROME || (process.platform === 'darwin'
  ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' : 'google-chrome');
for (const edition of ['Design', 'Guides']) {
  const html = readFileSync(new URL(`../../Documentation/${edition}/html/index.html`, import.meta.url),'utf8');
  const page = path.join(dir, 'check.html');
  writeFileSync(page, html.replace('</body>', () => `<script>
  try { (${exercise})(); document.body.textContent = 'LABS_OK'; }
  catch(e) { document.body.textContent = 'LABS_FAILED ' + e.stack; }
  </script></body>`));
  // Chrome creates a private SingletonSocket directory under TMPDIR. The CI
  // job path plus Chrome's suffix exceeds Linux's 108-byte sun_path buffer.
  // Keep the profile and page in AGENT_WORK and shorten only Chrome's TMPDIR.
  const env = process.platform === 'linux' ? {...process.env, TMPDIR: '/tmp'} : process.env;
  for (const width of [1280,390]) {
    const result = spawnSync(browser, ['--headless','--disable-background-networking','--disable-gpu',
      '--no-first-run','--no-default-browser-check','--user-data-dir='+dir, '--window-size='+width+',900',
      '--dump-dom',pathToFileURL(page).href], {env,encoding:'utf8',timeout:30000,maxBuffer:8*1024*1024});
    if (result.error || result.status !== 0 || !result.stdout.includes('>LABS_OK')) {
      const reason = result.error?.message ?? result.signal ?? 'exit ' + result.status;
      throw Error([
        'Chrome failed at width ' + width + ' (' + reason + ')',
        result.stderr?.slice(0, 4096),
        result.stdout?.slice(-800),
      ].join('\n'));
    }
    console.log('Index lessons passed at width ' + width);
  }
}
