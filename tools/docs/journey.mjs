// The same runnable steps appear on the landing pages, README and Wiki.
import { readFileSync } from 'node:fs';
import { trialCommand } from './game-cases.mjs';
import { renderCode } from './reader.mjs';
import { examples } from './downloads.mjs';
import { result } from './review.mjs';

const read = name => readFileSync(new URL('../../'+name,import.meta.url),'utf8').replaceAll('\r\n','\n');
const headings = ['runtime-integration','english'].map(name=>read('docs/Manual/'+name+'.md').split('\n'));
export const readers = [
  ['csharp','C#','csharp/Program.cs','.NET 8 SDK','JSON · MessagePack · Binary'],
  ['cpp','C++','cpp/runtime_check.cpp','CMake 3.20+ · CTest · C++17','Binary']
].map(([id,label,file,requires,formats])=>{
  const anchors = headings.map(lines=>{
    const title = lines.find(line=>/^##+ /.test(line) && line.replace(/^#+ /,'').startsWith(label));
    if (!title) throw Error('Missing runtime guide for '+label);
    return title.toLowerCase().replace(/^#+ /,'').replace(/[^\p{L}\p{N}_ -]/gu,'').replaceAll(' ','-');
  });
  const lines = read('tests/fixtures/standard_project/harness/'+file).split('\n');
  const at = lines.findIndex(line=>line.includes('LookupItemId(data)') && line.includes('GetById('+result.change.before+')'));
  const example = (id==='cpp'?lines.slice(at-1,at+3):[lines[at]]).map(line=>line.slice(4)).join('\n');
  if (at<1 || !example.includes('GetById('+result.quest+')')) throw Error('Check quest lookup in '+file);
  return {id,label,requires,formats,anchors,example,command:trialCommand(id)};
});

function chooseReader(root) {
  const buttons = root.querySelectorAll('[data-reader]');
  for (const choice of buttons) choice.onclick = () => {
    for (const button of buttons) button.setAttribute('aria-pressed',button===choice);
    for (const panel of root.querySelectorAll('[data-language]'))
      panel.hidden = panel.dataset.language!==choice.dataset.reader;
  };
}

export function readerPanel(en,base) {
  const download = base.startsWith('#') ? examples : '../game-systems.zip';
  const t = (zh,us) => en ? us : zh;
  const {quest,change} = result;
  return `<section id="try-readers" class="readerTrial" tabindex="-1">
    <small>03　/　${t('本地验证','Local verification')}</small>
    <h2>${t('用游戏代码查任务的第一笔消耗','Read the first quest cost in game code')}</h2>
    <p>${t('刚才的 Lua 回放读取改表副本。下面两个示例各自从原始标准工程导出，在独立目录验证同一个关联。','The Lua replay reads the edited copy. Each demo below exports the original project into a separate directory and checks the same relationship.')}</p>
    <div class="trialCompare">
      <div>${t('改表副本','Edited copy')} · Lua<strong>${quest} → ${change.after} · ${result.runtime[2]}</strong></div>
      <div>${t('原始工程','Original project')} · C# / C++<strong>${quest} → ${change.before} · Iron Ore</strong></div>
    </div>
    <div class="trialSelect" role="group" aria-label="${t('选择语言','Choose a language')}">${readers.map(({id,label},i)=>
      `<button type="button" data-reader="${id}" aria-pressed="${!i}">${label}</button>`).join('')}</div>
    <p><a href="${download}">${t('下载示例包','Download examples')} ↓</a> · ${t('在含 examples.json 的目录用同版 CLI 和 Python 3.9+ 运行。','Run beside examples.json with Python 3.9+ and the matching CLI.')}</p>
    ${readers.map(({id,label,example,command,requires,formats,anchors},i)=>`<div data-language="${id}" ${i?'hidden':''}>
      <b>${requires}</b>　<span>${formats}</span>
      ${renderCode({lang:'sh',text:command})}
      <p>${t('成功时显示','Expected')} <strong>PASS ${id}</strong> · <a href="${base}${anchors[Number(en)]}">${t('打开','Open')} ${label} ${t('接入指南','integration guide')} →</a></p>
      <details><summary>${t('查看测试中的关联断言','See the lookup assertion from the test')}</summary>
      ${renderCode({lang:id==='csharp'?'cs':'cpp',text:example})}</details>
    </div>`).join('')}
    <p><a href="${base}${t('使用-runtime-包','use-the-runtime-package')}">${t('接入自己的工程 · 使用独立 Runtime 包','Integrate the standalone Runtime package into your game')} →</a></p>
    <script>(${chooseReader.toString()})(document.currentScript.parentElement)</script>
  </section>`;
}
