// The same runnable steps appear on the landing pages, README and Wiki.
import { readFileSync } from 'node:fs';
import { codeLanguages } from './catalog.mjs';
import { trialCommand } from './game-cases.mjs';
import { renderCode } from './reader.mjs';
import { examples } from './downloads.mjs';
import { result } from './review.mjs';

const read = name => readFileSync(new URL('../../'+name,import.meta.url),'utf8').replaceAll('\r\n','\n');
const headings = [
  read('docs/Manual/runtime-integration.md'),
  read('docs/Manual/english.md').split('## Runtime |')[1].split('\n## ')[0]
].map(source=>source.split('\n').filter(line=>/^##+ /.test(line)).map(line=>line.replace(/^#+ /,'')));
// Kotlin consumes the Java export and does not register a separate generator.
const consumers = codeLanguages.flatMap(pair => pair[0] === 'java' ? [pair, ['kotlin','Kotlin/JVM']] : [pair]);
export const runtimeLanguages = consumers.map(([id,label])=>{
  const prefix = id==='gdscript' ? 'Godot GDScript' : label;
  const anchors = headings.map(lines=>{
    const title = lines.find(line=>line===prefix || line.startsWith(prefix+' ') || (id==='cpp' && line.startsWith('C++17 ')));
    if (!title) throw Error('Missing runtime guide for '+label);
    return title.toLowerCase().replace(/[^\p{L}\p{N}_ -]/gu,'').replaceAll(' ','-');
  });
  return {id,label,anchors};
});

export function overview(en) {
  return en ? {
    heading:'Turn spreadsheets into game data',
    product:'ConfigForge turns Excel and CSV tables into game data and lookup code.',
    intro:'Choose which fields go to the client and server. ConfigForge validates each export.',
    languages:'Supported languages',
    formats:'Data formats',
    data:'JSON, binary or MessagePack, depending on the language. Lua modules include the data.',
    example:'One potion table supplies both builds. The client gets the icon ID. Only the server gets the daily limit. If the referenced icon is missing from the client data, ConfigForge flags it during export.'
  } : {
    heading:'从表格生成游戏配置',
    product:'ConfigForge 是一款面向 Excel 和 CSV 的游戏导表工具。',
    intro:'它校验表格内容，为客户端和服务端分别生成配置数据和查询代码。',
    languages:'支持语言',
    formats:'数据格式',
    data:'按语言选用 JSON、二进制或 MessagePack。Lua 模块自带数据。',
    example:'策划只维护一张药剂表。客户端用外观编号显示图标，只有服务端能读到每日发放上限。如果引用的外观被误设为仅服务端可见，导出客户端数据时就会报错。'
  };
}

export function supportMarkdown(en) {
  const {product,intro,languages,formats,data} = overview(en);
  return '**'+product+'** '+intro+'\n\n**'+languages+'**　'+runtimeLanguages.map(lang=>lang.label).join(' · ')+
    '<br>\n**'+formats+'**　'+data;
}

export function supportHtml(en) {
  const {product,intro,languages,formats,data} = overview(en);
  const names = runtimeLanguages.map(({label})=>`<span>${label}</span>`);
  return `<p>${product} ${intro}</p><dl class="support">
    <dt>${languages}</dt><dd class="languages">${names.join(' ')}</dd>
    <dt>${formats}</dt><dd>${data}</dd></dl>`;
}

export const readers = [
  ['csharp','csharp/Program.cs','.NET 8 SDK','JSON · MessagePack · Binary'],
  ['cpp','cpp/runtime_check.cpp','CMake 3.20+ · CTest · C++17','Binary']
].map(([id,file,requires,formats])=>{
  const {label,anchors} = runtimeLanguages.find(lang=>lang.id===id);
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
