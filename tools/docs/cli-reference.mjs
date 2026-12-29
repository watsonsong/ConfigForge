import { readFileSync } from 'node:fs';
import { Marked } from 'marked';
import { swordCommand } from './game-cases.mjs';

const read = path => readFileSync(new URL('../../'+path, import.meta.url),'utf8').replaceAll('\r\n','\n');
const source = read('src/cli.rs');
const options = read('src/build/options.rs');
const max = options.match(/const MAX_JOBS: usize = (\d+)/)[1];
const cap = options.match(/available\.clamp\(1, (\d+)\)/)[1];

// Documentation builds do not need a compiled binary. docs:cli compares these
// clap field comments and the design table with the installed --help output.
const help = new Map();
for (const name of ['Cli','LoadOptions']) {
  const body = source.split('struct '+name+' {')[1].split('\n}')[0];
  const fields = /((?:    \/\/\/ [^\n]+\n)+)    #\[arg\(([^\]]*)\)\]\n    (\w+):/g;
  for (const [,docs,attrs,field] of body.matchAll(fields)) {
    const flag = '--'+(attrs.match(/long = "([^"]+)"/)?.[1] || field.replaceAll('_','-'));
    help.set(flag,docs.trimEnd().replace(/^    \/\/\/ /gm,'').replaceAll('\n',' '));
  }
}
const table = new Marked().lexer(read('docs/Design/06-export-cli.md'))
  .find(t=>t.type==='table' && t.rows.some(row=>row[0].text.includes('--all-targets')));
export const buildFlags = table.rows.map(([key,description])=>{
  const flag = key.text.match(/--[\w-]+/)[0];
  if (!help.has(flag)) throw Error('No clap help for '+flag);
  return {flag,usage:key.text,zh:description.text,en:help.get(flag)};
});
if (help.size!==buildFlags.length) throw Error('Update the CLI option table for the current build flags');

const notes = {
  '--project':'Run these examples beside `examples.json`. Paths inside the project resolve from the project directory.',
  '--restrict-imports':'Use this to reject imports outside the entry directory.',
  '--isolate-inputs':'This includes the import restrictions. Check the configured input roots before running it in CI.',
  '--target':'Targets run in command-line order. Choose this or `--all-targets`. Unknown and duplicate targets fail.',
  '--all-targets':'Omit `--target`. The build stops at the first failed target.',
  '--tag':'Tags affect visibility and source overrides for each selected target.',
  '--jobs':`Use 1–${max} workers. By default the CLI uses available parallelism capped at ${cap}.`,
  '--dry-run':'Check for path collisions before publishing. A failed preview can leave an earlier export on disk.',
  '--write-mode':'The default protects unmanaged files and checks for changed outputs. Direct mode skips stale-file cleanup. A dry run always skips artifact writes.',
  '--trace-tasks':'A trace can be written even during a dry run. Nested stage times overlap with their parents.',
  '--report':'Select one target and supply `--report-output`. A dry run skips the report.',
  '--report-output':'Requires `--report`. The format comes from that option, regardless of the file extension.',
  '--report-title':'Requires `--report` and `--report-output`.',
  '--diagnostic-format':'The default is `human`. Read JSON diagnostics from stderr, including success status. Use `--report` for a separate designer report.'
};

// These same argument lists run on the extracted sword fixture in check-cli.
const base = swordCommand.split(' ').slice(1);
export const examples = new Map([
  ['--all-targets',[...base.slice(0,2),'--all-targets','--dry-run']],
  ['--isolate-inputs',[...base,'--isolate-inputs','--dry-run']],
  ['--jobs',[...base,'--jobs','4','--dry-run']],
  ['--write-mode',[...base,'--write-mode','temp-commit']],
  ['--trace-tasks',[...base,'--serial','--dry-run','--trace-tasks','trace.json']],
  ['--report-output',[...base,'--report','html','--report-output','check.html','--report-title','Sword']],
  ['--diagnostic-format',[...base,'--diagnostic-format','json','--dry-run']]
]);

export function optionReference(en) {
  const intro = en ? 'Run from the examples root. Use a disposable copy for commands that write files.' :
    '以下命令在示例包根目录运行。写入文件的示例请在副本中执行。';
  const links = buildFlags.map(({flag})=>'[`'+flag+'`](#'+flag+')').join(' · ');
  return [en ? '### Build options' : '', intro, links, ...buildFlags.map(({flag,usage,zh,en:summary})=>{
    const text = en ? summary+' '+(notes[flag] || '') :
      zh+(flag==='--jobs' ? ' 默认按可用并行度分配，最多 '+cap+' 个线程。' : '');
    const args = examples.get(flag);
    return '### '+flag+'\n\n'+usage+'　'+text.trim()+
      (args ? '\n\n```sh\nconfig-forge '+args.join(' ')+'\n```' : '');
  })].filter(Boolean).join('\n\n');
}

export function expandOptions(body) {
  if (!body.includes(table.raw.trim())) throw Error('Missing CLI build option table');
  return body.replace(table.raw.trim(),()=>optionReference(false));
}
