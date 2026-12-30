// Compiled into reader.js and the standalone manual. No network or tokenizer
// service is needed. Each result still points to a real indexed heading.
export function finder(rows, glossary, commandFlags, recipeIds) {
  const normalize = text => text.normalize('NFKC').trim().toLowerCase();
  const entries = rows.map(row => {
    const [href,title,part,text] = row;
    const page = row[5] || href.split('#')[0];
    return {row, page:page.split('/').at(-2), part:normalize(part),
      title:normalize(title), heading:normalize(title+' '+part), body:normalize(text)};
  });
  const codes = new Set(entries.filter(e=>e.page==='errors').map(e=>e.part)
    .filter(p=>/^(cf_|[a-z_]+\.)/.test(p)));
  const flags = new Set(entries.filter(e=>e.page==='cli' && /^--[\w-]+$/.test(e.part)).map(e=>e.part));
  // Both page indexes and the offline DOM carry the same command headings.
  const commands = new Map(entries.filter(e=>e.page==='cli' && /^config-forge [a-z]+$/.test(e.part))
    .map(e=>[e.part.split(' ')[1],e.part]));
  const options = new Map([...commands].map(([name,part])=>[part,new Set(commandFlags[name])]));
  const tasks = [
    [/\bzed\b/, /./, 'first-project', /在 zed|install the zed/],
    [/升级|更新版本|upgrade|update.*version/, /版本|工具|cli|configforge|config-forge|^upgrade$|version/, 'quick-start', /升级版本|upgrade configforge/],
    [/加|新增|添加|增加|add|new/, /一列|字段|新列|column|field/, 'quick-start', /给铁剑新增|add a column/],
    [/公式|formula/, /未更新|没更新|旧|缓存|重算|stale|cache|recalculat|not updat/, 'first-project', /使用 xlsx|read an xlsx/],
    [/^(铁剑|iron sword|sword)$/, /./, 'quick-start', /用 cfs 导出|export and test/],
    [/表字典|数据字典|table dictionary|schema docs/, /./, 'schema-docs', /如何配置文档导出|configure dictionary/],
    [/资源|asset|icon/, /路径|path|找不到|missing/, 'assets', /project config:search paths|configure asset/],
    [/索引|index/, /查不到|找不到|missing|empty/, 'index-operations', /先确定|check the query/],
    [/runtime\.(zip|json)|--runtime|独立运行时|standalone runtime/, /./, 'runtime', /使用 runtime 包|use the runtime package/],
    [/下载|选包|download|which package/, /包|选|平台|package|platform|download/, 'quick-start', /选择下载与安装|choose a download/],
    [/unity|unreal|虚幻/, /读取|接入|加载|导出|read|load|export|integrat/, 'engine-mappings', /工程配置片段|unity and unreal/],
    [/任务|quest/, /5001|换消耗|改消耗|change.*cost/, 'editing', /^quest 5001$/],
    [/比较|对比|差异|compare|comparison|changes?/, /版本|快照|versions?|snapshots?/, 'cli', /^config-forge diff$/],
    [/多跳|间接引用|传递依赖|indirect references?|transitive/, /./, 'cli', /^config-forge impact$/],
    [/环境|工具链|toolchain/, /检查|诊断|check|missing/, 'cli', /^config-forge doctor$/],
    [/vs\s*code|vsix/, /安装|扩展|插件|跳转|补全|高亮|install|extension|go to definition/, 'first-project', /在 vs code 中修复|install the vs code/],
    [/excel|xlsx|工作簿/, /公式|没更新|未更新|旧|缓存|重算|formula|cache|stale|recalculat/, 'first-project', /使用 xlsx|read an xlsx/],
    [/并发|线程|并行|workers?|threads?|parallelism/, /调|设置|几|多少|how|limit|set/, 'cli', /^--jobs$/],
    [/串行|serially|single thread/, /./, 'cli', /^--serial$/],
    [/保护|覆盖|写盘|overwrite|overwriting|protect/, /文件|输出|旧|写盘|files?|output/, 'cli', /^--write-mode$/],
    [/报告|report/, /路径|位置|保存|存到|path|save|location/, 'cli', /^--report-output$/],
    [/报告|report/, /标题|title/, 'cli', /^--report-title$/],
    [/限制|隔离|restrict|sandbox|isolate/, /输入|inputs?/, 'cli', /^--isolate-inputs$/],
    [/限制|隔离|restrict|sandbox|isolate/, /导入|imports?/, 'cli', /^--restrict-imports$/],
    [/json/, /诊断|stderr|diagnostic/, 'cli', /^--diagnostic-format$/],
    [/耗时|trace|timing/, /任务|tasks?/, 'cli', /^--trace-tasks$/],
    [/删|改名|影响|依赖|引用|反查|delet|remov|renam|referr|referenc|depend|used by|uses?\b/, /道具|物品|哪些表|谁在|item|\bore\b|ref[s]?\b|表引用/, 'editing', /策划改表/],
    [/空|漏|缺|没有|为零|未配置|missing|empty|zero|no (rows|entries)/, /池|组|分组|pool|group/, 'group-coverage', /启用掉落池|find a pool/],
    [/权重|概率|weights?|probabilit/, /合计|总和|100|超|不对|total|sum|wrong|mismatch/, 'validators', /break a loot pool|\bsum\b|求和/],
    [/经验|\bxp\b|experience/, /等级|升级|门槛|level|threshold/, 'index-cookbook', /累计经验|experience thresholds/],
    [/不写|不生成|仅检查|只校验|预检|预览|without writing|preview|dry[ -]?run/, /./, 'cli', /^--dry-run$/],
    [/报错|错误|报告|report|error/, /策划|报告|html|designer/, 'validation-report', /如何生成报告|generate a report/],
    [/改完表|游戏|数据|game|data/, /旧值|旧数据|没更新|没变|stale|old value|old data/, 'quick-start', /读回|read back/],
    [/铁剑|攻击力|sword|attack/, /读回|旧|没变|read|stale|old/, 'quick-start', /读回|read back/],
    [/客户端|服务端|client|server/, /看不到|隐藏|可见|过滤|不可见|missing|hidden|visible|filter/, 'target-validation', /exportview 过滤规则|filter rows and fields/],
    [/循环|环路|cycle|cyclic/, /任务|前置|quest|prerequisite/, 'relations', /prevent cycles|循环|环路/],
    [/外键|foreign key|关联/, /找不到|不存在|失效|missing|invalid|not found/, 'errors', /^cf_validation_foreign_key$/],
  ];
  return raw => {
    const q = normalize(raw);
    if (!q) return [];
    const pasted = new Set((q.match(/\b(?:cf_[a-z\d_]+|[a-z_]+\.[a-z\d_]+)\b/g)||[]).filter(code=>codes.has(code)));
    const command = commands.get(q.match(/^(?:(?:cargo run --|(?:\S*[\/\\])?config-forge(?:\.exe)?)\s+)?([a-z]+)(?:\s|$)/)?.[1]);
    const requested = new Set([...q.matchAll(/(?:^|[^\w-])(--[a-z][a-z0-9-]*)/g)]
      .map(match=>match[1]));
    const localOption = q.match(/^(--[a-z][a-z0-9-]*)(?:[=\s]|$)/)?.[1];
    const task = tasks.find(([a,b]) => a.test(q) && b.test(q));
    const language = q.match(/c\+\+|c#|csharp|\bcpp\b|typescript|\bts\b|\blua\b|\bjava\b|\brust\b/)?.[0];
    const lang = ({csharp:'c#',cpp:'c++',ts:'typescript'})[language] || language;
    const words = q.split(/[\s，。？！、,?!]+/).filter(Boolean);
    const terms = glossary.find(group => group.includes(q)) || [];
    const rule = q.replace(/^@|^validator\s+/,'');
    const hits = [];
    for (const {row,page,part,title,heading,body} of entries) {
      let rank;
      if (page==='errors' && pasted.has(part)) rank = -5;
      else if (pasted.size) continue;
      else if (recipeIds[row[0]] === rule) rank = -4;
      else if (page==='cli' && command && part===command) rank = -4;
      else if (page==='cli' && flags.has(part) && requested.has(part)) rank = -3;
      else if (page==='cli' && localOption && options.get(part)?.has(localOption)) rank = -2;
      else if (part === q || title === q && !part) rank = -3;
      else if (lang && page==='runtime' && (part===lang || part.startsWith(lang+' ') || lang==='c++' && part.startsWith('c++17'))) rank = -2;
      else if (task && page===task[2]) rank = task[3].test(part) ? -2 : !part ? -1 : undefined;
      if (rank === undefined) {
        if (heading.includes(q)) rank = 0;
        else if (body.includes(q)) rank = 1;
        else if (words.length && words.every(w=>heading.includes(w) || body.includes(w))) rank = 2;
        else if (terms.some(t=>heading.includes(t))) rank = 3;
        else if (terms.some(t=>body.includes(t))) rank = 4;
        else continue;
      }
      hits.push({row,rank});
    }
    return hits.sort((a,b)=>a.rank-b.rank);
  };
}
