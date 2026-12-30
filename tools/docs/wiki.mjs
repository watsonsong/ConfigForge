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
  output.set('_Sidebar', [homes,shortcuts.map(row=>'- '+pair(...row)).join('\n'),groups.join('\n')].join('\n\n')+'\n');
  output.set('_Footer', '[反馈 / Feedback](https://github.com/watsonsong/ConfigForge/issues) · '+
    (label===preview ? label : label+' / '+preview)+'\n');

  for (const en of [false,true]) {
    const home = en ? 'Home-en' : 'Home';
    const prefix = en ? 'EN-' : '';
    const quick = shortcuts.map(([key,zh,us])=>link(en?us:zh,prefix+key)).join(' · ');
    const footer = key => {
      const tutorial = labs.has(key) ? key : key.startsWith('Index') || key==='Runtime' ? 'Index-Tutorial' :
        ['Data-Model','DSL','Configuration','Parameters'].includes(key) ? 'Modeling' : 'Tutorial';
      const lesson = {CLI:'forgecheck',Errors:'types',Editing:'origins','Target-Validation':'visibility',
        Validators:'types',Relations:'visibility','Group-Coverage':'intervals'}[key];
      const chapter = scenarios.some(([id])=>pageName(id)===key) ? key : en ? tutorial : null;
      const target = chapter ? site+(en?'en/':'zh-CN/')+chapter.toLowerCase()+'/' :
        site+'#'+(lesson ? 'lab-'+lesson : labs.get(tutorial));
      return '\n---\n\n'+link(en?'Guide index':'返回目录',home)+
        ' · ['+(en?'Try the lesson':'打开互动示例')+']('+target+')\n';
    };
    const body = en ? output.get(home).replace(label,preview) : output.get(home);
    const first = body.indexOf('\n');
    output.set(home,body.slice(0,first)+'\n\n'+quick+body.slice(first)+footer('Quick-Start'));
    for (const {key,relative,content,headings} of records.values()) {
      if (relative.startsWith('en/')!==en) continue;
      const page = prefix+key;
      const ids = level => [...content.matchAll(new RegExp('<h'+level+' id="([^"]+)"','g'))].map(m=>m[1]);
      const sections = ids(2);
      // The generated flag index already links each --option in this chapter.
      const anchors = sections.length >= 3 ? sections : ids('[23]').filter(id=>!id.startsWith('--'));
      const title = id => headings.get(id).replaceAll('`','');
      let text = output.get(page);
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
