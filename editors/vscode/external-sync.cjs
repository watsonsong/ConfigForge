// SPDX-License-Identifier: Apache-2.0
const path = require('node:path');
const { createHash } = require('node:crypto');
const vscode = require('vscode');
const vault = require('./history-store.cjs');
const history = require('./workspace-history.cjs');
const windows = require('./asset-windows.cjs');
const workspaces = require('./asset-workspaces.cjs');
const { config, inside, inputs } = require('./project.cjs');
const { capture, detect, inspect } = require('./external-assets.cjs');

exports.install = (context, api) => {
  const schemaRevision = (root, index) => api.fingerprint(root, {
    inputs: [...index.inputs].filter(file => !/\.(csv|xlsx|xlsm)$/i.test(file))
  });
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

  // Serialize replacement and invalidation across Explorer and watcher events.
  function store(state, snapshot) {
    let data = JSON.stringify(snapshot);
    if (snapshot?.volume && Buffer.byteLength(data) > 4 * 1024 * 1024) {
      delete snapshot.volume;
      data = JSON.stringify(snapshot);
    }
    if (data && Buffer.byteLength(data) > 4 * 1024 * 1024) throw Error('Asset snapshot exceeds 4 MiB.');
    function published() {
      state.previous = snapshot;
      state.loaded = true;
    }
    if (!state.file) return published();
    state.writes = state.writes.catch(() => {}).then(async () => {
      await vault.save(state, data);
    }).then(async () => {
      published();
      await history.prune(state, snapshot?.history).catch(e => console.warn('ConfigForge history cleanup:', e.message));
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
    const direction = typeof manual === 'string' ? manual : undefined;
    const multi = state.folders.length > 1;
    const keepHistory = multi && config(folder).get('assets.workspaceHistory', true);
    state.encrypt = keepHistory;
    state.policy = vault.limits(config(folder));
    if (multi && !state.file) throw Error('Workspace storage unavailable.');
    if (state.file && (!state.loaded || multi)) {
      let saved;
      try { saved = await vault.load(state); }
      catch (error) {
        if (direction !== 'clear') throw error;
        await store(state, undefined);
        await state.secrets.delete(vault.secretName(state));
        saved = {};
      }
      if (!valid()) return;
      const snapshot = saved.snapshot;
      state.previous = snapshot;
      state.loaded = true;
      if (multi) {
        const verify = !state.inspected || (direction && direction !== 'expire') || saved.recovered;
        if (saved.recovered) vscode.window.showWarningMessage('Recovered workspace history from the encrypted mirror.');
        let records, damaged;
        if (snapshot?.history && keepHistory && direction !== 'clear') {
          ({ records, damaged } = await history.maintain(state, snapshot.history, saved.legacy, verify));
        }
        if (!valid()) return;
        if (snapshot && (saved.legacy || (saved.encrypted && !keepHistory) ||
            records?.steps.length !== snapshot.history?.steps.length)) {
          await store(state, { ...snapshot, history: records });
        }
        if (verify || saved.legacy) {
          await state.assertLock?.();
          await vault.sweep(state);
          await history.prune(state, records);
          state.inspected = true;
        }
        if (damaged) vscode.window.showWarningMessage('Removed damaged workspace history and unreachable steps.');
        if (direction === 'expire') return true;
        if (direction === 'clear' || direction === 'recover') {
          vscode.window.showInformationMessage(direction === 'clear' ? 'Cleared workspace asset history.' :
            'Checked workspace asset history. Remaining steps: ' + (records?.steps.length || 0));
          return true;
        }
      }
    }
    const previous = state.previous;
    if (previous) state.roots = previous.roots;
    const scope = await workspaces.scope(state, api);
    const { root, entries } = scope;
    if (!entries.length) {
      if (manual) vscode.window.showWarningMessage('No ConfigForge project found in ' + folder.name);
      return false;
    }
    if (!valid()) return;
    const sameRoots = JSON.stringify(previous?.root) === JSON.stringify(root);
    const sameProject = sameRoots && JSON.stringify(entries) === JSON.stringify(previous.entries);
    if (sameRoots && state.shared && !sameProject && previous.entries.some(entry => !entries.includes(entry))) {
      throw Error('A linked project is missing. Restore its entry or review linked workspace settings.');
    }
    if (direction && (!sameProject || state.rebase || !previous.history)) throw Error('No matching workspace asset history.');
    let index, revision, continuous = false;
    const channel = await state.channel;
    async function checkpoint(verified, confirm, operation) {
      if (verified.incomplete) throw Error('Incomplete project index.');
      const current = await api.fingerprint(root, verified);
      const next = await capture(root, verified, current);
      next.schemaRevision = await schemaRevision(root, verified);
      next.entries = entries;
      next.inputs = [...verified.inputs];
      const currentHistory = continuous ? previous.history : undefined;
      const publish = async records => {
        if (confirm) await confirm();
        if (!valid() || current !== await api.fingerprint(root, verified)) throw Error('Inputs changed during snapshot.');
        if (records) next.history = records;
        await store(state, next);
      };
      if (operation && keepHistory) {
        await history.commit(state, currentHistory, operation, verified, publish);
        if (!next.history.steps.length) vscode.window.showWarningMessage('Workspace history cleared. This change exceeds the configured capacity.');
      } else {
        if (!confirm && api.busy()) return schedule(folder);
        await publish(currentHistory);
      }
      state.roots = next.roots;
      state.ask = false;
      state.rebase = false;
      state.warning = undefined;
      state.checked = true;
      return next;
    }
    async function guard(moves) {
      if (!valid()) throw Error('Workspace configuration changed.');
      const paths = moves.flatMap(m => [m.from, m.to]);
      const blocked = windows.dirty(vscode.workspace.textDocuments, scope.roots, paths, inputs);
      if (blocked) throw Error('Save or revert local changes: ' + blocked);
      await windows.workbookLocks(index.inputs);
      if (channel) await channel.check(paths);
      await state.assertLock?.();
      if (channel) {
        const late = windows.dirty(vscode.workspace.textDocuments, scope.roots, paths, inputs);
        if (late) throw Error('Save or revert local changes: ' + late);
      }
      if (!valid()) throw Error('Workspace configuration changed.');
    }
    if (sameProject && !state.rebase) {
      revision = await api.fingerprint(root, previous).catch(() => undefined);
      const unchanged = revision === previous.revision;
      if (direction && !unchanged) throw Error('Project inputs changed since the last asset sync.');
      // After saving a dirty table, rebuild offsets and values from disk. Never
      // reuse old bindings across schema changes or a changed input set.
      const savedData = !unchanged && revision && previous.schemaRevision &&
        previous.schemaRevision === await schemaRevision(root, previous);
      if (unchanged || savedData) {
        const { pairs, changed } = await detect(previous);
        continuous = unchanged && (!changed || pairs.size > 0);
        if (direction && changed) throw Error('Pending asset changes. Check external moves before replay.');
        const replay = history.select(previous.history, direction, pairs);
        if (direction && !replay) throw Error('No workspace asset operation to ' + direction + '.');
        if (replay && !continuous) throw Error('Project inputs changed. Cannot restore the recorded operation.');
        if (unchanged && !changed && !manual && previous.schemaRevision &&
            (previous.volume || !previous.items.length || state.checked)) {
          if (previous.skipped || previous.failure) {
            delete previous.failure;
            delete previous.skipped;
            await store(state, previous);
          }
          state.warning = undefined;
          return;
        }
        if (!valid()) return;
        if (pairs.size || replay) {
          const signature = createHash('sha256').update(JSON.stringify([...pairs].sort(([a], [b]) => a.localeCompare(b)))).digest('hex');
          if (!manual && (previous.skipped === signature ||
              (previous.failure?.revision === revision && previous.failure.signature === signature))) return;
          index = await scope.reindex(new Map(previous.bindings));
          if (index.incomplete || revision !== await api.fingerprint(root, index)) throw Error('Inputs changed. Retry the external check.');
          const plan = await api.planBatch(index, direction ? replay.original : pairs, true);
          if (!plan) throw Error('Could not match the external paths to indexed references.');
          if (direction) for (const m of plan.moves) {
            m.native = false;
            m.replay = true;
          }
          await inspect(previous, plan, pairs);
          if (replay) await history.verifyMoves(replay, plan, index);
          plan.ask = state.ask && !replay;
          plan.keepHistory = keepHistory;
          if (!valid()) return;
          if (api.busy()) {
            if (direction) throw Error('Another asset operation is running.');
            return schedule(folder);
          }
          const recheck = async () => {
            if (replay) await history.verifyMoves(replay, plan, index);
            const current = (await detect(previous)).pairs;
            if (current.size !== pairs.size || [...pairs].some(([from, to]) => current.get(from) !== to)) {
              throw Error('External destinations changed during preview.');
            }
          };
          api.lock(true);
          try {
            const restore = files => history.restore(state, replay, files);
            index = await api.after(folder, { root, index, plan, revision, valid, scope, recheck, guard, checkpoint, replay, restore });
            if (!index) {
              if (direction) return false;
              previous.skipped = signature;
              await store(state, previous);
              return;
            }
            if (channel) await channel.notify().catch(e => console.warn('ConfigForge peer refresh:', e.message));
            return true;
          } catch (error) {
            // Rollback replaces files and therefore generates fresh watcher
            // events. Never apply the same rejected batch in a loop.
            if (error.wroteFiles && valid()) {
              previous.failure = { signature, revision: await api.fingerprint(root, previous).catch(() => null) };
              await store(state, previous);
            }
            if (direction) throw Error('Workspace ' + direction + ' stopped. ' + error.message);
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
    const next = await checkpoint(index);
    if (!next) return false;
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
  const watcher = vscode.workspace.createFileSystemWatcher('**/*');
  const cleanDocument = doc => {
    if (doc.uri.scheme !== 'file') return;
    for (const folder of leaders()) {
      const state = stateFor(folder);
      if ((state.warning || state.shared) && state.folders.some(f => inside(f.uri.fsPath, doc.uri.fsPath))) schedule(folder);
    }
  };
  context.subscriptions.push(watcher, vscode.workspace.onDidCloseTextDocument(cleanDocument),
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
