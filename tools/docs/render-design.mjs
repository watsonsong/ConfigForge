import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Marked } from 'marked';

const root = fileURLToPath(new URL('../../', import.meta.url));
const design = path.join(root, 'Documentation/Design');
const files = ['README.md', ...readdirSync(design).filter(name => name.endsWith('.md') && name !== 'README.md').sort()];
// Derive anchors from chapter numbers so adding 09a does not renumber 10 and later.
const ids = new Map(files.map(name => {
  if (name === 'README.md') return [name, 'design-0'];
  const chapter = /^(\d{2})([a-z]?)-/.exec(name);
  if (!chapter) throw new Error('Expected a numbered Design topic: ' + name);
  return [name, 'design-' + Number(chapter[1]) + chapter[2]];
}));
const escape = value => value.replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const slug = value => value.toLowerCase().replace(/<[^>]*>/g, '').replace(/[^\p{L}\p{N}\p{M}_\-\s]/gu, '').replace(/ /g, '-');
const sections = [];
const navigation = [];

for (const name of files) {
  const source = readFileSync(path.join(design, name), 'utf8').replaceAll('\r\n', '\n');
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
        const resolved = path.resolve(design, file || name);
        const designId = ids.get(path.basename(resolved));
        if (path.dirname(resolved) === design && designId) {
          target = `#${designId}${fragment ? `-${decodeURIComponent(fragment)}` : ''}`;
        } else {
          target = `${path.relative(path.join(design, 'html'), resolved).split(path.sep).join('/')}${fragment ? `#${fragment}` : ''}`;
        }
      }
      return `<a href="${escape(target)}"${title ? ` title="${escape(title)}"` : ''}>${this.parser.parseInline(tokens)}</a>`;
    }
  } });
  navigation.push(`<a href="#${id}">${escape(title)}</a>`);
  sections.push(`<article id="${id}"><p class="source"><a href="../${name}">Markdown 源文档：${name}</a></p>${markdown.parse(source)}</article>`);
}

const asset = file => readFileSync(new URL(file, import.meta.url), 'utf8').replaceAll('\r\n', '\n');

// Keep the teaching sequence and explanations in the guide. Only the simulation is HTML.
const guide = path.join(root, 'Documentation/Guides/tutorial');
const tour = new Marked({ gfm: true });
tour.use({ renderer: {
  link({ href, tokens }) {
    const [file, fragment] = href.split('#');
    const resolved = path.resolve(guide, file);
    const designId = ids.get(path.basename(resolved));
    let target = path.relative(path.join(design, 'html'), resolved).split(path.sep).join('/');
    if (path.dirname(resolved) === design && designId && !fragment) target = '#' + designId;
    if (target === 'index.html' && fragment) target = '';
    return `<a href="${escape(target + (fragment ? '#' + fragment : ''))}">${this.parser.parseInline(tokens)}</a>`;
  }
} });
const lessons = [];
const principles = [];
const guideText = readFileSync(path.join(guide, 'README.md'), 'utf8');
for (const block of guideText.split(/^## /m).slice(1)) {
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

const html = `<!doctype html>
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
${asset('design.js')}</script>
</body>
</html>
`;

const anchors = [...html.matchAll(/\bid="([^"]+)"/g)].map(match => match[1]);
const anchorSet = new Set(anchors);
if (anchorSet.size !== anchors.length) throw new Error('Duplicate HTML anchors');
for (const [, anchor] of html.matchAll(/href="#([^"]+)"/g)) {
  if (!anchorSet.has(anchor)) throw new Error(`Broken HTML anchor: ${anchor}`);
}
const output = path.join(design, 'html/index.html');
if (process.argv.includes('--check')) {
  if (readFileSync(output, 'utf8').replaceAll('\r\n', '\n') !== html) {
    throw new Error('Design HTML is stale; run npm run docs:build --prefix tools/docs');
  }
  console.log(`Design HTML is current: ${files.length} documents, ${anchors.length} anchors`);
} else {
  writeFileSync(output, html);
  console.log(`Rendered ${files.length} design documents to Documentation/Design/html/index.html`);
}
