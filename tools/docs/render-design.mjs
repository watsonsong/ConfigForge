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
const manual = '../Manual/README.md';
const first = '../Manual/first-project.md';
const editing = '../Manual/editing.md';
const runtime = '../Manual/runtime-integration.md';
const editions = [
  { user: false, chapters: files, output: 'Design/html/index.html' },
  { user: true, chapters: [manual, first, editing, '03-configuration.md',
      '09-builtin-validators.md', '10-designer-validation-report.md',
      '11-schema-doc-generator.md', runtime, '04a-index.md', cookbook, operations, '06-export-cli.md'],
    output: 'Manual/html/index.html' },
];
const editionPaths = new Set(editions.map(edition => path.join(root, 'docs', edition.output)));
for (const edition of editions) render(edition);

function render({ user, chapters, output: relative }) {
  const ids = new Map(chapters.map(name => [name, name === manual ? 'design-0'
    : name === first ? 'first-project' : name === editing ? 'editing'
    : name === runtime ? 'runtime' : chapterIds.get(name)]));
  const sections = [];
  const navigation = [];

  for (const name of chapters) {
    let source = readFileSync(path.join(design, name), 'utf8').replaceAll('\r\n', '\n');
    if (user && name === '03-configuration.md') {
      if (!source.includes('## 文档导航')) throw Error('Missing configuration reference boundary');
      source = source.split('## 文档导航')[0].replace(/^# .*/, '# TOML、YAML 与 CFS 导入和语法');
    }
    if (user && name === '06-export-cli.md') {
      const start = source.indexOf('## 6.6 CLI');
      const end = source.indexOf('## 6.10 CLI');
      if (start < 0 || end <= start) throw Error('Missing CLI reference boundary');
      source = '# CLI 命令参考\n\n' + source.slice(start, end);
    }
    if (user) {
      source = source.replaceAll('cargo run -- --project tests/fixtures/standard_project/', 'config-forge --project standard/')
        .replaceAll(/cargo run -- (refs|doctor) --project tests\/fixtures\/standard_project\//g, 'config-forge $1 --project standard/')
        .replaceAll('在仓库根目录', '在示例包根目录')
        .replaceAll('在仓库根运行', '在示例包根目录运行')
        .replaceAll('cargo doctor --project tests/fixtures/standard_project/', 'config-forge doctor --project standard/')
        .replaceAll('cargo doctor --project', 'config-forge doctor --project');
    }
    const id = ids.get(name);
    const title = source.match(/^# (.+)$/m)[1];
    const counts = new Map();
    const markdown = new Marked({ gfm: true });
    markdown.use({ renderer: {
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
            target = `${path.relative(path.join(design, 'html'), resolved).split(path.sep).join('/')}${fragment ? `#${fragment}` : ''}`;
          }
        }
        return `<a href="${escape(target)}"${title ? ` title="${escape(title)}"` : ''}>${this.parser.parseInline(tokens)}</a>`;
      }
    } });
    navigation.push(`<a href="#${id}">${escape(title)}</a>`);
    const origin = user ? '' : `<p class="source"><a href="../${name}">Markdown 源文档：${name}</a></p>`;
    sections.push(`<article id="${id}">${origin}${markdown.parse(source)}</article>`);
  }

  const asset = file => readFileSync(new URL(file, import.meta.url), 'utf8').replaceAll('\r\n', '\n');

  // Keep the teaching sequence and explanations in the guide. Only the simulation is HTML.
  const guide = path.join(root, 'docs/Manual/tutorial');
  const tour = new Marked({ gfm: true });
  tour.use({ renderer: {
    link({ href, tokens }) {
      const [file, fragment] = href.split('#');
      const resolved = path.resolve(guide, file);
      const designId = ids.get(path.relative(design, resolved));
      let target = path.relative(path.join(design, 'html'), resolved).split(path.sep).join('/');
      if (designId) target = '#' + designId + (fragment ? '-' + decodeURIComponent(fragment) : '');
      if (editionPaths.has(resolved) && fragment) target = '';
      return `<a href="${escape(target + (!designId && fragment ? '#' + fragment : ''))}">${this.parser.parseInline(tokens)}</a>`;
    }
  } });
  const lessons = [];
  const principles = [];
  const blocks = ['README.md', 'indexes.md'].flatMap(file =>
    readFileSync(path.join(guide, file), 'utf8').split(/^## /m).slice(1));
  for (const block of blocks) {
    const [title, tag, lead, list, note, links, extra] = tour.lexer('## ' + block).filter(t => t.type !== 'space');
    const lesson = tag?.raw.trim().match(/^<!-- lesson ([a-z][a-z0-9-]*) -->$/)?.[1];
    if (!lesson || lead?.type !== 'paragraph' || list?.type !== 'list' || note?.type !== 'blockquote'
        || links?.type !== 'paragraph' || extra) throw new Error('Unexpected lesson structure: ' + title.text);
    if (!list.ordered || ![3, 4].includes(list.items.length) || list.items.some(i => i.task))
      throw new Error('Each lab needs three or four ordered steps: ' + title.text);
    lessons.push(`<div id="lab-${lesson}" class="lesson" hidden><h1>${escape(title.text)}</h1>${tour.parser([lead, list])}</div>`);
    principles.push(`<div class="insight" data-for="lab-${lesson}" hidden>${tour.parser([note, links])}</div>`);
  }
  const template = asset('tutorial.html');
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
  const labData = {
    items: ['materials', 'weapons', 'armors'].flatMap(name => records(name, 'id name rarity_id price')),
    levels: records('class_levels', 'class_id level min_exp'),
    drops: records('loot_pools', 'pool_id entry_id item_id weight min_player_level max_player_level reward_group'),
    quests: records('quests', 'quest_id title prerequisite_quest_ids required_tags')
  };

  let html = `<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ConfigForge · 互动教程与设计手册</title>
<style>
${asset('design.css')}</style>
</head>
<body>
${tutorial}
<div class="layout">
<nav aria-label="设计文档目录">
  <input type="search" id="filterTitles" aria-label="检索章节目录" placeholder="搜索章、小节标题" hidden>
  <div id="contents">${navigation.join('\n')}</div>
  <p id="empty" hidden>未找到匹配章节</p>
</nav>
<main>${sections.join('\n')}</main>
</div>
<script>
const labData = ${JSON.stringify(labData).replaceAll('<', '\\u003c')};
${asset('index-labs.js')}
${asset('design.js')}</script>
</body>
</html>
`;

  if (user) {
    html = html.replaceAll('设计手册', '用户手册').replace('设计文档目录', '用户手册目录')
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
  if (anchorSet.size !== anchors.length) throw new Error('Duplicate HTML anchors');
  for (const [, anchor] of html.matchAll(/href="#([^"]+)"/g)) {
    if (!anchorSet.has(anchor)) throw new Error(`Broken HTML anchor: ${anchor}`);
  }
  const output = path.join(root, 'docs', relative);
  if (process.argv.includes('--check')) {
    if (readFileSync(output, 'utf8').replaceAll('\r\n', '\n') !== html) {
      throw new Error('HTML is stale; run npm run docs:build --prefix tools/docs');
    }
    console.log(`${relative} is current: ${chapters.length} documents, ${anchors.length} anchors`);
  } else {
    mkdirSync(path.dirname(output), {recursive: true});
    writeFileSync(output, html);
    console.log(`Rendered ${chapters.length} documents to ${relative}`);
  }
}
