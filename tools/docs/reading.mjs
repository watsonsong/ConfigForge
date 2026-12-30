// Pair only known equivalents. Identical anchors (including diagnostics and
// schema definitions) are paired directly. Unmatched sections use the chapter.
const equivalents = {
  ...Object.fromEntries(['Loot','Inventory','Targets','Quests','Leveling'].map(key=>[key,[
    ['独立运行','Run independently'],['复现与修复','Reproduce and fix'],
    ['导出配置','Export configuration'],['验证生成代码','Verify generated code']
  ]])),
  CLI: [['子命令速查','Command reference'],['构建参数','Build options'],['6.7 ','Exit codes']],
  'First-Project': [['在 VS Code 中','Install the VS Code'],['使用 XLSX','Read an XLSX'],
    ['1. 编写数据表','Data/items.csv'],['2. 编写 Meta','Meta/items.toml'],['3. 编写 Project Config','ConfigForge.toml']],
  'Target-Validation': [['5.2 ExportView','Filter rows and fields']],
  Runtime: [
    ...['C#','C++','TypeScript','Lua','Java','Rust'].map(lang => [lang, lang]),
    ['选择一套','Pick a target'], ['按条件选择','Follow a composite']
  ],
  'Quick-Start': [['用 CFS 导出','Export and test'], ['读回刚刚','Read back']],
  DSL: [['读取 CSV','Sources and'],['类型与字段','Types and'],['表、片段','Tables,'],
    ['注解与业务','Fragments and'],['选择目标','Targets']],
  'Index-Cookbook': ['Items and','Experience','Weighted','Draw without','Level eligibility','Reverse references']
    .map((name,i) => [String(i+7).padStart(2,'0')+' ',name]),
  'Group-Coverage': [['3. 启用','Find a pool'],['用复合键示例','Reproduce both']],
  'Data-Model': [['4.3 ', 'Choose the shape']]
};

export function pairHeadings(key, zh, en) {
  const pairs = new Map();
  for (const id of zh.keys()) if (en.has(id)) pairs.set(id,id);
  const find = (headings,prefix) => [...headings].find(([,title]) => title.startsWith(prefix))?.[0];
  for (const [cn,us] of equivalents[key] || []) {
    const a = find(zh,cn), b = find(en,us);
    if (a && b) pairs.set(a,b);
  }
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
  for (const {relative, key, title, content, group, headings} of records.values()) {
    const english = relative.startsWith('en/');
    const id = ids.get(relative);
    const other = (english?'zh-CN/':'en/') + key.toLowerCase() + '/';
    const pair = records.get(other);
    const map = english ? pairHeadings(key,pair.headings,headings) : pairHeadings(key,headings,pair.headings);
    if (english) {
      peers[ids.get(other)] = id;
      peers[id] = ids.get(other);
      if (!ids.get(other).startsWith('lab-')) {
        for (const [zh,en] of map) {
          peers[ids.get(other)+'-'+zh] = id+'-'+en;
          peers[id+'-'+en] = ids.get(other)+'-'+zh;
        }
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
        return 'href="#'+target+(url.hash && !target.startsWith('lab-') ? '-'+decodeURIComponent(url.hash.slice(1)) : '')+'"';
      });
    const back = !catalog.some(([, ,page])=>page===key) ?
      '<p><a href="#case-gallery">'+(english?'Back to game demos (Chinese)':'返回游戏案例')+' ↑</a></p>' : '';
    sections.push(`<article id="${id}" lang="${english?'en':'zh-CN'}" data-page="${relative}"${english?' hidden':''}><h1>${title}</h1>${back}${html}</article>`);
  }
  // Cross-links to other courses do not establish lesson ownership.
  for (const [name,id] of catalog.filter(([,id])=>id.startsWith('lab-'))) {
    for (const [,lesson] of sources.get(name).matchAll(/<!-- lesson ([\w-]+) -->/g))
      peers['lab-'+lesson] = peers[id];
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
