// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs');
const path = require('node:path');

const result = require('esbuild').buildSync({
  entryPoints: ['extension.cjs'],
  bundle: true,
  platform: 'node',
  target: 'node18',
  external: ['vscode'],
  outfile: 'dist/extension.cjs',
  metafile: true
});

// Keep the notices of the packages actually bundled, including nested dependencies.
const roots = new Set();
for (const file of Object.keys(result.metafile.inputs)) {
  if (!file.startsWith('node_modules/')) continue;
  let dir = path.dirname(file);
  while (path.basename(path.dirname(dir)) !== 'node_modules') dir = path.dirname(dir);
  roots.add(dir);
}
const notices = [...roots].sort().map(dir => {
  const file = fs.readdirSync(dir).find(f => /^license(\.txt|\.md)?$/i.test(f));
  if (!file) throw Error('Missing license for ' + dir);
  return dir + '\n' + fs.readFileSync(path.join(dir, file), 'utf8');
});
fs.writeFileSync('dist/THIRD_PARTY_NOTICES.txt', notices.join('\n\n'));
