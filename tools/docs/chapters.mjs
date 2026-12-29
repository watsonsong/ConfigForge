import { readerStyle, readerScript, renderCode, indexArticle } from './reader.mjs';
import { editorIntro } from './game-cases.mjs';
import { evidence } from './reference.mjs';
import { Marked } from 'marked';
import { readFileSync } from 'node:fs';
import { guides } from './guides.mjs';
import { tasks, navigationTitle } from './manual.mjs';

const escape = text => text.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
const languages = ['en','zh-CN'];
const url = (lang, key) => lang + '/' + (key ? key.toLowerCase() + '/' : '');
const repo = 'https://github.com/watsonsong/ConfigForge';
const style = readFileSync(new URL('chapters.css', import.meta.url), 'utf8');

function demo(key, en, data) {
  const [name, rows, min, max, value, title] = {
    Inventory: ['ore',data.materials,1,3 * data.materials.find(r => r.id === 2001)['stack.max_stack'],1001,en?'Ore in an empty bag':'空背包收到的矿石数'],
    Targets: ['side',data.quests,1,2,1,en?'View (1 client, 2 server)':'查看目标（1 客户端，2 服务端）'],
    Quests: ['job',data.quests,1,3,2,en?'Class at level 3 after 5001':'完成 5001 的 3 级玩家职业'],
    Leveling: ['xp',data.levels,0,600,350,en?'Experience':'累计经验'],
    Loot: ['level',data.drops,1,65,23,en?'Player level':'玩家等级']
  }[key];
  const scripts = ['queries.js', 'case.js'].map(name => readFileSync(new URL(name, import.meta.url), 'utf8')).join('\n');
  return `<section class="demo" hidden><label for="query">${title}<strong id="current"></strong></label>
    <input id="query" name="${name}" type="range" min="${min}" max="${max}" value="${value}">
    <output id="result" for="query"></output></section>
    <script>const rows = ${JSON.stringify(rows).replaceAll('<','\\u003c')};
    ${scripts}
    slider.parentElement.hidden = false;</script>`;
}

export function chaptersSite({pages, labData, site, wiki, rewrite, label, slug, anchorSet, output}) {
  const {entries, cases} = guides(pages, labData, site);
  const files = new Map();
  const urls = [];
  const names = [...pages.keys(), ...cases.keys()];
  const titleOf = (lang, key) => cases.get(key)?.[lang].title ??
    (lang === 'en' ? entries.get(key).title : navigationTitle(pages.get(key).source.match(/^# (.+)$/m)[1]));
  for (const lang of languages) {
    const searchRows = [];
    const en = lang === 'en';
    const other = en ? 'zh-CN' : 'en';
    const heading = en ? 'Game configuration from spreadsheets to runtime' : '游戏配置开发指南';
    const intro = en ? 'Start with a sword in ConfigForge DSL. Validate CSV and Excel data. Generate matching game data and typed access code for your client and server.' :
      '从 ConfigForge DSL 定义一把铁剑开始，校验游戏配置，导出客户端和服务端数据与类型安全的访问代码。';
    const link = key => '[' + (en && key === 'Configuration' ? 'Project files and imports' : titleOf(lang, key)) + '](' + wiki + key + ')';
    const list = keys => [...keys].map(key => '- ' + link(key)).join('\n');
    const groups = tasks.map(g => [en ? g.en : g.zh, g.entries.map(row => row[2])]);
    const directory = [intro, ...groups.flatMap(([title,keys]) => ['## ' + title, list(keys)]),
      en ? '## Runnable game examples' : '## 工程案例', list(cases.keys())].join('\n\n');
    if (en) output.set('Home-en', '[简体中文](' + wiki + 'Home) · [Read online](' + site + 'en/)\n\n# ConfigForge\n\n' + directory.replaceAll(wiki, wiki + 'EN-') + '\n');
    for (const key of ['', ...names]) {
      const entry = pages.get(key);
      const title = key ? titleOf(lang, key) : heading;
      const body = !key ? directory : cases.has(key) ? cases.get(key)[lang].body :
        en ? entries.get(key).body : rewrite(entry).replace(/^# .*\n/, '');
      if (key && (en || cases.has(key))) {
        output.set((en ? 'EN-' : '') + key, '# ' + title + '\n\n' + body + '\n');
      }
      const relative = url(lang, key);
      if (key) {
        const current = (en ? 'EN-' : '') + key;
        const toggle = en ? '[简体中文](' + wiki + key + ')' : '[English](' + wiki + 'EN-' + key + ')';
        const online = en ? 'Read online' : '在线阅读';
        output.set(current, toggle + ' · [' + online + '](' + site + relative + ')\n\n' + output.get(current));
      }
      const base = key ? '../../' : '../';
      const md = new Marked({gfm:true});
      const counts = new Map();
      const headings = [];
      md.use({renderer:{
        code:renderCode,
        heading({tokens, text, depth}) {
          const name = slug(text);
          const n = counts.get(name) || 0;
          counts.set(name, n + 1);
          const id = name + (n ? '-' + n : '');
          if (depth === 2) headings.push('<a href="#' + id + '">' + escape(text.replaceAll('`','')) + '</a>');
          return '<h' + depth + ' id="' + id + '">' + this.parser.parseInline(tokens) + '</h' + depth + '>';
        },
        link({href, tokens}) {
          if (href === site + 'game-systems.zip') href = base + 'game-systems.zip';
          else if (href.startsWith(wiki)) {
            const [page, hash] = href.slice(wiki.length).split('#');
            if (!names.includes(page)) throw Error('Unknown chapter ' + page);
            href = base + url(lang, page) + (hash ? '#' + hash : '');
          } else if (href.startsWith(site + lang + '/')) {
            href = base + href.slice(site.length);
          } else if (href.startsWith(site + '#')) {
            if (!anchorSet.has(href.split('#')[1])) throw Error('Missing lab ' + href);
            href = base + href.slice(site.length);
          }
          return '<a href="' + escape(href) + '">' + this.parser.parseInline(tokens) + '</a>';
        }
      }});
      let article = md.parse(body);
      if (!key) {
        const heading = escape(titleOf(lang, 'Leveling'));
        article = article.replace('</p>', () => '</p><h2>' + heading + '</h2>' + demo('Leveling', en, labData));
      }
      if (!key) article = article.replace('</p>', () => '</p>' + editorIntro(en));
      if (cases.has(key)) article = article.replace('</p>', () => '</p>' + demo(key, en, labData));
      indexArticle(searchRows,relative,title,article,cases.has(key));
      const paragraphs = [...article.matchAll(/<p>(.*?)<\/p>/gs)]
        .map(match => match[1].replace(/<[^>]+>/g,'').replace(/\s+/g,' ').trim());
      const summary = (paragraphs.find(text => text.length >= 40 && !text.includes(' · ')) || intro).slice(0,155);
      const canonical = site + relative;
      const alternate = languages.map(l => `<link rel="alternate" hreflang="${l}" href="${site + url(l,key)}">`).join('\n');
      const nav = keys => [...keys].map(k => `<a href="${base + url(lang,k)}"${key===k?' aria-current="page"':''}>${escape(titleOf(lang,k))}</a>`).join('');
      const switcher = `<a lang="${other}" href="${base + url(other,key)}">${en?'简体中文':'English'}</a>`;
      const lab = en ? 'Interactive lab (中文)' : '互动教程';
      const preview = `<script>
if (location.protocol === 'file:') {
  for (const a of document.links) {
    const url = new URL(a.href);
    if (url.protocol === 'file:' && url.pathname.endsWith('/')) {
      url.pathname += 'index.html';
      a.href = url.href;
    }
  }
}
</script>`;
      const html = `<!doctype html>
<html lang="${lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)} · ConfigForge</title>
<meta name="description" content="${escape(summary)}">
<link rel="canonical" href="${canonical}">
${alternate}
<meta property="og:title" content="${escape(title)} · ConfigForge"><meta property="og:url" content="${canonical}">
<meta property="og:description" content="${escape(summary)}">
<link rel="stylesheet" href="${base}guides.css"></head>
<body><header><a class="brand" href="${en ? base + lang + '/' : base}"><img src="${base}configforge-icon.svg" width="34" height="34" alt="">ConfigForge</a><a href="${base+lang}/">${en?'Guides':'指南'}</a>${switcher}<a href="${repo}/releases/latest">${en?'Download':'下载'} ↓</a></header>
<div class="frame"><main><small>${escape(en && label.startsWith('开发') ? 'Development preview' : label)}</small><h1>${escape(title)}</h1>
${!key ? `<div class="buttons"><a href="${base + url(lang,'Quick-Start')}">${en?'Quick start':'快速开始'} →</a><a href="${base}#lab-sword">${lab}</a></div>` : ''}
${headings.length >= 5 ? `<details class="outline"><summary>${en?'On this page':'本页目录'} · ${headings.length}</summary><div>${headings.join('')}</div></details>` : ''}
${article}
${key ? '' : evidence(en)}
<footer><a href="${repo}/releases/latest">${en?'Download CLI and examples':'下载 CLI 和示例'}</a> · <a href="${repo}">GitHub</a></footer></main>
${key ? `<nav><b>${en?'Game examples':'工程案例'}</b>${nav(cases.keys())}${groups.map(([title,keys]) => '<b>' + title + '</b>' + nav(keys)).join('')}</nav>` : ''}</div>${preview}<script src="${base}reader.js" data-base="${base}"></script></body></html>\n`;
      if (files.has(relative+'index.html')) throw Error('Duplicate public URL ' + relative);
      files.set(relative+'index.html', html);
      urls.push(canonical);
    }
    files.set('search-' + lang + '.js','window.configForgeSearch=' + JSON.stringify(searchRows) + ';\n');
  }
  files.set('reader.js',readerScript);
  files.set('guides.css', style + '\n' + readerStyle);
  files.set('sitemap.xml', '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' +
    [site, ...urls].map(loc => '<url><loc>'+loc+'</loc></url>').join('\n') + '\n</urlset>\n');
  return files;
}
