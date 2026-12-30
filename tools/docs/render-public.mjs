import { ci, repo } from './downloads.mjs';
import { site, card } from './sharing.mjs';
import { createRequire } from 'node:module';
import { Resvg, initWasm } from '@resvg/resvg-wasm';
import { navigateWiki } from './wiki.mjs';
import { offlineChapters } from './reading.mjs';
import { execFileSync } from 'node:child_process';
import { chaptersSite } from './chapters.mjs';
import { statSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { Marked } from 'marked';
import { chapters, tutorials } from './manual.mjs';

if (process.argv.includes('--public')) {
  const resolve = createRequire(import.meta.url).resolve;
  await initWasm(readFileSync(resolve('@resvg/resvg-wasm/index_bg.wasm')));
}

const wiki = 'https://github.com/watsonsong/ConfigForge/wiki/';
const catalog = [...chapters, ...tutorials];

export function sourceUrl(root, resolved, fragment, version) {
  const file = path.relative(root,resolved).split(path.sep).join('/');
  if (!/^(tests|src|runtime|docs\/(Implementation|Tech))\//.test(file)) return;
  const kind = statSync(resolved).isDirectory() ? 'tree' : 'blob';
  return 'https://github.com/watsonsong/ConfigForge/' + kind + '/' + (version ? 'v'+version : 'main') +
    '/' + file.split('/').map(encodeURIComponent).join('/') + (fragment ? '#' + fragment : '');
}

export function renderPublic({root, labData, sources, html, anchorSet, slug}) {
  const md = new Marked({ gfm: true });
  const version = process.env.DOCS_VERSION;
  if (version && !/^\d+\.\d+\.\d+$/.test(version)) throw Error('Invalid DOCS_VERSION');
  const build = version || process.env.CONFIG_FORGE_VERSION;
  const label = build ? 'ConfigForge ' + build : '开发版 · 本地预览';
  const python = process.env.PYTHON || (process.platform === 'win32' ? 'python' : 'python3');
  const release = version ? repo + '/releases/tag/v' + version :
    process.env.GITHUB_RUN_ID ? repo + '/actions/runs/' + process.env.GITHUB_RUN_ID : ci;
  const pin = text => text.replaceAll(repo + '/releases/latest', release)
    .replaceAll(repo + '/tree/main/', repo + '/tree/' + (version ? 'v' + version : 'main') + '/')
    .replaceAll(repo + '/blob/main/', repo + '/blob/' + (version ? 'v' + version : 'main') + '/');
  const design = path.join(root, 'docs/Design');
  const files = new Map();
  const pages = new Map();
  for (const [name, id, page] of catalog) {
    if (!anchorSet.has(id) || files.has(path.resolve(design, name)) || pages.has(page))
      throw Error('Invalid manual entry: ' + name);
    const source = sources.get(name);
    const headings = new Set();
    md.walkTokens(md.lexer(source), token => {
      if (token.type === 'heading') headings.add(slug(token.text));
    });
    const entry = {name, page, source, headings, id};
    files.set(path.resolve(design, name), entry);
    pages.set(page, entry);
  }

  function rewrite(entry) {
    let result = entry.source;
    md.walkTokens(md.lexer(entry.source), token => {
      if (!['link', 'image'].includes(token.type) || /^https?:/.test(token.href)) return;
      const [file, fragment] = decodeURIComponent(token.href).split('#');
      const resolved = path.resolve(design, path.dirname(entry.name), file || path.basename(entry.name));
      const target = files.get(resolved);
      let url;
      if (target && (!fragment || target.headings.has(fragment)))
        url = wiki + target.page + (fragment ? '#' + fragment : '');
      else if (resolved.endsWith('/html/index.html') && anchorSet.has(fragment))
        url = site + '#' + fragment;
      else url = sourceUrl(root,resolved,fragment,version);
      result = result.replaceAll(token.raw, () => url ? token.raw.replace('](' + token.href, '](' + url) : token.text);
    });
    return result.replace(/<!-- lesson ([\w-]+) -->/g, (_, lesson) => {
      if (!anchorSet.has('lab-' + lesson)) throw Error('Unknown lab ' + lesson);
      return '\n[动手实验](' + site + '#lab-' + lesson + ')\n';
    }).trim() + '\n\n[在互动手册中打开本章](' + site + '#' + entry.id + ')\n';
  }

  const output = new Map();
  for (const entry of pages.values()) output.set(entry.page, rewrite(entry));
  const records = new Map();
  const standalone = chaptersSite({records,pages, labData, site, wiki, rewrite, label, slug, anchorSet, output});
  html = offlineChapters(catalog,records,site,html,sources);
  navigateWiki({output,records,wiki,site,slug,label});
  const brand = 'https://raw.githubusercontent.com/watsonsong/ConfigForge/' + (version ? 'v' + version : 'main') + '/docs/brand/';
  for (const name of ['Home','Home-en'])
    output.set(name,output.get(name).replace('# ConfigForge', '# <img src="' + brand + 'configforge-icon.svg" width="44" alt=""> ConfigForge'));
  standalone.set('configforge-icon.svg', readFileSync(path.join(root, 'docs/brand/configforge-icon.svg')));
  const out = process.env.DOCS_OUTPUT || path.join(root, 'target/public-docs');
  const wikiTokens = new Map([...output].map(([page,body])=>[page,md.lexer(body)]));
  const fragments = new Map();
  for (const [page,tokens] of wikiTokens) {
    const ids = new Set();
    md.walkTokens(tokens, token => {
      if (token.type!=='heading') return;
      const base = slug(token.text);
      let id = base, index = 0;
      while (ids.has(id)) id = base+'-'+(++index);
      ids.add(id);
    });
    fragments.set(page,ids);
  }
  for (const [page, tokens] of wikiTokens) {
    md.walkTokens(tokens, ({type, href}) => {
      if (type !== 'link' && type !== 'image') return;
      const [base, hash] = decodeURIComponent(href).split('#');
      const ids = fragments.get(base.slice(wiki.length));
      if (!/^https?:/.test(base) || (base.startsWith(wiki) && (!ids || hash && !ids.has(hash)))
          || (base === site && hash && !anchorSet.has(hash))) throw Error(page + ': broken link ' + href);
    });
  }
  // The checked-in manual also works before the first release. Preserve
  // download intent so the packager can pin a specific run or release.
  for (const [type,url] of [['examples',site+'game-systems.zip'],['release',repo+'/releases/latest']])
    html = html.replaceAll('href="'+url+'"','href="'+ci+'" data-download="'+type+'"');
  const bytes = build ? execFileSync(python, [path.join(root, 'tools/distribution/edition.py'), build],
    {input: html, maxBuffer: 16 * 1024 * 1024}) : Buffer.from(html);
  if (process.env.DOCS_RELEASE_HTML && !bytes.equals(readFileSync(process.env.DOCS_RELEASE_HTML)))
    throw Error('Published docs.zip differs from tagged manual');
  if (process.argv.includes('--public')) {
    for (const dir of ['wiki', 'pages']) mkdirSync(path.join(out, dir), {recursive: true});
    for (const [page, body] of output) {
      const examples = version ? repo + '/releases/download/v' + version + '/config-forge-' + version + '-examples.zip' : release;
      writeFileSync(path.join(out, 'wiki', page + '.md'), '<!-- Generated by ConfigForge -->\n' +
        pin(body).replaceAll(site + 'game-systems.zip', examples));
    }
    const banner = readFileSync(path.join(root,'docs/brand/configforge-banner.svg'));
    standalone.set(card,new Resvg(banner).render().asPng());
    for (const [file, body] of standalone) {
      const target = path.join(out, 'pages', file);
      mkdirSync(path.dirname(target), {recursive:true});
      writeFileSync(target, file.endsWith('.html') ? pin(body) : body);
    }
    writeFileSync(path.join(out, 'pages/index.html'), bytes);
    execFileSync(python,
      [path.join(root, 'tools/distribution/case_bundle.py'), path.join(out, 'pages/game-systems.zip')]);
  }
  console.log('Validated public manual and ' + output.size + ' Wiki files');
  return html;
}
