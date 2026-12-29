// Build-time rendering for the subset of TextMate rules used by ConfigForge.
import { readFileSync } from 'node:fs';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8').replaceAll('\r\n','\n');
export const cfsExample = read('../../tests/fixtures/editor_project/ConfigForge.cfs').trim();
export const cfsStyle = read('cfs.css');
const grammar = JSON.parse(read('../../editors/vscode/syntaxes/cfs.tmLanguage.json'));
const sticky = pattern => new RegExp(pattern, 'muy');
const rules = grammar.patterns.map(rule => {
  if (rule.match) return {...rule, token: sticky(rule.match)};
  if (rule.begin !== '"' || rule.end !== '"|$' || rule.patterns.length !== 1)
    throw Error('Unsupported CFS grammar rule ' + rule.name);
  return {...rule, token: sticky(rule.begin), escape: sticky(rule.patterns[0].match)};
});
const escape = s => s.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;');
const span = (name, html) => '<span class="cfs-' + name.split('.')[0] + '">' + html + '</span>';

export function highlightCfs(text) {
  let html = '';
  for (let i = 0; i < text.length;) {
    let match;
    const rule = rules.find(({token}) => {
      token.lastIndex = i;
      match = token.exec(text);
      return match;
    });
    if (!rule) {
      const ch = String.fromCodePoint(text.codePointAt(i));
      html += escape(ch);
      i += ch.length;
      continue;
    }
    if (!match[0]) throw Error('Empty CFS token');
    i += match[0].length;
    if (rule.escape) {
      let value = '"';
      while (i < text.length && text[i] !== '\n') {
        rule.escape.lastIndex = i;
        const escaped = rule.escape.exec(text);
        if (escaped) {
          value += span(rule.patterns[0].name, escape(escaped[0]));
          i += escaped[0].length;
        } else {
          const ch = text[i++];
          value += escape(ch);
          if (ch === '"') break;
        }
      }
      html += span(rule.name, value);
    } else if (rule.captures) {
      const [, kind, name] = match;
      html += span(rule.captures[1].name, escape(kind)) +
        escape(match[0].slice(kind.length, -name.length)) + span(rule.captures[2].name, escape(name));
    } else html += span(rule.name, escape(match[0]));
  }
  return '<pre class="cfs"><code class="language-cfs">' + html + '</code></pre>\n';
}
