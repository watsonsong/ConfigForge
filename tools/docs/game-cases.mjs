import { Marked } from 'marked';
import { highlightCfs } from './cfs.mjs';
import { readFileSync } from 'node:fs';

const read = file => readFileSync(new URL(file, import.meta.url), 'utf8').trim().replaceAll('\r\n','\n');
export const sourceFile = file => read('../distribution/cases/' + file);
export const scenarios = Object.entries(JSON.parse(sourceFile('scenarios.json')));
export const pageName = id => id[0].toUpperCase() + id.slice(1);

const guide = new Marked().lexer(read('../../docs/Manual/README.md'));
const firstBlock = lang => guide.find(t => t.type === 'code' && t.lang === lang).text;
export const landingCfs = firstBlock('cfs');
export const swordCsv = firstBlock('csv');
export const swordCommand = firstBlock('sh');
export const swordRead = extension => guide.find(t => t.type === 'code' && t.lang === 'sh' &&
  t.text.includes('cases/read_sword.' + extension + ' ')).text;

export function editorIntro(en) {
  const heading = en ? 'Define your sword in ConfigForge DSL' : '用 ConfigForge DSL 定义铁剑';
  const intro = en ? 'In ConfigForge.cfs, limit attack to <strong>1–99</strong> and require a unique item ID.' :
    '在 ConfigForge.cfs 中把攻击力限制在 <strong>1 到 99</strong>，用唯一索引防止道具编号重复。';
  const action = en ? 'With the ConfigForge extension in VS Code, press <kbd>F12</kbd> on id inside by_id(id) to jump to the field. Use <kbd>Shift+F12</kbd> to find references.' :
    '安装 VS Code 的 ConfigForge 扩展，在 by_id(id) 的 id 上按 <kbd>F12</kbd> 跳到字段定义，按 <kbd>Shift+F12</kbd> 查找引用。';
  return '<h2>' + heading + '</h2><p>' + intro + '</p>' + highlightCfs(landingCfs.slice(landingCfs.indexOf('collection items'))) + '<p>' + action + '</p>';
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
