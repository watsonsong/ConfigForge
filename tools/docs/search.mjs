// Compiled into reader.js and the standalone manual. No network or tokenizer
// service is needed. Each result still points to a real indexed heading.
export function finder(rows, glossary) {
  const normalize = text => text.normalize('NFKC').trim().toLowerCase();
  const entries = rows.map(row => {
    const [href,title,part,text] = row;
    const page = row[5] || href.split('#')[0];
    return {row, page:page.split('/').at(-2), part:normalize(part),
      title:normalize(title), heading:normalize(title+' '+part), body:normalize(text)};
  });
  const codes = new Set(entries.filter(e=>e.page==='errors').map(e=>e.part)
    .filter(p=>/^(cf_|[a-z_]+\.)/.test(p)));
  const tasks = [
    [/删|改名|影响|依赖|引用|反查|delet|remov|renam|referr|referenc|depend|used by|uses?\b/, /道具|物品|哪些表|谁在|item|\bore\b|ref[s]?\b|表引用/, 'editing', /策划改表/],
    [/空|漏|缺|没有|为零|未配置|missing|empty|zero|no (rows|entries)/, /池|组|分组|pool|group/, 'group-coverage', /启用掉落池|find a pool/],
    [/权重|概率|weights?|probabilit/, /合计|总和|100|超|不对|total|sum|wrong|mismatch/, 'validators', /break a loot pool|\bsum\b|求和/],
    [/经验|\bxp\b|experience/, /等级|升级|门槛|level|threshold/, 'index-cookbook', /累计经验|experience thresholds/],
    [/不写|不生成|仅检查|只校验|预检|预览|without writing|preview|dry[ -]?run/, /./, 'cli', /cli 总体形式|dry-run|^$/],
    [/报错|错误|报告|report|error/, /策划|报告|html|designer/, 'validation-report', /如何生成报告|^$/],
    [/改完表|游戏|数据|game|data/, /旧值|旧数据|没更新|没变|stale|old value|old data/, 'quick-start', /读回|read back/],
    [/铁剑|攻击力|sword|attack/, /读回|旧|没变|read|stale|old/, 'quick-start', /读回|read back/],
    [/客户端|服务端|client|server/, /看不到|隐藏|可见|过滤|不可见|missing|hidden|visible|filter/, 'target-validation', /exportview 过滤规则|^$/],
    [/循环|环路|cycle|cyclic/, /任务|前置|quest|prerequisite/, 'relations', /prevent cycles|循环|环路/],
    [/外键|foreign key|关联/, /找不到|不存在|失效|missing|invalid|not found/, 'errors', /^cf_validation_foreign_key$/],
  ];
  return raw => {
    const q = normalize(raw);
    if (!q) return [];
    const pasted = new Set((q.match(/\b(?:cf_[a-z\d_]+|[a-z_]+\.[a-z\d_]+)\b/g)||[]).filter(code=>codes.has(code)));
    const task = tasks.find(([a,b]) => a.test(q) && b.test(q));
    const language = q.match(/c\+\+|c#|csharp|\bcpp\b|typescript|\bts\b|\blua\b|\bjava\b|\brust\b/)?.[0];
    const lang = ({csharp:'c#',cpp:'c++',ts:'typescript'})[language] || language;
    const words = q.split(/[\s，。？！、,?!]+/).filter(Boolean);
    const terms = glossary.find(group => group.includes(q)) || [];
    const hits = [];
    for (const {row,page,part,title,heading,body} of entries) {
      let rank;
      if (page==='errors' && pasted.has(part)) rank = -4;
      else if (pasted.size) continue;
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
