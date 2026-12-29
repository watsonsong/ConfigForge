// SPDX-License-Identifier: Apache-2.0
const path = require('node:path');
const { createHash, randomUUID } = require('node:crypto');
const vscode = require('vscode');
const fs = require('node:fs/promises');
const workspaces = require('./asset-workspaces.cjs');
const { config, inside, inputs } = require('./project.cjs');
const { capture, detect, inspect } = require('./external-assets.cjs');

exports.install = (context, api) => {
  const states = new Map(), byFolder = new Map();
  let stopped = false;
  const enabled = folder => !stopped && vscode.workspace.isTrusted && folder.uri.scheme === 'file' &&
    config(folder).get('languageServer.enabled', true) && config(folder).get('assets.externalSync', 'prompt') !== 'never';

  function stateFor(folder) {
    if (byFolder.has(folder)) return byFolder.get(folder);
    const group = workspaces.group(folder);
    const key = 'externalAssets.v1.' + group.key;
    if (!states.has(key)) {
      const name = createHash('sha256').update(key).digest('hex') + '.json';
      const storage = group.shared ? context.globalStorageUri : context.storageUri;
      const file = storage && path.join(storage.fsPath, name);
      states.set(key, { file, ...group, generation: 0, writes: Promise.resolve() });
    }
    const state = states.get(key);
    for (const member of state.folders) byFolder.set(member, state);
    return state;
  }

  // Serialize replacement and invalidation across Explorer and watcher events.
  function store(state, snapshot) {
    let data = JSON.stringify(snapshot);
    if (snapshot?.volume && Buffer.byteLength(data) > 4 * 1024 * 1024) {
      delete snapshot.volume;
      data = JSON.stringify(snapshot);
    }
    if (data && Buffer.byteLength(data) > 4 * 1024 * 1024) throw Error('Asset snapshot exceeds 4 MiB.');
    state.previous = snapshot;
    state.loaded = true;
    if (!state.file) return;
    state.writes = state.writes.catch(() => {}).then(async () => {
      if (!data) return fs.rm(state.file, { force: true });
      await fs.mkdir(path.dirname(state.file), { recursive: true });
      const tmp = state.file + '.' + randomUUID();
      await fs.writeFile(tmp, data, { flag: 'wx', mode: 0o600 });
      try { await fs.rename(tmp, state.file); }
      finally { await fs.rm(tmp, { force: true }); }
    });
    return state.writes;
  }

  async function scan(folder, state, manual) {
    if (!enabled(folder)) return;
    state.retries = 0;
    const generation = state.generation;
    const valid = () => !state.obsolete && generation === state.generation && state.folders.every(enabled);
    if (!valid()) {
      if (manual) vscode.window.showWarningMessage('Enable external checks for all participating folders.');
      return false;
    }
    const scope = await workspaces.scope(state, api);
    const { root, entries } = scope;
    if (!entries.length) {
      if (manual) vscode.window.showWarningMessage('No ConfigForge project found in ' + folder.name);
      return false;
    }
    if (!valid()) return;
    if (!state.loaded && state.file) {
      const saved = await fs.readFile(state.file, 'utf8').catch(e => {
        if (e.code !== 'ENOENT') throw e;
      });
      if (!valid()) return;
      if (saved) state.previous = JSON.parse(saved);
      state.loaded = true;
    }
    const previous = state.previous;
    const sameRoots = JSON.stringify(previous?.root) === JSON.stringify(root);
    const sameProject = sameRoots && JSON.stringify(entries) === JSON.stringify(previous.entries);
    if (sameRoots && state.shared && !sameProject && previous.entries.some(entry => !entries.includes(entry))) {
      throw Error('A linked project is missing. Restore its entry or review linked workspace settings.');
    }
    let index, revision;
    if (sameProject && !state.rebase) {
      revision = await api.fingerprint(root, previous).catch(() => undefined);
      if (revision === previous.revision) {
        const { pairs, changed } = await detect(previous);
        if (!changed && !manual && (previous.volume || !previous.items.length || state.checked)) {
          state.skipped = undefined;
          state.warning = undefined;
          return;
        }
        if (!valid()) return;
        if (pairs.size) {
          if (!manual && state.skipped === JSON.stringify([...pairs])) return;
          scope.clean();
          index = await scope.reindex(new Map(previous.bindings));
          if (index.incomplete || revision !== await api.fingerprint(root, index)) throw Error('Inputs changed. Retry the external check.');
          const plan = await api.planBatch(index, pairs, true);
          if (!plan) throw Error('Could not match the external paths to indexed references.');
          await inspect(previous, plan, pairs);
          if (!valid()) return;
          if (api.busy()) return schedule(folder);
          const recheck = async () => {
            const current = (await detect(previous)).pairs;
            if (current.size !== pairs.size || [...pairs].some(([from, to]) => current.get(from) !== to)) {
              throw Error('External destinations changed during preview.');
            }
          };
          api.lock(true);
          try {
            index = await api.after(folder, { root, index, plan, revision, valid, scope, recheck });
            if (!index) {
              state.skipped = JSON.stringify([...pairs]);
              return;
            }
          } catch (error) {
            throw Error('External move remains in place. ' + error.message);
          } finally {
            api.lock(false);
            api.reset();
          }
        }
      }
    }
    if (!valid()) return;
    scope.clean();
    if (!index) {
      index = await scope.reindex();
      state.roots = [...index.assetRoots];
      if (!index.assetRoots.size) {
        if (previous) await store(state, undefined);
        if (manual) vscode.window.showWarningMessage('No configured asset roots in this project.');
        return false;
      }
      revision = await api.fingerprint(root, index);
      await scope.validate();
      if (revision !== await api.fingerprint(root, index)) return schedule(folder);
    }
    if (index.incomplete) throw Error('Incomplete project index.');
    revision = await api.fingerprint(root, index);
    const next = await capture(root, index, revision);
    if (!valid()) return;
    if (api.busy()) return schedule(folder);
    if (revision !== await api.fingerprint(root, index)) return schedule(folder);
    next.entries = entries;
    next.inputs = [...index.inputs];
    state.roots = next.roots;
    state.rebase = false;
    state.skipped = undefined;
    state.warning = undefined;
    await store(state, next);
    state.checked = true;
    if (manual && next.items.length && !next.volume) {
      vscode.window.showWarningMessage('Only same-volume moves can be checked. Review asset permissions and snapshot limits.');
      return true;
    }
    if (manual) vscode.window.showInformationMessage('ConfigForge verified the external asset snapshot.');
    return true;
  }

  function run(folder, manual = false) {
    if (!enabled(folder)) {
      if (manual) vscode.window.showWarningMessage('Enable external asset checks and the language server in a trusted local workspace.');
      return false;
    }
    const state = stateFor(folder);
    clearTimeout(state.timer);
    if (state.task) return manual ? state.task.then(() => !state.obsolete && run(folder, true)) : schedule(folder);
    if (api.busy()) return schedule(folder);
    state.task = workspaces.exclusive(state, () => scan(folder, state, manual)).catch(error => {
      if (!manual && state.shared && error.code === 'EBUSY' && !state.obsolete && (state.retries || 0) < 4) {
        state.retries = (state.retries || 0) + 1;
        return schedule(folder);
      }
      if (manual || ((state.previous || state.shared) && !state.rebase && state.warning !== error.message &&
          !/^(Project validation failed|Save project inputs)/.test(error.message))) {
        state.warning = error.message;
        console.warn('ConfigForge external', error.message);
        vscode.window.showWarningMessage('ConfigForge external asset check stopped. ' + error.message);
      }
      return false;
    }).finally(() => { state.task = undefined; });
    return state.task;
  }

  function schedule(folder) {
    if (!enabled(folder)) return;
    const state = stateFor(folder);
    clearTimeout(state.timer);
    state.timer = setTimeout(() => run(folder), 700);
  }
  function related(folder, uri) {
    const state = stateFor(folder);
    const roots = state.roots || state.previous?.roots;
    return inputs.test(uri.fsPath) || roots?.some(dir => inside(dir, uri.fsPath) || inside(uri.fsPath, dir));
  }
  function leaders() {
    const groups = new Map();
    for (const folder of vscode.workspace.workspaceFolders || []) {
      if (enabled(folder)) groups.set(stateFor(folder).key, folder);
    }
    return [...groups.values()];
  }
  function changed(uri) {
    for (const folder of leaders()) {
      if (stateFor(folder).folders.some(f => inside(f.uri.fsPath, uri.fsPath)) && related(folder, uri)) schedule(folder);
    }
  }
  function start() {
    for (const folder of leaders()) run(folder);
  }
  const watchers = [];
  function configure() {
    for (const state of states.values()) {
      state.obsolete = true;
      clearTimeout(state.timer);
    }
    states.clear();
    byFolder.clear();
    for (const watcher of watchers.splice(0)) watcher.dispose();
    for (const folder of leaders()) for (const peer of stateFor(folder).folders) {
      if (peer.index !== -1) continue;
      const watcher = vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(peer.uri, '**/*'));
      watchers.push(watcher, watcher.onDidCreate(changed), watcher.onDidDelete(changed), watcher.onDidChange(changed));
    }
    start();
  }
  function forget(state) {
    state.generation++;
    clearTimeout(state.timer);
    state.rebase = true;
    workspaces.exclusive(state, () => store(state, undefined)).catch(e => console.warn('ConfigForge external', e.message));
  }
  const watcher = vscode.workspace.createFileSystemWatcher('**/*');
  context.subscriptions.push(watcher, watcher.onDidCreate(changed), watcher.onDidDelete(changed),
    watcher.onDidChange(changed), vscode.workspace.onDidSaveTextDocument(doc => changed(doc.uri)),
    vscode.workspace.onDidGrantWorkspaceTrust(configure),
    vscode.window.onDidChangeWindowState(e => { if (e.focused) start(); }),
    vscode.workspace.onDidChangeWorkspaceFolders(configure),
    vscode.workspace.onDidChangeConfiguration(e => {
      if (e.affectsConfiguration('configforge.assets.externalSync') ||
          e.affectsConfiguration('configforge.assets.linkedWorkspaces') ||
          e.affectsConfiguration('configforge.languageServer')) configure();
    }),
    vscode.commands.registerCommand('configforge.syncExternalAssets', async () => {
      const groups = leaders();
      if (!groups.length) {
        vscode.window.showWarningMessage('Enable external asset checks and the language server in a trusted local workspace.');
        return false;
      }
      let verified = true;
      for (const folder of groups) if (!await run(folder, true)) verified = false;
      return verified;
    }),
    { dispose() {
      stopped = true;
      for (const watcher of watchers) watcher.dispose();
      for (const state of states.values()) clearTimeout(state.timer);
    } });
  configure();
  return {
    // Never retry a cancelled or rejected Explorer action as an external one.
    native(files) {
      for (const { oldUri } of files) {
        const folder = vscode.workspace.getWorkspaceFolder(oldUri);
        if (folder && enabled(folder) && related(folder, oldUri)) {
          forget(stateFor(folder));
          schedule(folder);
        }
      }
    }
  };
};
