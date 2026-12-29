// Make the standard project self-contained without downloading npm packages.
const {copyFileSync, mkdirSync, writeFileSync} = require('node:fs');
const {join} = require('node:path');
const modules = join(process.argv[2], 'node_modules');
const core = join(modules, '@config-forge/runtime-reader-core');
const msgpack = join(modules, '@msgpack/msgpack');
for (const dir of [core, msgpack]) {
  mkdirSync(dir, {recursive:true});
  writeFileSync(join(dir, 'package.json'), JSON.stringify({type:'commonjs', main:'index.js'}));
}
writeFileSync(join(core, 'index.js'), 'module.exports = require("../../../dist/runtime_reader_core.js");\n');
copyFileSync(join(__dirname, 'msgpack.cjs'), join(msgpack, 'index.js'));
writeFileSync(join(msgpack, 'index.d.ts'), 'export function decode(bytes: Uint8Array): unknown;\n');
