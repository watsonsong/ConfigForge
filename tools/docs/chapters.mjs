import { ruleRoutes } from './catalog.mjs';
import { readerPanel } from './journey.mjs';
import { reviewPanel } from './review.mjs';
import { metadata } from './sharing.mjs';
import { checkSearch } from './check-search.mjs';
import { pairHeadings } from './reading.mjs';
import { readerStyle, readerScript, renderCode, indexArticle } from './reader.mjs';
import { editorIntro, caseSettings, caseView, swordPanel } from './game-cases.mjs';
import { evidence, highlights } from './reference.mjs';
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
  const spec = caseSettings(key,en,data);
  const scripts = ['queries.js','case.js'].map(name => readFileSync(new URL(name, import.meta.url),'utf8')).join('\n');
  const args = JSON.stringify([spec,data[spec.field]]).replaceAll('<','\\u003c');
  return caseView(en) + `<script>${scripts}\nmountCase(...${args});</script>`;
}

function englishLesson(key, html, data) {
  if (key === 'Index-Tutorial') return html.replace('</p>', () => '</p>' + demo('Leveling', true, data));
  if (!['Tutorial','Modeling'].includes(key)) return html;
  const field = (name, value) => `<label>${escape(name)} <input name="${escape(name)}" value="${escape(String(value))}"></label>`;
  const widget = (id, title, inputs) => `<form class="demo" data-lesson="${id}" hidden>
    <fieldset><legend>${title}</legend><div class="options">${inputs}</div></fieldset>
    <output class="card" aria-live="polite"></output><button type="reset">Reset</button></form>`;
  const model = {kinds:data.kinds, items:data.items, minimum:data.minimum, presence:data.presence};
  const weapon = data.variants.find(row => row.path === 'weapons.csv');
  const fragments = [...new Set(data.variants.flatMap(row => row.fragments))].map(part =>
    `<label><input type="checkbox" name="${escape(part)}" ${weapon.fragments.includes(part)?'checked':''}>${escape(part)}</label>`).join('');
  const panels = {
    sword:swordPanel(true,'../quick-start/'),
    targets:demo('Targets',true,data),
    kind:widget('kind','Quest 5001 · ' + data.kinds.map(k=>escape(k.name)).join(' / '),field('quest_type','story')),
    cost:widget('cost','Quest 5002 · second cost',field('item_id',data.costs[1].item_id) + field('amount',data.costs[1].amount)),
    fragments:widget('fragments','Weapon · check dependencies and exclusions',fragments)
  };
  const scripts = (key === 'Tutorial' ? [] : ['queries.js']).concat('lesson-preview.js')
    .map(file => readFileSync(new URL(file, import.meta.url),'utf8')).join('\n');
  return html.replace(/<!-- preview (\w+) -->/g, (_,name) => {
    if (!panels[name]) throw Error('Unknown lesson ' + name);
    return panels[name];
  }) + `<script>${scripts}\nmountLessons(${JSON.stringify(model).replaceAll('<','\\u003c')});</script>`;
}

export function chaptersSite({pages, labData, site, wiki, rewrite, label, slug, anchorSet, output, records}) {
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
    const heading = en ? 'From an iron sword to game data' : '从一把铁剑到游戏数据';
    const intro = en ? 'Set attack to 150 to catch a bad CSV value. Fix it to 15 and look up the sword by ID. Then change a quest cost and follow its item reference in C# or C++.' :
      '把攻击力改成 150，看看哪行出错。修复为 15，再改一笔任务消耗，用 C# 或 C++ 读回关联的道具。';
    const link = key => '[' + (en && key === 'Configuration' ? 'Project files and imports' : titleOf(lang, key)) + '](' + wiki + key + ')';
    const list = keys => [...keys].map(key => '- ' + link(key)).join('\n');
    const groups = tasks.map(g => [en ? g.en : g.zh, g.entries.map(row => row[2])]);
    const sections = groups.flatMap(([title,keys]) => ['## ' + title, list(keys)]).join('\n\n');
    const directory = [intro, sections, en ? '## Runnable game examples' : '## 工程案例', list(cases.keys())].join('\n\n');
    output.set(en?'Home-en':'Home',en ? sections.replaceAll(wiki, wiki + 'EN-') : sections);
    for (const key of ['', ...names]) {
      const entry = pages.get(key);
      const title = key ? titleOf(lang, key) : heading;
      const body = !key ? directory : cases.has(key) ? cases.get(key)[lang].body :
        en ? entries.get(key).body : rewrite(entry).replace(/^# .*\n/, '');
      if (key && (en || cases.has(key))) {
        const wikiBody = body.replaceAll('](#', '](' + wiki + (en ? 'EN-' : '') + key + '#')
          .replace(/<!-- preview \w+ -->/g, '');
        output.set((en ? 'EN-' : '') + key, '# ' + title + '\n\n' + wikiBody + '\n');
      }
      const relative = url(lang, key);
      if (key) {
        const current = (en ? 'EN-' : '') + key;
        const toggle = en ? '[简体中文](' + wiki + key + ')' : '[English](' + wiki + 'EN-' + key + ')';
        const online = en ? (['Tutorial','Index-Tutorial','Modeling'].includes(key) ? 'Try the interactive lesson' : 'Read online') : '在线阅读';
        output.set(current, toggle + ' · [' + online + '](' + site + relative + ')\n\n' + output.get(current));
      }
      const base = key ? '../../' : '../';
      const md = new Marked({gfm:true});
      const titles = new Map();
      const counts = new Map();
      const lessons = new Map();
      const owned = new Set([...(entry?.source || '').matchAll(/<!-- lesson ([\w-]+) -->/g)].map(m=>'lab-'+m[1]));
      let section;
      const headings = [];
      md.use({renderer:{
        code:renderCode,
        heading({tokens, text, depth}) {
          const name = slug(text);
          const n = counts.get(name) || 0;
          counts.set(name, n + 1);
          const id = name + (n ? '-' + n : '');
          titles.set(id,text);
          section = id;
          if (depth === 2) headings.push('<a href="#' + id + '">' + escape(text.replaceAll('`','')) + '</a>');
          return '<h' + depth + ' id="' + id + '">' + this.parser.parseInline(tokens) + '</h' + depth + '>';
        },
        link({href, tokens}) {
          if (href === site + 'game-systems.zip') href = base + 'game-systems.zip';
          else if (href.startsWith(wiki)) {
            const [page, hash] = href.slice(wiki.length).replace(/^EN-/, '').split('#');
            if (!names.includes(page)) throw Error('Unknown chapter ' + page);
            href = base + url(lang, page) + (hash ? '#' + hash : '');
          } else if (href.startsWith(site + lang + '/')) {
            href = base + href.slice(site.length);
          } else if (href.startsWith(site + '#')) {
            const lab = href.split('#')[1];
            if (!anchorSet.has(lab)) throw Error('Missing lab ' + href);
            // Ignore links into other courses and the chapter footer.
            if (owned.has(lab) && section && !lessons.has(lab)) lessons.set(lab,section);
            href = base + href.slice(site.length);
          }
          return '<a href="' + escape(href) + '">' + this.parser.parseInline(tokens) + '</a>';
        }
      }});
      let article = md.parse(body);
      if (key) records.set(relative, {key, relative, title:escape(title), content:article, headings:titles, lessons,
        group: groups.find(([,keys]) => keys[0] === key)?.[0] ||
          (key === cases.keys().next().value ? (en ? 'Game examples' : '工程案例') : '')});
      if (en) article = englishLesson(key, article, labData);
      if (!key) {
        const targets = en ? 'Why does a quest disappear on the server?' : '为什么同一个任务在服务端消失了？';
        article = article.replace('</p>', () => '</p>' + swordPanel(en,'quick-start/',true) + highlights(en,labData,page=>base+url(lang,page)) +
          reviewPanel(en,labData,'editing/#quest-5001','errors/#cf_validation_foreign_key') +
          readerPanel(en,'runtime/#') +
          '<h2>'+targets+'</h2><p>'+(en ? 'Switch targets and break a prerequisite to see which side fails validation.' :
          '切换客户端和服务端，再试着制造失效的前置任务引用。')+'</p>' +
          demo('Targets',en,labData) + '<a href="targets/">'+(en?'Run this case':'运行双端案例')+' →</a>' +
          `<script>mountSword(document.querySelector('.swordDemo'));</script>` + editorIntro(en,'first-project/#'));
      }
      if (cases.has(key)) article = '<p><a href="../#'+(en?'runnable-game-examples':'工程案例')+'">'+
        (en?'All game examples':'全部游戏案例')+' ↑</a></p>' + article.replace('</p>', () => '</p>' + demo(key, en, labData));
      indexArticle(searchRows,relative,title,article,cases.has(key));
      const paragraphs = [...article.matchAll(/<p>(.*?)<\/p>/gs)]
        .map(match => match[1].replace(/<[^>]+>/g,'').replace(/\s+/g,' ').trim());
      const summary = (paragraphs.find(text => text.length >= 40 && !text.includes(' · ')) || intro).slice(0,155);
      const canonical = site + relative;
      const alternate = languages.map(l => `<link rel="alternate" hreflang="${l}" href="${site + url(l,key)}">`).join('\n');
      const nav = keys => [...keys].map(k => `<a href="${base + url(lang,k)}"${key===k?' aria-current="page"':''}>${escape(titleOf(lang,k))}</a>`).join('');
      const switcher = `<a lang="${other}" href="${base + url(other,key)}">${en?'简体中文':'English'}</a>`;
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
${metadata(title+' · ConfigForge',summary,canonical,lang)}
${alternate}
<link rel="stylesheet" href="${base}guides.css"></head>
<body><header><a class="brand" href="${en ? base + lang + '/' : base}"><img src="${base}configforge-icon.svg" width="34" height="34" alt="">ConfigForge</a><a href="${base+lang}/">${en?'Guides':'指南'}</a>${switcher}<a href="${repo}/releases/latest">${en?'Download':'下载'} ↓</a></header>
<div class="frame"><main><small>${escape(en && label.startsWith('开发') ? 'Development preview' : label)}</small><h1>${escape(title)}</h1>
${!key ? `<div class="buttons"><a href="#try-sword">${en?'Try the sword here':'在线改铁剑'} →</a><a href="quick-start/#${en?'export-and-test-the-limit':'用-cfs-导出一把铁剑'}">${en?'Run locally':'本地跑一次'}</a></div>` : ''}
${headings.length >= 5 ? `<details class="outline"><summary>${en?'On this page':'本页目录'} · ${headings.length}</summary><div>${headings.join('')}</div></details>` : ''}
${article}
${key ? '' : evidence(en)}
<footer><a href="${repo}/releases/latest">${en?'Download CLI and examples':'下载 CLI 和示例'}</a> · <a href="${repo}">GitHub</a></footer></main>
${key ? `<nav><b>${en?'Game examples':'工程案例'}</b>${nav(cases.keys())}${groups.map(([title,keys]) => '<b>' + title + '</b>' + nav(keys)).join('')}</nav>` : ''}</div>${preview}<script src="${base}reader.js" data-base="${base}"></script></body></html>\n`;
      if (files.has(relative+'index.html')) throw Error('Duplicate public URL ' + relative);
      files.set(relative+'index.html', html);
      urls.push(canonical);
    }
    if (process.argv.includes('--check')) checkSearch(searchRows,lang);
    files.set('search-' + lang + '.js','window.configForgeSearch=' + JSON.stringify(searchRows) + ';\n');
  }
  for (const key of names) {
    const cn = url('zh-CN',key), us = url('en',key);
    const pairs = pairHeadings(key, records.get(cn), records.get(us));
    records.get(cn).pairs = pairs;
    for (const path of [cn,us]) {
      const peer = path === cn ? pairs : new Map([...pairs].map(([a,b])=>[b,a]));
      const file = path + 'index.html';
      files.set(file, files.get(file).replace(/<h[2-6] id="([^"]+)"/g,
        (tag,id)=>peer.has(id) ? tag + ' data-peer="' + escape(peer.get(id)) + '"' : tag));
    }
  }
  // Some rules are described in the Chinese relations guide but share the
  // English recipe chapter. Keep both existing public URLs stable.
  for (const {name,key,anchor} of ruleRoutes) {
    if (key==='Validation-Recipes') continue;
    const pair = (path,id,page,peer) => {
      const file = path+'index.html';
      const tag = ' id="'+id+'">';
      const body = files.get(file);
      if (!body.includes(tag)) throw Error('Missing or already paired recipe '+path+id);
      files.set(file,body.replace(tag,' id="'+id+'" data-peer="'+peer+'" data-peer-page="'+page.toLowerCase()+'">'));
    };
    pair(url('zh-CN',key),anchor,'Validation-Recipes',name);
    pair(url('en','Validation-Recipes'),name,key,anchor);
  }
  files.set('reader.js',readerScript);
  files.set('guides.css', style + '\n' + readerStyle + readFileSync(new URL('case.css',import.meta.url),'utf8'));
  files.set('sitemap.xml', '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' +
    [site, ...urls].map(loc => '<url><loc>'+loc+'</loc></url>').join('\n') + '\n</urlset>\n');
  return files;
}
