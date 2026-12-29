import { existsSync, readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Marked } from 'marked';

const root = fileURLToPath(new URL('../../', import.meta.url));
const markdown = new Marked({ gfm: true });
const slug = text => text.toLowerCase().replace(/<[^>]*>/g, '')
  .replace(/[^\p{L}\p{N}\p{M}_\-\s]/gu, '').replace(/ /g, '-');
const files = ['README.md', 'README.zh-CN.md', 'AGENTS.md'];
function discover(directory) {
  for (const entry of readdirSync(path.join(root, directory), { withFileTypes: true })) {
    const name = `${directory}/${entry.name}`;
    if (entry.isDirectory()) discover(name);
    else if (entry.isFile() && entry.name.endsWith('.md')) files.push(name);
  }
}
discover('docs');
discover('skills/config-forge');
const cache = new Map();
function parse(file) {
  if (cache.has(file)) return cache.get(file);
  const tokens = markdown.lexer(readFileSync(file, 'utf8'));
  const anchors = new Set();
  const counts = new Map();
  const links = [];
  const sources = new Set();
  markdown.walkTokens(tokens, token => {
    if (token.type === 'codespan' && /^src\/[\w./-]+$/.test(token.text)) sources.add(token.text);
    if (token.type === 'heading') {
      const base = slug(token.text);
      const count = counts.get(base) ?? 0;
      counts.set(base, count + 1);
      anchors.add(`${base}${count ? `-${count}` : ''}`);
    }
    if (token.type === 'link' || token.type === 'image') links.push(token.href);
  });
  const result = { anchors, links, sources };
  cache.set(file, result);
  return result;
}
const htmlAnchors = new Map();
function containsAnchor(file, fragment) {
  if (!htmlAnchors.has(file)) {
    const ids = readFileSync(file, 'utf8').matchAll(/\sid="([^"]+)"/g);
    htmlAnchors.set(file, new Set(Array.from(ids, match => match[1])));
  }
  return htmlAnchors.get(file).has(decodeURIComponent(fragment));
}
const errors = [];
const index = path.join(root, 'docs/README.md');
const indexed = new Set();
let checked = 0;
for (const name of files) {
  const file = path.join(root, name);
  for (const source of name.startsWith('docs/Archive/') ? [] : parse(file).sources) {
    if (!existsSync(path.join(root, source))) errors.push(`${name}: missing source ${source}`);
  }
  for (const href of parse(file).links) {
    if (/^(?:[a-z]+:|\/\/)/i.test(href)) continue;
    checked++;
    const [relative, fragment] = href.split('#');
    const target = path.resolve(path.dirname(file), decodeURIComponent(relative || path.basename(file)));
    if (file === index || name === 'docs/Archive/README.md') indexed.add(target);
    if (!existsSync(target)) errors.push(`${name}: missing ${href}`);
    else if (fragment && target.endsWith('.html') && !containsAnchor(target, fragment)) {
      errors.push(`${name}: missing HTML anchor ${href}`);
    } else if (fragment && target.endsWith('.md') && !parse(target).anchors.has(decodeURIComponent(fragment))) {
      errors.push(`${name}: missing heading ${href}`);
    }
  }
}
for (const name of files) {
  if (name.startsWith('docs/') && !indexed.has(path.join(root, name)) && path.join(root, name) !== index) {
    errors.push(`docs/README.md: missing link to ${name}`);
  }
}
if (errors.length) throw new Error(errors.join('\n'));
console.log(`Checked ${checked} local links in ${files.length} Markdown documents including archives`);
