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

export function editorIntro(en) {
  const heading = en ? 'Define your sword in ConfigForge DSL' : '用 ConfigForge DSL 定义铁剑';
  const intro = en ? 'In ConfigForge.cfs, limit attack to <strong>1–99</strong> and require a unique item ID.' :
    '在 ConfigForge.cfs 中把攻击力限制在 <strong>1 到 99</strong>，用唯一索引防止道具编号重复。';
  const action = en ? 'With the ConfigForge extension in VS Code, press <kbd>F12</kbd> on id inside by_id(id) to jump to the field. Use <kbd>Shift+F12</kbd> to find references.' :
    '安装 VS Code 的 ConfigForge 扩展，在 by_id(id) 的 id 上按 <kbd>F12</kbd> 跳到字段定义，按 <kbd>Shift+F12</kbd> 查找引用。';
  return '<h2>' + heading + '</h2><p>' + intro + '</p>' + highlightCfs(landingCfs.slice(landingCfs.indexOf('collection items'))) + '<p>' + action + '</p>';
}
