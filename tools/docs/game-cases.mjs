import { Marked } from 'marked';
import { highlightCfs } from './cfs.mjs';
import { readFileSync } from 'node:fs';

const read = file => readFileSync(new URL(file, import.meta.url), 'utf8').trim().replaceAll('\r\n','\n');
export const sourceFile = file => read('../distribution/cases/' + file);
const caseGuide = sourceFile('README.md').split('\n');
export function trialCommand(id) {
  const matches = caseGuide.filter(line=>line.startsWith('python3 cases/run.py '+id+' --output '));
  if (matches.length!==1) throw Error('Expected a single packaged command for '+id);
  return matches[0];
}

export const consumerCommands = caseGuide.filter(line =>
  line.startsWith('python3 cases/run.py ') && line.includes(' --runtime '));
if (consumerCommands.length !== 2) throw Error('Missing standalone reader examples');
export const scenarios = Object.entries(JSON.parse(sourceFile('scenarios.json')));
export const pageName = id => id[0].toUpperCase() + id.slice(1);

const guide = new Marked().lexer(read('../../docs/Manual/README.md'));
const firstBlock = lang => guide.find(t => t.type === 'code' && t.lang === lang).text;
export const landingCfs = firstBlock('cfs');
export const swordCsv = firstBlock('csv');
export const swordCommand = firstBlock('sh');
export const swordRead = extension => guide.find(t => t.type === 'code' && t.lang === 'sh' &&
  t.text.includes('cases/read_sword.' + extension + ' ')).text;

export function editorIntro(en, prefix) {
  const vs = prefix+(en?'install-the-vs-code-extension':'在-vs-code-中修复一处数据错误');
  const zed = prefix+(en?'install-the-zed-extension':'在-zed-中编辑-cfs');
  const heading = en ? 'Define your sword in ConfigForge DSL' : '用 ConfigForge DSL 定义铁剑';
  const intro = en ? 'In ConfigForge.cfs, limit attack to <strong>1–99</strong> and require a unique item ID.' :
    '在 ConfigForge.cfs 中把攻击力限制在 <strong>1 到 99</strong>，用唯一索引防止道具编号重复。';
  const action = en ? 'Open .cfs in VS Code or Zed with the ConfigForge extension. Use Go to Definition on <code>id</code> in <code>by_id(id)</code> to jump to the field.' :
    '在 VS Code 或 Zed 安装 ConfigForge 扩展，打开 .cfs 文件，在 <code>by_id(id)</code> 的 <code>id</code> 上执行「转到定义」即可找到字段。';
  return '<h2>' + heading + '</h2><p>' + intro + '</p>' + highlightCfs(landingCfs.slice(landingCfs.indexOf('collection items'))) + '<p>' +
    action.replace('VS Code',`<a href="${vs}">VS Code</a>`).replace('Zed',`<a href="${zed}">Zed</a>`) + '</p>';
}

export function caseSettings(key,en,data) {
  const [name, field, min, max, value, title] = {
    Inventory: ['ore','materials',1,1 + 3 * data.materials.find(r => r.id === 2001)['stack.max_stack'],1001,en?'Incoming ore':'收到的矿石数'],
    Targets: ['side','quests',1,2,1,en?'View (1 client, 2 server)':'查看目标（1 客户端，2 服务端）'],
    Quests: ['job','quests',1,3,2,en?'Player class':'玩家职业'],
    Leveling: ['xp','levels',0,600,350,en?'Experience':'累计经验'],
    Loot: ['level','drops',1,65,20,en?'Player level':'玩家等级']
  }[key];
  return {name,field,min,max,value,title};
}

export function caseView(en) {
  return `<section class="demo" hidden><label for="query"><span id="caseTitle"></span><strong id="current"></strong></label>
    <input id="query" type="range">
    <div class="options"></div><div class="diagram"></div>
    <output id="result" for="query"></output>
    <button type="button" id="resetCase">${en?'Reset':'重置示例'}</button></section>`;
}

// One widget for the product page, both guide indexes and the English lesson.
export function swordPanel(en, walkthrough, home=false) {
  const [id,name,attack] = swordCsv.split('\n')[1].split(',');
  const t = (zh,us) => en ? us : zh;
  const field = landingCfs.match(/@range\([^)]*\)\s+attack: [^;]+;/)[0];
  const lookup = sourceFile('read_sword.lua').match(/get_by_id\(\d+\)/)[0];
  if (!field.includes('@range(1, 99)') || lookup !== 'get_by_id('+id+')')
    throw Error('Sword preview must match the DSL and generated lookup');
  return `<form ${home?'id="try-sword" tabindex="-1"':''} class="demo swordDemo" data-lesson="sword" data-item="${id}" data-name="${name}" lang="${en?'en':'zh-CN'}" hidden>
    <fieldset><legend>${home?'01　/　':''}${t('铁剑','Iron Sword')} · ${id} <span>${t('浏览器模拟','Browser simulation')}</span></legend>
    <div class="swordRule">ConfigForge.cfs　<b>${field}</b></div>
    <div class="options"><label>attack <input name="attack" inputmode="numeric" value="${attack}"></label>
    <button type="button" data-value="150">${t('试错','Try')} 150</button>
    <button type="button" data-value="${attack}">${t('修复','Fix')} ${attack}</button></div>
    <output class="card" aria-live="polite"></output>
    <div class="swordNext"><button type="reset">${t('重置','Reset')}</button>
    <a href="${walkthrough}">${t('用 CLI 导出并读回','Export and read with the CLI')} →</a></div>
    ${home?`<a class="questNext" href="#try-quest">${t('下一步 · 修改任务 5001','Next · Change quest 5001')} →</a>`:''}</fieldset></form>`;
}
