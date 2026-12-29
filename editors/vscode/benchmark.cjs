// SPDX-License-Identifier: Apache-2.0
// Use the production provider and CLI. Only the editor's value types and
// registration hooks are simulated. Run after npm ci with a release binary.
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { spawn } = require('node:child_process');
const rpc = require('vscode-jsonrpc/node');
const { planDataRename } = require('./data-plan.cjs');

class Position {
  constructor(line, character) { Object.assign(this, { line, character }); }
}
class Range {
  constructor(start, end, line, character) {
    if (typeof start === 'number') {
      this.start = new Position(start, end);
      this.end = new Position(line, character);
    } else Object.assign(this, { start, end });
  }
}
const host = {
  Range, Position,
  Location: class { constructor(uri, range) { Object.assign(this, { uri, range }); } },
  Uri: { file(fsPath) {
    const url = pathToFileURL(fsPath).href;
    return { scheme: 'file', fsPath, toString: () => url };
  } }
};

async function measure(count, run) {
  const samples = [];
  for (let i = 0; i < count; i++) {
    const start = performance.now();
    await run();
    samples.push(performance.now() - start);
  }
  samples.sort((a, b) => a - b);
  const percentile = p => +samples[Math.ceil(count * p) - 1].toFixed(4);
  return { count, p50: percentile(.5), p95: percentile(.95), max: percentile(1) };
}

async function benchmark(root, binary, rows) {
  const schema = 'project { name = "Bench"; input = "."; }\n' +
    'enum Mode { Ready, Busy }\n' +
    'collection items { source csv("items.csv"); id: uint32; mode: Mode; primary unique index pk(id); }\n' +
    'collection uses { source csv("uses.csv"); id: uint32; item_id: uint32 @ref(items); primary unique index pk(id); }\n';
  await fs.writeFile(path.join(root, 'ConfigForge.cfs'), schema);
  const csv = async (name, field, value) => fs.writeFile(path.join(root, name + '.csv'),
    'id,' + field + '\n,\n' + Array.from({ length: rows }, (_, i) => (i+1) + ',' + value(i+1) + '\n').join(''));
  await csv('items', 'mode', i => i % 2 ? 'Ready' : 'Busy');
  await csv('uses', 'item_id', i => rows + 1 - i);

  const folder = { uri: host.Uri.file(root) };
  const settings = { get: (key, fallback) => key === 'languageServer.path' ? binary : fallback };
  const source = await fs.readFile(path.join(__dirname, 'project.cjs'), 'utf8');
  const mod = {};
  const vscode = { ...host, workspace: { getConfiguration: () => settings } };
  require('node:vm').compileFunction(source, ['module', 'require'])(mod, name => name === 'vscode' ? vscode : require(name));
  let calls = 0;
  const { api } = await require('./test-provider.cjs').install([folder], {
    ...mod.exports, invoke: (...args) => { calls++; return mod.exports.invoke(...args); }
  }, host);
  const ms = {};
  let index;
  ms.coldBurst = await measure(1, async () => {
    const burst = await Promise.all(Array.from({ length: 20 }, () => api.load(folder)));
    index = burst[0];
    assert(index && !index.incomplete && burst.every(item => item === index));
  });
  assert.equal(calls, 1);
  ms.cached = await measure(100, async () => assert.equal(await api.load(folder), index));
  assert.equal(calls, 1);
  ms.refresh = await measure(3, async () => {
    index = await api.refresh(folder);
    assert(index && !index.incomplete);
  });
  assert.equal(calls, 4);
  const keys = [...index.files.values()].flat().filter(c => c.table === 'uses' && c.field === 'item_id' && c.groups?.size);
  assert.equal(keys.length, rows);
  const selected = keys.find(c => c.value === String(rows));
  assert(selected);
  const child = spawn(binary, ['lsp', '--stdio'], { cwd: root, stdio: ['pipe', 'pipe', 'inherit'] });
  const timer = setTimeout(() => child.kill(), 60000);
  const client = rpc.createMessageConnection(new rpc.StreamMessageReader(child.stdout), new rpc.StreamMessageWriter(child.stdin));
  const done = new Promise(resolve => child.once('close', code => {
    clearTimeout(timer);
    client.dispose();
    resolve(code);
  }));
  client.listen();
  const request = (method, params) => client.sendRequest(method, params);
  try {
    await request('initialize', { capabilities: {} });
    await client.sendNotification('initialized', {});
    const rename = async () => {
      const plan = await planDataRename(index, [selected], request);
      assert.equal(plan.cells.length, 2);
      await plan.validate(String(rows + 1));
    };
    await rename();
    ms.renameAndValidate = await measure(30, rename);
    await request('shutdown', null);
    await client.sendNotification('exit');
  } finally {
    client.dispose();
    child.stdin.end();
    await done;
  }
  assert.equal(child.exitCode, 0, 'language server did not exit cleanly');
  console.log(JSON.stringify({ platform: process.platform, arch: process.arch, node: process.version,
    rowsPerTable: rows, indexCalls: calls, stdioServers: 1, nodePeakMiB: Math.ceil(process.resourceUsage().maxRSS / 1024), ms }, null, 2));
}

async function main() {
  const binary = await fs.realpath(process.argv[2]);
  const rows = Number(process.argv[3] ?? 10000);
  assert(Number.isSafeInteger(rows) && rows >= 2);
  const root = await fs.mkdtemp(path.join(process.env.AGENT_WORK || require('node:os').tmpdir(), 'cfs-bench-'));
  try { await benchmark(await fs.realpath(root), binary, rows); }
  finally { await fs.rm(root, { recursive: true, force: true }); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
