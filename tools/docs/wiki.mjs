import { ruleRoutes } from './catalog.mjs';
import { result } from './review.mjs';
import { readers } from './journey.mjs';
import { scenarios, pageName } from './game-cases.mjs';
import { tasks, tutorials } from './manual.mjs';

// Use the same keys as the task catalog and the same heading IDs as Pages.
const shortcuts = [
  ['CLI','导出','Export'], ['Errors','报错','Errors'],
  ['Editing','查引用','References'], ['Runtime','运行时','Runtime']
];

export function navigateWiki({output, records, wiki, site, slug, label}) {
  const link = (text,key) => '['+text+']('+wiki+key+')';
  const pair = (key,zh,en) => link(zh,key)+' · '+link(en,'EN-'+key);
  const homes = link('中文目录','Home')+' · '+link('English','Home-en');
  const labs = new Map(tutorials.map(([,id,key])=>[key,id]));
  const preview = label.startsWith('开发') ? 'Development preview' : label;
  const groups = tasks.map(({zh,en})=>'- '+link(zh,'Home#'+slug(zh))+' · '+link(en,'Home-en#'+slug(en)));
  const runtimes = en => readers.map(({label,anchors})=>
    link(label,(en?'EN-':'')+'Runtime#'+anchors[Number(en)])).join(' · ');
  const path = en => [
    link(en?'Export the sword':'导出铁剑',(en?'EN-Quick-Start#export-and-test-the-limit':'Quick-Start#用-cfs-导出一把铁剑')),
    link(en?'Change quest 5001':'修改任务 5001',(en?'EN-':'')+'Editing#quest-5001'),
    runtimes(en)
  ];
  const routes = [false,true].map(en=>path(en).join(' → '));
  output.set('_Sidebar', [homes,...routes,shortcuts.map(row=>'- '+pair(...row)).join('\n'),groups.join('\n')].join('\n\n')+'\n');
  output.set('_Footer', '[反馈 / Feedback](https://github.com/watsonsong/ConfigForge/issues) · '+
    (label===preview ? label : label+' / '+preview)+'\n');

  for (const en of [false,true]) {
    const home = en ? 'Home-en' : 'Home';
    const prefix = en ? 'EN-' : '';
    const sectionLink = (key,title,pattern) => {
      const chapter = records.get((en?'en/':'zh-CN/')+key.toLowerCase()+'/');
      const id = [...chapter.headings].find(([,heading])=>pattern.test(heading))?.[0];
      if (!id) throw Error('Missing Wiki shortcut '+key+' '+title);
      return link(title,prefix+key+'#'+id);
    };
    const quick = [
      sectionLink('Quick-Start',en?'Choose a download':'选择下载',/^(选择下载与安装|Choose a download)/),
      link(en?'Look up errors':'查错误码',prefix+'Errors'),
      link(en?'Integrate a game':'接入游戏',prefix+'Runtime')
    ];
    const examples = [
      sectionLink('Parameters',en?'Choose a validator':'选择校验器',/^(内置校验器|Built-in validators)$/),
      sectionLink('Parameters',en?'Choose an export':'选择导出类型',/^(导出类型|Export types)$/)
    ];
    const actions = [
      sectionLink('Quick-Start',en?'Add a column':'新增一列',/^(给铁剑新增|Add a column)/),
      link(en?'Find references':'查引用',prefix+'Editing'),
      link(en?'CLI reference':'CLI 参考',prefix+'CLI')
    ];
    const footer = key => {
      const tutorial = labs.has(key) ? key : key.startsWith('Index') || key==='Runtime' ? 'Index-Tutorial' :
        ['Data-Model','DSL','Configuration','Parameters'].includes(key) ? 'Modeling' : 'Tutorial';
      const lesson = {CLI:'forgecheck',Errors:'types',Editing:'origins','Target-Validation':'visibility',
        Validators:'types',Relations:'visibility','Group-Coverage':'intervals'}[key];
      const chapter = scenarios.some(([id])=>pageName(id)===key) ? key : en ? tutorial : null;
      const target = chapter ? site+(en?'en/':'zh-CN/')+chapter.toLowerCase()+'/' :
        site+'#'+(lesson ? 'lab-'+lesson : labs.get(tutorial));
      const steps = path(en);
      const next = key==='Quick-Start'?steps[1]:key==='Editing'?steps[2]:'';
      return '\n---\n\n'+(next?(en?'Next · ':'下一步 · ')+next+'\n\n':'')+link(en?'Guide index':'返回目录',home)+
        ' · ['+(en?'Try the lesson':'打开互动示例')+']('+target+')\n';
    };
    const language = en ? link('简体中文','Home') : link('English','Home-en');
    const cases = scenarios.map(([id,names])=>link(names[en?'en':'zh'][0].split(' · ')[0],prefix+pageName(id)));
    const online = en ? '[Try the interactive sword]('+site+'en/#try-sword)' : '[在线修改铁剑]('+site+'zh-CN/#try-sword)';
    output.set(home,[en?'# ConfigForge':'# ConfigForge 用户手册', (en?preview:label)+' · '+language+' · '+online,
      (en?'Step | Run locally | Check the result':'步骤 | 本地操作 | 验证结果')+'\n--- | --- | ---\n'+
        path(en).map((step,i)=>(i+1)+' | '+step+' | '+(en?
          ['Reject 150, then read attack 15',`Lua reads ${result.runtime[2]} ${result.change.after} in the edited copy`,`Both readers check Iron Ore ${result.change.before} in the original project`]:
          ['拦截 150，修复后读回攻击力 15',`Lua 在改表副本读回药草 ${result.change.after}`,`分别在原始工程验证铁矿石 ${result.change.before}`])[i]).join('\n'),
      quick.join(' · '), actions.join(' · '), examples.join(' · '), (en?'**Game examples** ':'**游戏案例** ')+cases.join(' · '),
      output.get(home)].join('\n\n')+footer('Quick-Start'));
    for (const {key,relative,content,headings} of records.values()) {
      if (relative.startsWith('en/')!==en) continue;
      const page = prefix+key;
      const ids = level => [...content.matchAll(new RegExp('<h'+level+' id="([^"]+)"','g'))].map(m=>m[1]);
      const sections = ids(2);
      // The generated flag index already links each --option in this chapter.
      const anchors = sections.length >= 3 ? sections : ids('[23]').filter(id=>!id.startsWith('--'));
      const title = id => headings.get(id).replaceAll('`','');
      let text = output.get(page);
      for (const rule of ruleRoutes) {
        if (key!==(en?'Validation-Recipes':rule.key)) continue;
        const diagnostic = link('`'+rule.code+'`',prefix+'Errors#'+rule.code.toLowerCase());
        const peer = en ? link('中文示例',rule.key+'#'+rule.anchor) :
          link('English example','EN-Validation-Recipes#'+rule.name);
        text = text.replace(diagnostic,diagnostic+' · '+peer);
      }
      if (key === 'Errors') {
        text = text.replaceAll(site+'en/editing/#', wiki+'EN-Editing#');
        text = text.replace(/^## .+$(?:(?!^## )[\s\S])*/gm, section => {
          const codes = [...section.matchAll(/^### (\S+)$/gm)].map(([,code])=>link('`'+code+'`',page+'#'+slug(code)));
          if (!codes.length) return section;
          const summary = en ? 'Jump to a code' : '按错误码跳转';
          return section.replace('\n','\n\n<details><summary>'+summary+'</summary>\n\n'+codes.join(' · ')+'\n\n</details>\n');
        });
      }
      const rows = [];
      if (anchors.length>=3) {
        rows.push('**'+(en?'On this page':'本页目录')+'**');
        for (let i=0;i<anchors.length;i+=12) {
          const group = anchors.slice(i,i+12);
          const links = group.map(id=>link(title(id),page+'#'+id)).join(' · ');
          rows.push(anchors.length<=12 ? links :
            '<details><summary>'+title(group[0])+' … '+title(group.at(-1))+'</summary>\n\n'+links+'\n\n</details>');
        }
      }
      const split = text.indexOf('\n\n',text.indexOf('\n# '));
      output.set(page,[text.slice(0,split),...rows,text.slice(split+2)].join('\n\n')+footer(key));
    }
  }
}
