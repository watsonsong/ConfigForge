import { ruleRoutes } from './catalog.mjs';
import { commands } from './cli-commands.mjs';
import { swordCommand, swordRead, sourceFile } from './game-cases.mjs';
import { finder } from './search.mjs';
import hljs from 'highlight.js';
import { readFileSync } from 'node:fs';
import { highlightCfs, cfsStyle } from './cfs.mjs';

const asset = name => readFileSync(new URL(name,import.meta.url),'utf8').replaceAll('\r\n','\n');
export const readerStyle = cfsStyle + '\n' + asset('reader.css');
const glossary = asset('../../docs/glossary.md').split('\n').filter(line=>line.startsWith('| ')).flatMap(line=>{
  const [,cn,us,symbols] = line.split('|').map(cell=>cell.trim());
  if (cn==='中文名词' || !cn || !us || !symbols || !/[a-z]/i.test(us) || !/\p{Script=Han}/u.test(cn)) return [];
  return [[...new Set([cn,us,...Array.from(symbols.matchAll(/`([a-z_]+)`/ig),m=>m[1])]
    .map(term=>term.toLowerCase()).filter(term=>term.length>=2))]];
});
const commandFlags = Object.fromEntries(commands.map(({name,flags})=>[name,flags]));
const recipeIds = Object.fromEntries(ruleRoutes.flatMap(({name,key,anchor,local})=>[
  ['zh-CN/'+key.toLowerCase()+'/#'+anchor,name],['#'+local,name],
  ['en/validation-recipes/#'+name,name],['#en-validation-recipes-'+name,name]
]));
export const readerScript = asset('reader.js')
  .replace('/* recipeIds */{}', () => JSON.stringify(recipeIds))
  .replace('/* readers */{}', () => JSON.stringify(Object.fromEntries(
    Object.entries(JSON.parse(sourceFile('readers.json'))).filter(([,s])=>s.formats).map(([k,s])=>[k,s.formats]))))
  .replace('/* commandFlags */{}', () => JSON.stringify(commandFlags))
  .replace('/* swordCommands */[]', () => JSON.stringify([swordCommand,swordRead('lua'),swordRead('py')]).replaceAll('<','\\u003c'))
  .replace('/* finder */', () => finder.toString())
  .replace('/* glossary */[]', () => JSON.stringify(glossary).replaceAll('<','\\u003c'));
export const searchIndex = rows => finder(rows,glossary,commandFlags,recipeIds);
// Shell built-ins alone do not color project commands or their options.
hljs.registerLanguage('forge-shell', h => {
  const shell = h.getLanguage('bash');
  return {...shell,aliases:[],contains:[
    {scope:'title',match:/\b(?:config-forge|cargo|python3)\b/},
    {scope:'attr',match:/--[a-z][\w-]*/},
    ...shell.contains
  ]};
});
hljs.registerLanguage('csv', () => ({contains:[
  {scope:'string',begin:/"/,end:/"/,contains:[{match:/""/}]},
  {scope:'number',match:/(?:^|(?<=,))-?\d+(?:\.\d+)?(?=,|$)/},
  {scope:'punctuation',match:/,/}
]}));
hljs.registerLanguage('po', h => ({keywords:'msgid msgid_plural msgstr msgctxt',
  contains:[h.HASH_COMMENT_MODE,h.QUOTE_STRING_MODE]}));

export function renderCode({lang,text}) {
  if (lang === 'cfs') return highlightCfs(text);
  if (!lang || !hljs.getLanguage(lang) || !/^[\w+-]+$/.test(lang)) return false;
  const language = ['sh','bash'].includes(lang) ? 'forge-shell' : lang;
  const html = hljs.highlight(text,{language}).value;
  return '<pre class="syntax"><code class="language-' + lang + '">' + html + '</code></pre>\n';
}

// Build per-language section indexes from rendered content, without nav or scripts.
function plain(html) {
  const entities = {amp:'&',lt:'<',gt:'>',quot:'"',apos:"'",'#39':"'",'#x27':"'",nbsp:' '};
  return html.replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi,'')
    .replace(/<\/?(?:span|code|strong|em|a)\b[^>]*>/gi,'').replace(/<[^>]*>/g,' ')
    .replace(/&([\w#]+);/g,(raw,k)=>entities[k] ?? raw).replace(/\s+/g,' ').trim();
}
export function indexArticle(rows, path, title, html, game) {
  let start = 0, section = '', href = path;
  const add = end => {
    const text = plain(html.slice(start,end));
    if (section || text) rows.push([href,title,section,text,game]);
  };
  for (const m of html.matchAll(/<h[2-6] id="([^"]+)">([\s\S]*?)<\/h[2-6]>/g)) {
    add(m.index);
    href = path + '#' + m[1];
    section = plain(m[2]);
    start = m.index + m[0].length;
  }
  add(html.length);
}
