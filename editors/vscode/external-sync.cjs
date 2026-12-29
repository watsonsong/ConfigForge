// SPDX-License-Identifier: Apache-2.0
const path = require('node:path');
const { createHash } = require('node:crypto');
const vscode = require('vscode');
const { store } = require('./asset-snapshot.cjs');
const { createScanner } = require('./asset-scan.cjs');
const windows = require('./asset-windows.cjs');
const workspaces = require('./asset-workspaces.cjs');
const { config, inside, inputs } = require('./project.cjs');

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
      states.set(key, { file, secrets: context.secrets, ...group, generation: 0, writes: Promise.resolve() });
    }
    const state = states.get(key);
    for (const member of state.folders) byFolder.set(member, state);
    return state;
  }

  const scan = createScanner(api, enabled, schedule);

  function run(folder, manual = false) {
    if (!enabled(folder)) {
      if (manual) vscode.window.showWarningMessage('Enable external asset checks and the language server in a trusted local workspace.');
      return false;
    }
    const state = stateFor(folder);
    if (manual !== 'expire') clearTimeout(state.timer);
    if (state.task) return manual ? state.task.then(() => !state.obsolete && run(folder, manual)) : schedule(folder);
    if (api.busy()) {
      if (typeof manual === 'string') {
        vscode.window.showWarningMessage('Another asset operation is running. Retry after it completes.');
        return false;
      }
      return schedule(folder);
    }
    state.task = workspaces.exclusive(state, () => scan(folder, state, manual)).catch(error => {
      if (!manual && state.folders.length > 1 && error.code === 'EBUSY' && !state.obsolete && (state.retries || 0) < 4) {
        state.retries = (state.retries || 0) + 1;
        return schedule(folder);
      }
      if (manual === 'expire' && error.code === 'EBUSY') return false;
      if ((manual && manual !== 'expire') || ((state.previous || state.folders.length > 1) && !state.rebase && state.warning !== error.message &&
          !/^(Project validation failed|Save project inputs)/.test(error.message))) {
        state.warning = error.message;
        console.warn('ConfigForge external', error.message);
        const message = 'ConfigForge external asset check stopped. ' + error.message;
        if (error.message.startsWith('External move remains')) {
          void vscode.window.showWarningMessage(message, 'Retry').then(choice => {
            if (choice === 'Retry' && !state.obsolete && !stopped) void run(folder, true);
          });
        } else vscode.window.showWarningMessage(message);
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
  function disconnect(state) {
    state.obsolete = true;
    clearTimeout(state.timer);
    state.channel?.then(channel => channel.dispose()).catch(e => console.warn('ConfigForge window cleanup:', e.message));
  }
  function configure() {
    for (const state of states.values()) disconnect(state);
    states.clear();
    byFolder.clear();
    for (const watcher of watchers.splice(0)) watcher.dispose();
    for (const folder of leaders()) {
      const state = stateFor(folder);
      if (!state.shared) continue;
      const roots = state.folders.map(peer => peer.uri.fsPath);
      state.channel = windows.join(state.file,
        paths => windows.dirty(vscode.workspace.textDocuments, roots, paths, inputs),
        () => { if (!state.obsolete) api.peerUpdated(roots); });
      state.channel.catch(e => console.warn('ConfigForge window registration:', e.message));
    }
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
  for (const action of ['undo', 'redo', 'clear', 'recover']) {
    const command = 'configforge.' + action + 'WorkspaceAssets';
    context.subscriptions.push(vscode.commands.registerCommand(command, async () => {
      const groups = leaders().filter(f => stateFor(f).folders.length > 1);
      if (!groups.length) {
        vscode.window.showWarningMessage('Open an enabled multi-root or linked workspace group.');
        return false;
      }
      const selected = groups.length === 1 ? groups[0] : (await vscode.window.showQuickPick(
        groups.map(folder => ({ label: stateFor(folder).folders.map(f => f.uri.fsPath).join(' · '), folder })),
        { title: 'Select a workspace group' }))?.folder;
      return selected ? run(selected, action) : false;
    }));
  }
  const expiry = setInterval(() => {
    for (const folder of leaders()) {
      const state = stateFor(folder);
      if (state.folders.length > 1 && !state.task && !api.busy()) void run(folder, 'expire');
    }
  }, 3600000);
  const watcher = api.watcher;
  const cleanDocument = doc => {
    if (doc.uri.scheme !== 'file') return;
    for (const folder of leaders()) {
      const state = stateFor(folder);
      if ((state.warning || state.shared) && state.folders.some(f => inside(f.uri.fsPath, doc.uri.fsPath))) schedule(folder);
    }
  };
  context.subscriptions.push(vscode.workspace.onDidCloseTextDocument(cleanDocument),
    vscode.workspace.onDidChangeTextDocument(e => { if (!e.document.isDirty) cleanDocument(e.document); }), watcher.onDidCreate(changed), watcher.onDidDelete(changed),
    watcher.onDidChange(changed), vscode.workspace.onDidSaveTextDocument(doc => changed(doc.uri)),
    vscode.workspace.onDidGrantWorkspaceTrust(configure),
    vscode.window.onDidChangeWindowState(e => { if (e.focused) start(); }),
    vscode.workspace.onDidChangeWorkspaceFolders(configure),
    vscode.workspace.onDidChangeConfiguration(e => {
      if (e.affectsConfiguration('configforge.assets.externalSync') ||
          e.affectsConfiguration('configforge.assets.linkedWorkspaces') ||
          ['', 'MaxMiB', 'MaxSteps', 'RetentionDays'].some(suffix =>
            e.affectsConfiguration('configforge.assets.workspaceHistory' + suffix)) ||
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
      clearInterval(expiry);
      for (const watcher of watchers) watcher.dispose();
      for (const state of states.values()) disconnect(state);
    } });
  configure();
  // A native move between member roots also needs a joint plan. Let the
  // watcher process the whole batch instead of invalidating its baseline.
  function across(folder, files) {
    if (!enabled(folder) || config(folder).get('assets.explorerSync', 'prompt') === 'never') return false;
    const group = stateFor(folder);
    const member = uri => uri?.scheme === 'file' && group.folders.find(f => inside(f.uri.fsPath, uri.fsPath));
    return files.some(({ oldUri, newUri }) => {
      const source = member(oldUri), target = member(newUri);
      return source && target && (source !== target ||
        (group.folders.length > 1 && group.roots?.some(root => inside(root, oldUri.fsPath))));
    });
  }
  return {
    across,
    // Never retry a cancelled or rejected Explorer action as an external one.
    native(files) {
      for (const { oldUri } of files) {
        const folder = vscode.workspace.getWorkspaceFolder(oldUri);
        if (folder && enabled(folder) && related(folder, oldUri)) {
          if (across(folder, files)) {
            stateFor(folder).ask = config(folder).get('assets.explorerSync', 'prompt') !== 'always';
          } else forget(stateFor(folder));
          schedule(folder);
        }
      }
    }
  };
};
