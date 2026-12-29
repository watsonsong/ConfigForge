// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs/promises');
const path = require('node:path');
const { hostname } = require('node:os');
const vscode = require('vscode');
const { config, projects, inside } = require('./project.cjs');

// Only a machine-level user setting can opt a folder outside this window in.
function group(folder) {
  const open = (vscode.workspace.workspaceFolders || []).filter(f => f.uri.scheme === 'file');
  const paths = config(folder).inspect('assets.linkedWorkspaces')?.globalValue || [];
  const linked = Array.isArray(paths) ? [...new Set(paths.filter(p => typeof p === 'string' &&
    path.isAbsolute(p) && path.resolve(p) !== path.parse(p).root &&
    !path.resolve(p).split(path.sep).some(part => part.toLowerCase() === '.git')).map(p => path.resolve(p)))] : [];
  const shared = linked.length > 1 && linked.includes(folder.uri.fsPath);
  const folders = shared ? linked.map(p => open.find(f => f.uri.fsPath === p) ||
    { uri: vscode.Uri.file(p), name: path.basename(p), index: -1 }) :
    open.filter(f => !linked.includes(f.uri.fsPath) || linked.length < 2);
  folders.sort((a, b) => a.uri.fsPath.localeCompare(b.uri.fsPath));
  const ids = folders.map(f => f.uri.toString());
  return { folders, shared, key: ids.length === 1 ? ids[0] : JSON.stringify([shared, ids]) };
}

async function scope(group, api) {
  const roots = [], owners = new Map(), batches = [];
  for (const folder of group.folders) {
    const root = await fs.realpath(folder.uri.fsPath);
    if (group.shared && root !== folder.uri.fsPath) throw Error('Use canonical linked workspace paths: ' + root);
    if (roots.includes(root)) throw Error('Duplicate workspace folder: ' + root);
    roots.push(root);
    const entries = await projects(folder);
    for (const entry of entries) {
      if (owners.has(entry)) throw Error('Duplicate workspace entry: ' + entry);
      owners.set(entry, folder);
    }
    if (entries.length) batches.push({ folder, entries, root });
  }
  const entries = [...owners.keys()];
  function clean() {
    for (const folder of group.folders) api.clean(folder);
  }
  async function validate() {
    for (const [entry, folder] of owners) await api.validate(folder, entry);
  }
  async function reindex(previous) {
    const combined = { files: new Map(), inputs: new Set(), assetRoots: new Set() };
    for (const { folder, entries, root } of batches) {
      const index = await api.reindex(folder, entries, previous);
      if (index.incomplete) combined.incomplete = true;
      for (const input of index.inputs) {
        if (!inside(root, await fs.realpath(input))) throw Error('Input outside its project workspace: ' + input);
        combined.inputs.add(input);
      }
      for (const dir of index.assetRoots) combined.assetRoots.add(dir);
      for (const [id, cells] of index.files) {
        if (!combined.files.has(id)) combined.files.set(id, []);
        for (const cell of cells) combined.files.get(id).push(cell);
      }
    }
    return combined;
  }
  return { roots, root: roots.length === 1 ? roots[0] : roots, entries, clean, validate, reindex };
}

// Serialize stale-owner checks so concurrent recoveries cannot unlink a
// successor's lock. Unknown hosts, malformed locks and live PIDs stay busy.
async function reclaim(lock) {
  const guard = lock + '.reap';
  const token = await fs.open(guard, 'wx', 0o600).catch(e => { if (e.code !== 'EEXIST') throw e; });
  if (!token) return false;
  try {
    const stat = await fs.lstat(lock);
    if (!stat.isFile() || stat.size > 1024) return false;
    const { host, pid } = JSON.parse(await fs.readFile(lock, 'utf8'));
    if (host !== hostname() || !Number.isSafeInteger(pid) || pid <= 0) return false;
    try { process.kill(pid, 0); return false; }
    catch (error) { if (error.code !== 'ESRCH') return false; }
    const current = await fs.lstat(lock);
    if (current.dev !== stat.dev || current.ino !== stat.ino) return false;
    await fs.unlink(lock);
    return true;
  } catch (e) {
    return e.code === 'ENOENT';
  } finally {
    await token.close();
    await fs.unlink(guard);
  }
}

// Independent extension hosts share a snapshot. Hold the lock through the
// preview and validation so a second window cannot apply a stale plan.
async function exclusive(state, action) {
  if (!state.shared && !(state.folders?.length > 1 && state.file)) return action();
  await fs.mkdir(path.dirname(state.file), { recursive: true });
  const lock = state.file + '.lock';
  let handle;
  try {
    handle = await fs.open(lock, 'wx', 0o600);
  } catch (e) {
    if (e.code !== 'EEXIST') throw e;
    if (await reclaim(lock)) {
      handle = await fs.open(lock, 'wx', 0o600).catch(error => { if (error.code !== 'EEXIST') throw error; });
    }
    if (!handle) throw Object.assign(Error('Linked workspace check already active. Retry after closing other checks. Lock: ' + lock), { code: 'EBUSY' });
  }
  const identity = await handle.stat({ bigint: true });
  const owns = async () => {
    const current = await fs.lstat(lock, { bigint: true }).catch(e => { if (e.code !== 'ENOENT') throw e; });
    return current?.dev === identity.dev && current.ino === identity.ino;
  };
  state.assertLock = async () => {
    if (!await owns()) throw Error('Linked workspace lock changed. Check other windows before retrying.');
  };
  try {
    await handle.writeFile(JSON.stringify({ host: hostname(), pid: process.pid, started: new Date().toISOString() }));
    state.loaded = false;
    state.previous = undefined;
    return await action();
  } finally {
    delete state.assertLock;
    try { if (await owns()) await fs.unlink(lock); }
    finally { await handle.close(); }
  }
}

module.exports = { group, scope, exclusive };
