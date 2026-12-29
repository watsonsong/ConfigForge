// SPDX-License-Identifier: Apache-2.0
const { transact } = require('./asset-transaction.cjs');
const fs = require('node:fs/promises');
const path = require('node:path');
const assert = require('node:assert/strict');
const assets = require('./asset-rename.cjs');

// Exercise the real navigation provider with deterministic CLI snapshots.
// Count calls instead of comparing wall times on machines with different I/O.
async function navigation(root) {
  const folders = ['a', 'b'].map(name => {
    const fsPath = path.join(root, name);
    return { uri: { scheme: 'file', fsPath, toString: () => fsPath } };
  });
  const [a, b] = folders;
  for (const folder of folders) await fs.mkdir(folder.uri.fsPath);
  const uri = { scheme: 'file', fsPath: path.join(a.uri.fsPath, 'ConfigForge.cfs') };
  const noop = () => {};
  let api, changed, edit, count = 0;
  const watcher = { onDidChange: fn => { changed = fn; }, onDidCreate: noop, onDidDelete: noop };
  const vscode = {
    EventEmitter: class { fire() {} },
    workspace: { isTrusted: true, textDocuments: [], workspaceFolders: folders,
      getWorkspaceFolder: () => a, createFileSystemWatcher: () => watcher,
      onDidChangeWorkspaceFolders: noop, onDidChangeConfiguration: noop,
      onDidChangeTextDocument: fn => { edit = fn; }, onDidCloseTextDocument: noop, registerTextDocumentContentProvider: noop },
    commands: { registerCommand: noop },
    languages: { registerDefinitionProvider: noop, registerReferenceProvider: noop, registerCompletionItemProvider: noop }
  };
  const project = {
    inputs: /\.cfs$/,
    config: () => ({ get: (_, fallback) => fallback }),
    projects: async folder => [path.join(folder.uri.fsPath, 'ConfigForge.cfs')],
    invoke: async (_, entry) => {
      count++;
      return { schemaFiles: [entry], literals: [], declarations: [], views: [] };
    }
  };
  const mocks = { vscode,
    './project.cjs': { ...project, projects: f => project.projects(f), invoke: (...args) => project.invoke(...args) },
    './cell-help.cjs': { install: noop },
    './data-rename.cjs': { install: (_, methods) => { api = methods; } } };
  const source = await fs.readFile(path.join(__dirname, 'navigation.cjs'), 'utf8');
  const provider = {};
  require('node:vm').compileFunction(source, ['exports', 'require'])(provider, name => mocks[name] || require(name));
  provider.install({ subscriptions: [] }, watcher);
  const many = folder => Promise.all(Array.from({ length: 20 }, () => api.load(folder)));
  const first = await many(a);
  assert(first[0] && first.every(value => value === first[0]));
  assert.equal(count, 1);
  const fileName = path.join(a.uri.fsPath, 'data.csv');
  edit({ document: { uri: { scheme: 'file', fsPath: fileName }, fileName }, contentChanges: [{}] });
  assert.notEqual((await many(a))[0], first[0]);
  assert.equal(count, 1);
  await many(b);
  assert.equal(count, 2);
  changed(uri);
  await many(b);
  const unrelated = count - 2;
  assert.equal(unrelated, 0);
  await many(a);
  assert.equal(count, 3 + unrelated);
  await api.refresh(a);
  assert.equal(count, 4 + unrelated);
  console.log('CLI index calls: cold burst=1, unrelated change=' + unrelated + ', changed root=1, explicit refresh=1');

  // Two entries in one folder, with just one importing another root's schema.
  const other = path.join(a.uri.fsPath, 'Other.cfs');
  const shared = path.join(b.uri.fsPath, 'Types.cfs');
  project.projects = async folder => folder === a ? [uri.fsPath, other] : [shared];
  const requests = [];
  project.invoke = async (_, entry) => {
    requests.push(entry);
    return { schemaFiles: entry === other ? [entry, shared] : [entry], literals: [], declarations: [], views: [] };
  };
  await api.refresh(a);
  await api.refresh(b);
  requests.length = 0;
  changed({ fsPath: shared });
  await many(a);
  await many(b);
  assert.deepEqual(requests, [other, shared]);

  // Simulate a slow CLI which ignores cancellation. Its response cannot
  // replace the next generation or escape to the caller after invalidation.
  const invoke = project.invoke;
  let release, started;
  const pending = new Promise(resolve => { started = resolve; });
  project.invoke = async (folder, entry, signal) => {
    started(signal);
    await new Promise(resolve => { release = resolve; });
    return invoke(folder, entry);
  };
  const stale = api.refresh(a);
  const timeout = setTimeout(() => assert.fail('Index did not start'), 5000);
  const signal = await pending;
  clearTimeout(timeout);
  changed({ fsPath: path.join(a.uri.fsPath, 'build.log') });
  assert(!signal.aborted);
  changed(uri);
  assert(signal.aborted);
  project.invoke = invoke;
  const fresh = await api.load(a);
  release();
  assert.equal(await stale, undefined);
  assert(fresh && fresh === await api.load(a));
}

async function rollback(root) {
  const file = path.join(root, 'data.xlsx');
  const from = path.join(root, 'icon.meta'), to = from + '.new';
  const before = Buffer.from([80, 75, 0, 255]), after = Buffer.from('changed');
  await fs.writeFile(file, before);
  await fs.writeFile(from, 'identity');
  const moves = [{ from, to, original: await assets.stamp(from) }];
  const files = [{ file, before, after, mode: 0o600 }];
  await assert.rejects(transact({ files, moves: [...moves, { native: true, from: 'already moved' }],
    async verify() { return 'verified'; },
    async publish(result, confirm) {
      assert.equal(result, 'verified');
      await confirm();
      assert.deepEqual(await fs.readFile(file), after);
      assert.equal(await fs.readFile(to, 'utf8'), 'identity');
      throw Error('checkpoint failed');
    }
  }), /checkpoint failed/);
  assert.deepEqual(await fs.readFile(file), before);
  assert.equal(await fs.readFile(from, 'utf8'), 'identity');
  assert.deepEqual((await fs.readdir(root)).sort(), ['data.xlsx', 'icon.meta']);
  const native = { from: to, to: from, native: true, original: moves[0].original };
  await require('./asset-plan.cjs').checkNative([native]);
  await assert.rejects(transact({ files, moves, async verify() {
    await fs.writeFile(file, 'concurrent edit');
  }, async publish(_, confirm) { await confirm(); } }), /Concurrent edit.*Restore manually/);
  assert.equal(await fs.readFile(file, 'utf8'), 'concurrent edit');
  assert.deepEqual(await fs.readFile(files[0].backup), before);
  assert.equal(await fs.readFile(from, 'utf8'), 'identity');
}

async function replayRecovery(root) {
  const model = require('./history-model.cjs');
  const shared = require('./workspace-history.cjs');
  const session = require('./explorer-history.cjs').history();
  const file = path.join(root, 'replay.xlsx');
  const files = [{ file, before: Buffer.from([0, 1]), after: Buffer.from([255, 0, 2]) }];
  const index = { files: new Map(), inputs: new Set([file]) };
  const plan = { entries: [], moves: [] };
  const events = [{ oldUri: 'from', newUri: 'to' }];
  const key = require('./explorer-history.cjs').eventKey(events, true);
  const record = () => session.record(events, { index, root, plan }, files, index);
  const check = async () => {};
  await fs.writeFile(file, files[0].after);
  record();
  const undo = session.find(root, key);
  await assert.rejects(session.replay(undo, check, async () => {
    assert.deepEqual(await fs.readFile(file), files[0].before);
    return { ...index, incomplete: true };
  }), /Restored references/);
  assert.deepEqual(await fs.readFile(file), files[0].after);
  assert.equal(session.find(root, key).step, undo.step);
  // A workspace reset while awaiting the verifier must roll back the write
  // and must not recreate a cleared journal.
  await assert.rejects(session.replay(undo, check, async () => {
    session.clear(root);
    return index;
  }), /changed during replay/);
  assert.deepEqual(await fs.readFile(file), files[0].after);
  assert(!session.find(root, key));
  record();
  const corrupt = session.find(root, key);
  corrupt.step.data[0] ^= 1;
  await assert.rejects(session.replay(corrupt, check, async () => index), model.Damage);
  assert(!session.find(root, key));
  assert.deepEqual(await fs.readFile(file), files[0].after);

  const state = { file: path.join(root, 'group.json'), secret: require('node:crypto').randomBytes(32),
    policy: require('./history-store.cjs').defaults };
  let records;
  const publish = async next => { records = next; };
  await shared.commit(state, undefined, { index, plan, files }, index, publish);
  const replay = shared.select(records, 'undo');
  await assert.rejects(shared.commit(state, records, { replay }, index, async () => {
    throw Error('publish failed');
  }), /publish failed/);
  assert.equal(records.cursor, 1);
  await shared.commit(state, records, { replay }, index, publish);
  assert.equal(records.cursor, 0);
  await assert.rejects(shared.commit(state, records, { replay }, index, publish), /changed during replay/);
  const redo = shared.select(records, 'redo');
  const targets = [{ file, before: files[0].before }];
  await shared.restore(state, redo, targets);
  assert.deepEqual(targets[0].after, files[0].after);
  await shared.commit(state, records, { replay: redo }, index, publish);
  assert.equal(records.cursor, 1);
}

async function main() {
  const root = await fs.realpath(await fs.mkdtemp(path.join(process.env.AGENT_WORK || require('node:os').tmpdir(), 'cf-regression-')));
  try {
    await rollback(root);
    await replayRecovery(root);
    await navigation(root);
  } finally { await fs.rm(root, { recursive: true, force: true }); }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
