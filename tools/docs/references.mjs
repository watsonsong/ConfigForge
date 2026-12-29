import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const project = fileURLToPath(new URL('../../tests/fixtures/standard_project/', import.meta.url));
export function references(binary) {
  const items = ['materials','weapons','armors'].flatMap(name =>
    readFileSync(path.join(project, 'data', name + '.csv'), 'utf8').trim()
      .split(/\r?\n/).slice(2).map(row => row.split(',')[0]));
  return Object.fromEntries(items.map(id => {
    const result = JSON.parse(execFileSync(binary, ['refs','--project','ConfigForge.toml','--target','client',
      '--table','items','--key',id,'--diagnostic-format','json'], {cwd:project, encoding:'utf8'}));
    const rows = result.references.map(({record_key:key,location:r}) => ({
      table:r.table, key, field:r.field, file:r.source_path, row:r.source_row_number
    }));
    return [id, rows.sort((a,b) => JSON.stringify(a).localeCompare(JSON.stringify(b),'en'))];
  }));
}
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const binary = path.resolve(process.argv[2] || 'target/debug/config-forge');
  writeFileSync(new URL('references.json', import.meta.url), JSON.stringify(references(binary),null,2)+'\n');
}
