import { metadata, site } from './sharing.mjs';
import { technicalReport, updateReadmes } from './readme.mjs';
import { parse as parseToml } from 'smol-toml';
import { readerStyle, readerScript, renderCode } from './reader.mjs';
import { scenarios, swordPanel, editorIntro, caseSettings, caseView, pageName } from './game-cases.mjs';
import { overview, readerPanel, supportHtml } from './journey.mjs';
import { reviewPanel } from './review.mjs';
import {userSource, evidence, highlights} from './reference.mjs';
import { taskStart, chapters as manual, tutorials, navigationTitle } from './manual.mjs';
import { renderPublic, sourceUrl } from './render-public.mjs';
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Marked } from 'marked';

const root = fileURLToPath(new URL('../../', import.meta.url));
const design = path.join(root, 'docs/Design');
const files = ['README.md', ...readdirSync(design).filter(name => name.endsWith('.md') && name !== 'README.md').sort()];
const cookbook = '../Manual/index-cookbook.md';
const operations = '../Manual/index-operations.md';
files.splice(files.indexOf('04a-index.md') + 1, 0, cookbook, operations);
// Derive anchors from chapter numbers so adding 09a does not renumber 10 and later.
const chapterIds = new Map(files.map(name => {
  if (name === 'README.md') return [name, 'design-0'];
  if (name === operations) return [name, 'design-operations'];
  if (name === cookbook) return [name, 'design-cookbook'];
  const chapter = /^(\d{2})([a-z]?)-/.exec(name);
  if (!chapter) throw new Error('Expected a numbered Design topic: ' + name);
  return [name, 'design-' + Number(chapter[1]) + chapter[2]];
}));
const escape = value => value.replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const slug = value => value.toLowerCase().replace(/<[^>]*>/g, '').replace(/[^\p{L}\p{N}\p{M}_\-\s]/gu, '').replace(/ /g, '-');
const editions = [
  { user: false, chapters: files, output: 'Design/html/index.html' },
  { user: true, chapters: manual.map(([name]) => name), output: 'Manual/html/index.html' },
];
const editionPaths = new Set(editions.map(edition => path.join(root, 'docs', edition.output)));
for (const edition of editions) render(edition);
updateReadmes(process.argv.includes('--check'));

function render({ user, chapters, output: relative }) {
  const ids = user ? new Map(manual) : chapterIds;
  const sources = new Map();
  const sections = [];
  const navigation = [];

  for (const name of chapters) {
    let source = readFileSync(path.join(design, name), 'utf8').replaceAll('\r\n', '\n');
    if (!user && name==='README.md') source = source.replace('<!-- public-measurements -->',technicalReport);
    if (user) {
      source = userSource(name, source).replaceAll('cargo run -- --project tests/fixtures/standard_project/', 'config-forge --project standard/')
        .replaceAll(/cargo run -- (refs|doctor) --project tests\/fixtures\/standard_project\//g, 'config-forge $1 --project standard/')
        .replaceAll('cargo run -- validators', 'config-forge validators')
        .replaceAll('cargo doctor --project tests/fixtures/standard_project/', 'config-forge doctor --project standard/')
        .replaceAll('cargo doctor --project', 'config-forge doctor --project');
    }
    if (user && source.includes('--project standard/')) {
      source = source.replace(/([在从])仓库根(?:目录)?/g, '$1示例包根目录')
        .replaceAll('仓库里的[标准工程]', '示例包里的[标准工程]');
    }
    if (user && source.includes('cargo test --test') && !source.includes('源码仓库验证')) {
      source = source.replaceAll('```bash\ncargo test --test', '仅源码仓库 · 在仓库根目录安装好 Rust 工具链后执行。\n\n```bash\ncargo test --test');
    }
    sources.set(name, source);
    const id = ids.get(name);
    const title = source.match(/^# (.+)$/m)[1];
    const counts = new Map();
    const markdown = new Marked({ gfm: true });
    markdown.use({ renderer: {
      code: renderCode,
      heading({ tokens, depth, text }) {
        const base = slug(text);
        const count = counts.get(base) ?? 0;
        counts.set(base, count + 1);
        const anchor = `${id}-${base}${count ? `-${count}` : ''}`;
        return `<h${depth} id="${escape(anchor)}">${this.parser.parseInline(tokens)}</h${depth}>\n`;
      },
      link({ href, title, tokens }) {
        let target = href;
        if (!/^(?:[a-z]+:|\/\/)/i.test(href)) {
          const [file, fragment] = href.split('#');
          const resolved = path.resolve(path.dirname(path.join(design, name)), file || path.basename(name));
          const designId = ids.get(path.relative(design, resolved));
          if (editionPaths.has(resolved) && fragment) target = '#' + fragment;
          else if (designId) {
            target = `#${designId}${fragment ? `-${decodeURIComponent(fragment)}` : ''}`;
          } else {
            target = (user && sourceUrl(root,resolved,fragment)) || `${path.relative(path.join(design, 'html'), resolved).split(path.sep).join('/')}${fragment ? `#${fragment}` : ''}`;
          }
        }
        return `<a href="${escape(target)}"${title ? ` title="${escape(title)}"` : ''}>${this.parser.parseInline(tokens)}</a>`;
      }
    } });
    const group = user && taskStart(manual.find(row => row[0] === name)[2]);
    if (group) navigation.push('<b class="taskTitle">' + group.zh + '</b>');
    navigation.push(`<a href="#${id}">${escape(user ? navigationTitle(title) : title)}</a>`);
    const origin = user ? '' : `<p class="source"><a href="../${name}">Markdown 源文档：${name}</a></p>`;
    sections.push(`<article id="${id}"${user ? ' data-page="zh-CN/' + manual.find(row=>row[0]===name)[2].toLowerCase() + '/"' : ''}>${origin}${markdown.parse(source)}</article>`);
  }

  const asset = file => readFileSync(new URL(file, import.meta.url), 'utf8').replaceAll('\r\n', '\n');

  // Keep the teaching sequence and explanations in the guide. Only the simulation is HTML.
  const guide = path.join(root, 'docs/Manual/tutorial');
  const tour = new Marked({ gfm: true });
  tour.use({ renderer: {
      code: renderCode,
    link({ href, tokens }) {
      const [file, fragment] = href.split('#');
      const resolved = path.resolve(guide, file);
      const designId = ids.get(path.relative(design, resolved));
      let target = path.relative(path.join(design, 'html'), resolved).split(path.sep).join('/');
      if (user && !designId) target = sourceUrl(root,resolved) || target;
      if (designId) target = '#' + designId + (fragment ? '-' + decodeURIComponent(fragment) : '');
      if (editionPaths.has(resolved) && fragment) target = '';
      return `<a href="${escape(target + (!designId && fragment ? '#' + fragment : ''))}">${this.parser.parseInline(tokens)}</a>`;
    }
  } });
  const courses = [];
  const lessons = [];
  const principles = [];
  const blocks = tutorials.flatMap(([name]) => {
    const source = readFileSync(path.join(design, name), 'utf8').replaceAll('\r\n', '\n');
    sources.set(name, source);
    return source.split(/^## /m).slice(1);
  });
  for (const block of blocks) {
    const [title, tag, lead, list, note, links, extra] = tour.lexer('## ' + block).filter(t => t.type !== 'space');
    const lesson = tag?.raw.trim().match(/^<!-- lesson ([a-z][a-z0-9-]*) -->$/)?.[1];
    if (!lesson || lead?.type !== 'paragraph' || list?.type !== 'list' || note?.type !== 'blockquote'
        || links?.type !== 'paragraph' || extra) throw new Error('Unexpected lesson structure: ' + title.text);
    if (!list.ordered || ![3, 4].includes(list.items.length) || list.items.some(i => i.task))
      throw new Error('Each lab needs three or four ordered steps: ' + title.text);
    courses.push(`<a href="#lab-${lesson}"><b>${String(courses.length).padStart(2, '0')}</b>${escape(title.text)}</a>`);
    lessons.push(`<div id="lab-${lesson}" class="lesson" hidden><h1>${escape(title.text)}</h1>${tour.parser([lead, list])}</div>`);
    principles.push(`<div class="insight" data-for="lab-${lesson}" hidden>${tour.parser([note, links])}</div>`);
  }
  const icon = Buffer.from(asset('../../docs/brand/configforge-icon.svg')).toString('base64');
  const template = asset('tutorial.html')
    .replace(/<pre>(config-forge [^<]+)<\/pre>/g, (_,text) => renderCode({lang:'sh',text}))
    .replace('<!-- brand -->', 'data:image/svg+xml;base64,' + icon);
  const tutorial = template.replace('<!-- lessons -->', () => lessons.join('\n'))
    .replace('<!-- principles -->', () => principles.join('\n'));
  for (const [, name] of tutorial.matchAll(/id="(lab-[a-z0-9-]+)"/g)) {
    if (!template.includes(`href="#${name}"`)) throw new Error('Lesson missing from navigation: ' + name);
  }

  // Standard fixture CSV uses two header rows and one physical line per record.
  function records(name, fields) {
    const [header, , ...lines] = readFileSync(path.join(root, 'tests/fixtures/standard_project/data', name + '.csv'), 'utf8').trim().split(/\r?\n/);
    const keys = header.split(',');
    return lines.map(line => {
      const cells = [...(line + ',').matchAll(/(?:"((?:[^"]|"")*)"|([^,"]*)),/g)]
        .map(m => m[1]?.replaceAll('""', '"') ?? m[2]);
      if (cells.length !== keys.length) throw new Error('Unexpected fixture row in ' + name);
      return Object.fromEntries(fields.split(' ').map(key => {
        const value = cells[keys.indexOf(key)];
        if (value === undefined) throw new Error('Missing column ' + key);
        return [key, /^\d+$/.test(value) ? Number(value) : value];
      }));
    });
  }
  const meta = file => parseToml(asset('../../tests/fixtures/standard_project/meta/' + file + '.toml'));
  const game = meta('gameplay');
  const items = meta('items').tables.find(t => t.name === 'items');
  const cost = game.structs.find(t => t.name === 'QuestCost');
  const payment = records('quests','quest_id costs[0].item_id costs[0].amount costs[1].item_id costs[1].amount')
    .find(r => r.quest_id === 5002);
  const labData = {
    kinds: game.enums.find(e => e.name === 'QuestType').values,
    costs: [0,1].map(i => ({item_id:payment['costs['+i+'].item_id'],amount:payment['costs['+i+'].amount']})),
    minimum: cost.fields.find(f => f.name === 'amount').validators.find(v => v.kind === 'range').min,
    variants: items.sources,
    presence: items.validators.filter(v => v.kind === 'fragment_presence'),
    incoming: user ? JSON.parse(asset('references.json')) : {},
    items: items.sources.flatMap(s => records(s.path.slice(0,-4), 'id name rarity_id price')),
    levels: records('class_levels', 'class_id level min_exp'),
    drops: records('loot_pools', 'pool_id entry_id item_id weight min_player_level max_player_level reward_group'),
    materials: records('materials', 'id name stack.max_stack'),
    quests: records('quests', 'quest_id title prerequisite_quest_ids required_tags required_class_id min_player_level max_player_level')
  };

  if (user) labData.cases = Object.fromEntries(scenarios.map(([id,{zh}]) =>
    [id,{...caseSettings(pageName(id),false,labData),intro:zh[1]}]));
  const home = user ? asset('home.html')
    .replace('<!-- overview -->', () => supportHtml(false))
    .replace('<!-- sword -->', () => swordPanel(false,'#design-0',true))
    .replace('<!-- highlights -->', () => highlights(false, labData, key =>
      '#' + manual.find(([, , page]) => page === key)[1]))
    .replace('<!-- quest-review -->', () => reviewPanel(false,labData,'#editing-quest-5001','#error-codes-cf_validation_foreign_key'))
    .replace('<!-- readers -->', () => readerPanel(false,'#runtime-'))
    .replace('<!-- editor -->', () => editorIntro(false,'#first-project-'))
    .replace('<!-- game-cases -->', () => scenarios.map(([id, {zh}]) => {
      const [title, question] = zh[0].split(' · ');
      return '<button type="button" data-case="' + id + '" aria-pressed="false">' + title + '<span>' + question + '</span></button>';
    }).join(''))
    .replace('<!-- case-preview -->', () => caseView(false))
    .replace('<!-- evidence -->', () => evidence(false))
    .replace('<!-- courses -->', () => courses.join('\n'))
    .replace('<!-- chapters -->', () => navigation.join('\n')) : '';
  let html = `<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ConfigForge · 互动教程与设计手册</title>
<style>
${asset('design.css')}${readerStyle}${user ? asset('home.css') + asset('case.css') : ''}</style>
</head>
<body>
${tutorial}
${home}
<div class="layout">
<nav aria-label="设计文档目录">
  <input type="search" id="filterTitles" aria-label="检索章节目录" placeholder="筛选目录标题" hidden>
  <div id="contents">${navigation.join('\n')}</div>
  <p id="empty" hidden>未找到匹配章节</p>
</nav>
<main>${sections.join('\n')}</main>
</div>
<script>
const labData = ${JSON.stringify(labData).replaceAll('<', '\\u003c')};
${asset('queries.js')}
${asset('index-labs.js')}
${user ? asset('case.js') + asset('home.js') : ''}
${asset('design.js')}</script>
<script>${readerScript}</script>
</body>
</html>
`;

  if (user) {
    html = html.replace(/<title>.*?<\/title>/, () => metadata('ConfigForge · 互动教程与用户手册',
      overview(false).product+overview(false).intro,site,'zh-CN'))
      .replace('</head>', `<link rel="sitemap" type="application/xml" href="${site}sitemap.xml">\n</head>`)
      .replaceAll('设计手册', '用户手册').replace('设计文档目录', '用户手册目录')
      .replace('class="wordmark" href="#lab-bare"', 'class="wordmark" href="#home" aria-label="ConfigForge 首页"')
      .replace('<body>', '<body data-start="design-0">')
      .replace(/<a class="meta".*?<\/a>/, '<span class="meta">开发版 · 本地预览</span>');
    // A shared chapter can point to repository sources outside this edition.
    // Retain the label, but never send an offline reader to a missing file.
    const available = new Set([...html.matchAll(/\bid="([^"]+)"/g)].map(m => m[1]));
    html = html.replace(/<a href="([^"]+)"[^>]*>(.*?)<\/a>/gs, (link, href, label) =>
      href.startsWith('#') ? (available.has(href.slice(1)) ? link : label)
        : /^https?:/.test(href) ? link : label);
  }
  const anchors = [...html.matchAll(/\bid="([^"]+)"/g)].map(match => match[1]);
  const anchorSet = new Set(anchors);
  if (anchorSet.size !== anchors.length) throw new Error('Duplicate HTML anchors ' + anchors.filter((a,i)=>anchors.indexOf(a) !== i));
  for (const [, anchor] of html.matchAll(/href="#([^"]+)"/g)) {
    if (!anchorSet.has(anchor)) throw new Error(`Broken HTML anchor: ${anchor}`);
  }
  if (user) {
    html = renderPublic({root, labData, sources, html, anchorSet, slug});
    const all = [...html.matchAll(/\bid="([^"]+)"/g)].map(match=>match[1]);
    const available = new Set(all);
    if (available.size !== all.length) throw Error('Duplicate bilingual anchors ' + all.filter((id,i)=>all.indexOf(id)!==i).slice(0,4));
    for (const [,id] of html.matchAll(/href="#([^"]+)"/g))
      if (!available.has(id)) throw Error('Missing offline link ' + id);
  }
  const output = path.join(root, 'docs', relative);
  if (process.argv.includes('--check')) {
    if (readFileSync(output, 'utf8').replaceAll('\r\n', '\n') !== html) {
      throw new Error(relative+' is stale. Run npm run docs:build --prefix tools/docs');
    }
    console.log(`${relative} is current: ${chapters.length} documents, ${anchors.length} anchors`);
  } else {
    mkdirSync(path.dirname(output), {recursive: true});
    writeFileSync(output, html);
    console.log(`Rendered ${chapters.length} documents to ${relative}`);
  }
}
