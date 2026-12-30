import { ruleRoutes } from './catalog.mjs';

// Pair only known equivalents. Identical anchors (including diagnostics and
// schema definitions) are paired directly. Unmatched sections use the chapter.
const equivalents = {
  ...Object.fromEntries(['Loot','Inventory','Targets','Quests','Leveling'].map(key=>[key,[
    ['独立运行','Run independently'],['复现与修复','Reproduce and fix'],
    ['导出配置','Export configuration'],['验证生成代码','Verify generated code']
  ]])),
  CLI: [['子命令速查','Command reference'],['构建参数','Build options'],['6.7 ','Exit codes']],
  Parameters: [['导出示例','Export examples'],['导出类型','Export types'],['内置校验器','Built-in validators'],['校验器声明位置','Validator placement']],
  Configuration: [['文件导入','Import files'],['3.2 Project','Check the project']],
  Assets: [['Project Config：search paths','Configure asset'],['8.6 ','Validate asset']],
  Indexes: [['唯一与分组','Unique and grouped'],['有序查询','Ordered queries']],
  'Index-Operations': [['先确定','Check the query'],['13 连续','Estimate dense'],['14 权重','Estimate weighted']],
  'Validation-Report': [['10.3 ','Generate a report'],['10.5.3 ','Read report details']],
  'Schema-Docs': [['11.3 ','Configure dictionary'],['11.4 ','Inspect dictionary']],
  'First-Project': [['在 Zed','Install the Zed'],['在 VS Code 中','Install the VS Code'],['使用 XLSX','Read an XLSX'],
    ['1. 编写数据表','Data/items.csv'],['2. 编写 Meta','Meta/items.toml'],['3. 编写 Project Config','ConfigForge.toml']],
  'Target-Validation': [['5.2 ExportView','Filter rows and fields']],
  Relations: [['逐项检查任务消耗','Follow an item'],['检查任务前置环','Prevent cycles']],
  Validators: [['9.5 ','Where to declare'],['9.9 ','Break a loot pool']],
  'Engine-Mappings': [['13.1 ','Unity and Unreal'],['13.5 ','Verify conversions']],
  Runtime: [
    ['使用 Runtime 包','Use the Runtime package'],
    ['从单表到关联查询','From one item'],
    ...['C#','C++','TypeScript','Lua','Java','Rust'].map(lang => [lang, lang]),
    ['选择一套','Pick a target'], ['按条件选择','Follow a composite']
  ],
  'Quick-Start': [['升级版本','Upgrade ConfigForge'],['给铁剑新增','Add a column'],
    ['选择下载与安装','Choose a download'],['用 CFS 导出','Export and test'], ['读回刚刚','Read back']],
  DSL: [['读取 CSV','Sources and'],['类型与字段','Types and'],['表、片段','Tables,'],
    ['注解与业务','Fragments and'],['选择目标','Targets']],
  'Index-Cookbook': ['Items and','Experience','Weighted','Draw without','Level eligibility','Reverse references']
    .map((name,i) => [String(i+7).padStart(2,'0')+' ',name]),
  'Group-Coverage': [['3. 启用','Find a pool'],['用复合键示例','Reproduce both']],
  'Data-Model': [['4.3 ', 'Choose the shape']]
};

export function pairHeadings(key, chinese, english) {
  const zh = chinese.headings, en = english.headings;
  const pairs = new Map();
  for (const id of zh.keys()) if (en.has(id)) pairs.set(id,id);
  const find = (headings,prefix) => [...headings].find(([,title]) => title.startsWith(prefix))?.[0];
  for (const [cn,us] of equivalents[key] || []) {
    const a = find(zh,cn), b = find(en,us);
    if (a && b) pairs.set(a,b);
  }
  for (const rule of ruleRoutes)
    if (key==='Validation-Recipes' && rule.key===key) pairs.set(rule.anchor,rule.name);
  for (const [lab,id] of chinese.lessons) {
    const other = english.lessons.get(lab);
    if (!other) throw Error('Missing English step ' + lab);
    pairs.set(id,other);
  }
  if (new Set(pairs.values()).size !== pairs.size) throw Error('Ambiguous peers in ' + key);
  return pairs;
}

// Reuse pre-rendered chapter bodies before interactive previews are mounted.
// No duplicate DOM controls, scripts or remote dependencies in the manual.
export function offlineChapters(catalog, records, site, assets, sources) {
  const ids = new Map(catalog.map(([,id,key])=>['zh-CN/'+key.toLowerCase()+'/',id]));
  for (const {relative} of records.values())
    if (!ids.has(relative)) ids.set(relative,relative.slice(0,-1).replace('/','-'));
  const nav = [], sections = [];
  const peers = {};
  for (const {relative, key, title, content, group} of records.values()) {
    const english = relative.startsWith('en/');
    const id = ids.get(relative);
    const other = (english?'zh-CN/':'en/') + key.toLowerCase() + '/';
    if (english) {
      const cn = records.get(other);
      const lessons = new Map([...cn.lessons].map(([lab,heading])=>[heading,lab]));
      peers[ids.get(other)] = id;
      peers[id] = ids.get(other);
      for (const [zh,en] of cn.pairs) {
        const target = lessons.get(zh) || ids.get(other)+'-'+zh;
        peers[target] = id+'-'+en;
        peers[id+'-'+en] = target;
      }
    }
    if (!english && !id.startsWith('zh-CN-')) continue;
    if (group) nav.push('<b class="taskTitle">'+group+'</b>');
    nav.push('<a href="#'+id+'">'+title+'</a>');
    const html = content.replace(/(<h[2-6] id=")/g,'$1'+id+'-')
      .replace(/href="([^"]+)"/g, (_,href) => {
        const url = new URL(href,site+relative);
        if (!url.href.startsWith(site)) return _;
        const route = url.href.slice(site.length).split('#')[0];
        const target = ids.get(route);
        if (!route && url.hash) return 'href="'+decodeURIComponent(url.hash)+'"';
        if (!target) return 'href="'+url.href+'"';
        const section = decodeURIComponent(url.hash.slice(1));
        if (target.startsWith('lab-') && section) {
          const step = [...records.get(route).lessons].find(([,heading])=>heading===section);
          return 'href="#'+(step?.[0] || target)+'"';
        }
        return 'href="#'+target+(section ? '-'+section : '')+'"';
      });
    const back = !catalog.some(([, ,page])=>page===key) ?
      (english ? '<p><a href="#en-quick-start-runnable-game-examples">All game examples ↑</a> · <a href="#case-gallery">Interactive demos (Chinese)</a></p>' :
        '<p><a href="#case-gallery">返回游戏案例 ↑</a></p>') : '';
    sections.push(`<article id="${id}" lang="${english?'en':'zh-CN'}" data-page="${relative}"${english?' hidden':''}><h1>${title}</h1>${back}${html}</article>`);
  }
  for (const {name,local} of ruleRoutes) {
    const peer = ids.get('en/validation-recipes/')+'-'+name;
    peers[local] = peer;
    peers[peer] = local;
  }
  // Cross-links to other courses do not establish lesson ownership.
  for (const [name,,key] of catalog.filter(([,id])=>id.startsWith('lab-'))) {
    for (const [,lesson] of sources.get(name).matchAll(/<!-- lesson ([\w-]+) -->/g))
      if (!peers['lab-'+lesson]?.startsWith('en-'+key.toLowerCase()+'-')) throw Error('Unpaired lesson ' + lesson);
  }
  // A heading can be absent from the shorter offline edition.
  const anchors = new Set([...assets.matchAll(/\bid="([^"]+)"/g)].map(m=>m[1]));
  for (const [from,to] of Object.entries(peers)) {
    if (![from,to].every(value => value.startsWith('en-') || value.startsWith('zh-CN-') || anchors.has(value)))
      delete peers[from];
  }
  return assets.replace('</div>\n  <p id="empty"', () => nav.join('\n')+'</div>\n  <p id="empty"')
    .replace('</main>', () => sections.join('\n')+'</main>')
    .replace('<body data-start="design-0">', () => '<body data-start="design-0"><script type="application/json" id="peerMap">'+
      JSON.stringify(peers).replaceAll('<','\\u003c')+'</script>');
}
