// SPDX-License-Identifier: Apache-2.0
const vscode = require('vscode');
const fs = require('node:fs/promises');
const path = require('node:path');
const volume = require('./volume-assets.cjs');
const assets = require('./asset-rename.cjs');
const { prepare, apply } = require('./rename-files.cjs');
const { config, inside, projects } = require('./project.cjs');

const mode = (folder, external = false) => config(folder).get(external ? 'assets.externalSync' : 'assets.explorerSync', 'prompt');
const { eventKey: key, history, record, replay } = require('./explorer-history.cjs');
const exists = async file => {
  try { await fs.lstat(file); return true; }
  catch (e) { if (e.code === 'ENOENT') return false; throw e; }
};

// VS Code reports a directory once. Its descendants have already travelled
// with it by the time onDidRenameFiles fires.
async function planBatch(index, pairs, external = false) {
  const owners = new Map(), paths = new Set(), changes = new Map();
  for (const cells of index.files.values()) for (const c of cells) {
    const asset = c.assetGroup?.key[1];
    if (!asset) continue;
    paths.add(asset);
    for (const suffix of ['', ...assets.suffixes(c)]) {
      const file = asset + suffix;
      if (!owners.has(file)) owners.set(file, new Map());
      owners.get(file).set(asset, suffix);
    }
  }
  for (const [from, to] of pairs) {
    if (from === to) continue;
    const candidates = owners.get(from);
    if (candidates) {
      if (candidates.size !== 1) throw Error('Ambiguous sidecar ownership.');
      const [[asset, suffix]] = candidates;
      if (!to.endsWith(suffix)) throw Error('Keep the declared sidecar suffix.');
      const destination = to.slice(0, to.length - suffix.length);
      if (changes.has(asset) && changes.get(asset).to !== destination) throw Error('Inconsistent asset and sidecar moves.');
      changes.set(asset, { from: asset, to: destination });
    } else if ([...paths].some(file => inside(from, file))) {
      changes.set(from, { from, to, directory: true });
    }
  }
  if (!changes.size) return;
  const plan = assets.planChanges(index, [...changes.values()], external);
  // A directory may have a sibling metadata file, e.g. Icons.meta.
  // Only follow an existing sibling with a declared suffix.
  for (const change of changes.values()) {
    if (!change.directory) continue;
    const suffixes = new Set();
    for (const cells of index.files.values()) for (const c of cells) {
      if (c.assetGroup && inside(change.from, c.assetGroup.key[1])) {
        for (const suffix of assets.suffixes(c)) suffixes.add(suffix);
      }
    }
    for (const suffix of suffixes) {
      const from = change.from + suffix;
      if (!pairs.has(from) && !await exists(from)) continue;
      if (owners.has(from)) throw Error('Directory sidecar is independently referenced.');
      plan.moves.push({ from, to: change.to + suffix });
    }
  }
  const targets = new Set();
  for (const m of plan.moves) {
    m.native = pairs.has(m.from);
    if ((m.native && pairs.get(m.from) !== m.to) || targets.has(m.to)) throw Error('Conflicting Explorer destinations.');
    targets.add(m.to);
    for (const [from, to] of pairs) {
      if (m.from !== from && (inside(from, m.from) || inside(to, m.to) || inside(m.to, to) ||
          inside(from, m.to) || inside(to, m.from))) {
        throw Error('Overlapping Explorer moves.');
      }
    }
  }
  return { ...plan, explorer: true, external };
}

async function checkNative(moves) {
  for (const m of moves) {
    if (!m.native) continue;
    const actual = await fs.realpath(m.to);
    const current = m.directory ? (await assets.treeStamp(actual)).hash : await assets.stamp(actual);
    if (m.digest && await volume.reader()(actual) !== m.digest) throw Error('Cross-volume content changed: ' + actual);
    if (actual !== m.to || current !== m.original || (!m.caseOnly && await exists(m.from))) {
      throw Error('Moved asset changed: ' + m.to);
    }
  }
}

exports.install = (context, api) => {
  const pending = new Map(), journal = history();
  let queue = Promise.resolve();
  const { clean, validate, fingerprint, summary, reindex, reset } = api;
  async function before(folder, files) {
    const entries = await projects(folder);
    if (!entries.length) return;
    const root = await fs.realpath(folder.uri.fsPath);
    const local = uri => path.resolve(root, path.relative(folder.uri.fsPath, uri.fsPath));
    const pairs = new Map(files.map(f => [local(f.oldUri), local(f.newUri)]));
    // Ignore unrelated edits cheaply when the navigation cache is warm.
    // A positive match still needs a fresh disk snapshot before the move.
    const cached = await api.cached(folder);
    if (cached && !cached.incomplete && cached.assetRoots.size &&
        ![...pairs.keys()].some(file => [...cached.assetRoots].some(dir => inside(dir, file) || inside(file, dir)))) return;
    const index = await reindex(folder, entries);
    const plan = await planBatch(index, pairs);
    if (!plan) return;
    if (index.incomplete || api.busy()) throw Error('Project index incomplete or another rename in progress.');
    clean(folder);
    await assets.inspect(root, index, plan.moves);
    const revision = await fingerprint(root, index);
    for (const entry of plan.entries) await validate(folder, entry);
    return { root, index, plan, revision };
  }

  async function checkFiles(folder, moves, external = false) {
    clean(folder);
    if (mode(folder, external) === 'never' || !config(folder).get('languageServer.enabled', true)) throw Error('Explorer sync disabled.');
    if (vscode.workspace.textDocuments.some(d => d.isDirty && moves.some(m =>
      inside(m.from, d.fileName) || inside(m.to, d.fileName)))) throw Error('Unsaved asset or sidecar.');
    await checkNative(moves);
  }

  async function after(folder, state, events) {
    const { root, index, plan, revision } = state;
    const remaining = plan.moves.filter(m => !m.native);
    async function check() {
      if (state.valid && !state.valid()) throw Error('Workspace changed during external sync.');
      if (state.guard) await state.guard(plan.moves);
      state.scope?.clean();
      await checkFiles(folder, plan.moves, plan.external);
      if (revision !== await fingerprint(root, index)) throw Error('Project inputs changed.');
      await assets.inspect(root, index, remaining, plan.external);
    }
    await check();
    const files = await prepare(root, plan);
    if (state.replay) await state.restore(files);
    if (plan.ask || mode(folder, plan.external) !== 'always') {
      const detail = summary(plan, undefined, files, root);
      const note = plan.keepHistory
        ? 'The workspace group keeps exact table versions locally for undo and redo. Keep a backup.'
        : plan.external ? 'External moves have no Explorer Undo. Keep a backup.'
          : 'Skipping leaves the original VS Code move in place. Matching Explorer Undo/Redo can also restore these changes while the session history is available.';
      const choice = await vscode.window.showWarningMessage(
        state.replay ? 'Confirm workspace asset ' + (state.replay.undo ? 'undo' : 'redo') + ' and restore saved table versions?' :
        Array.isArray(root) ? 'Update saved references and sidecars across workspaces? Save all windows and close Excel first.' :
          plan.crossVolume ? 'Cross-volume content match. Confirm the source and destination before updating files.' :
          plan.external ? 'External asset move detected. Save related changes to disk? Close Excel first.' :
          'VS Code moved the asset. Save related changes to disk? Close Excel first.',
        { modal: true, detail: detail + '\n\n' + note },
        state.replay ? 'Restore references and sidecars' : 'Update references and sidecars');
      if (!choice && plan.external) return false;
      if (!choice) throw Error('Update skipped.');
    }
    if (plan.crossVolume || Array.isArray(root)) await state.recheck();
    await check();
    let verified;
    const guard = state.guard && (() => state.guard(plan.moves));
    await apply(files, () => assets.moveAndCheck(remaining, async () => {
      await checkNative(plan.moves);
      if (state.scope) {
        if (!state.valid()) throw Error('Workspace changed during external sync.');
        await state.scope.validate();
        verified = await state.scope.reindex();
        if (verified.incomplete || !state.valid()) throw Error('Cannot verify all linked projects.');
      } else {
        for (const entry of plan.entries) await validate(folder, entry);
        verified = await reindex(folder, plan.entries);
      }
      if (!state.replay) assets.verify(plan, verified);
      // Publish the verified bindings while the input and sidecar recovery
      // paths are still available. A failed checkpoint aborts the whole edit.
      if (guard) await state.checkpoint(verified, async () => {
        await guard();
        for (const file of files) {
          if (!(await fs.readFile(file.file)).equals(file.after)) throw Error('Concurrent edit: ' + file.file);
        }
      }, { plan, index, files, replay: state.replay });
    }), guard);
    if (plan.external) for (const dir of state.scope.roots) journal.clear(dir);
    else if (!journal.push(record(events, state, files, verified))) {
      vscode.window.showWarningMessage('ConfigForge updated the files. This change exceeds the 64 MiB Explorer Undo history limit.');
      return;
    }
    const action = state.replay ? (state.replay.undo ? 'undid' : 'redid') + ' the workspace move and restored ' : 'updated ';
    vscode.window.showInformationMessage('ConfigForge ' + action + plan.cells.length + ' references and ' + remaining.length + ' related files.');
    return verified;
  }

  function byFolder(event) {
    const groups = new Map();
    for (const f of event.files) {
      if (f.oldUri.scheme !== 'file' || f.newUri.scheme !== 'file') continue;
      const folder = vscode.workspace.getWorkspaceFolder(f.oldUri);
      if (!folder || mode(folder) === 'never' || !config(folder).get('languageServer.enabled', true)) continue;
      if (external.across(folder, event.files)) continue;
      if (!groups.has(folder)) groups.set(folder, []);
      groups.get(folder).push(f);
    }
    return groups;
  }

  async function finish(event, job) {
    const groups = job ? await job.task : [...byFolder(event)].map(([folder, files]) => ({ folder, files }));
    for (const { folder, files, state, error } of groups) {
      if (job && !state && !error) continue;
      let acquired = false;
      try {
        if (error) throw error;
        // Undo and redo may send only the completed event. Never infer a
        // history action from a filesystem watcher or a normal will/did pair.
        const step = !job && journal.find(await fs.realpath(folder.uri.fsPath), key(files));
        if (!state && !step) continue;
        if (api.busy()) throw Error('Another asset operation is running.');
        api.lock(true);
        acquired = true;
        if (state) await after(folder, state, files);
        else {
          const entries = new Set(await projects(folder));
          if ([...step.entries].some(e => !entries.has(e))) throw Error('Project entries changed.');
          await replay(step, moves => checkFiles(folder, moves), async () => {
            for (const entry of step.entries) await validate(folder, entry);
            return reindex(folder, step.entries);
          });
          vscode.window.showInformationMessage('ConfigForge synchronized Explorer ' + (step.undone ? 'Undo.' : 'Redo.'));
        }
      } catch (e) {
        console.warn('ConfigForge Explorer sync:', e.message);
        vscode.window.showWarningMessage('ConfigForge could not synchronize the VS Code move. ' + e.message +
          ' Check the paths or reverse the Explorer operation and retry.');
      } finally {
        if (acquired || error) reset();
        if (acquired) api.lock(false);
      }
    }
  }

  const external = require('./external-sync.cjs').install(context, {
    ...api, planBatch, after,
    peerUpdated(roots) {
      for (const root of roots) journal.clear(root);
      reset();
    }
  });
  context.subscriptions.push(
    vscode.workspace.onWillRenameFiles(event => {
      if (!vscode.workspace.isTrusted) return;
      const groups = byFolder(event);
      if (!groups.size) return;
      const id = key(event.files);
      const task = Promise.all([...groups].map(async ([folder, files]) => {
        try { return { folder, files, state: await before(folder, files) }; }
        catch (error) { return { folder, error }; }
      }));
      // A cancelled operation has no did-event. Expire its read-only snapshot.
      const timer = setTimeout(() => pending.delete(id), 60000);
      clearTimeout(pending.get(id)?.timer);
      pending.set(id, { task, timer });
      event.waitUntil(task.then(() => undefined));
    }),
    vscode.workspace.onDidRenameFiles(event => {
      if (!vscode.workspace.isTrusted) return;
      external.native(event.files);
      const id = key(event.files), job = pending.get(id);
      pending.delete(id);
      clearTimeout(job?.timer);
      queue = queue.then(() => finish(event, job)).catch(e => console.warn('ConfigForge Explorer sync:', e.message));
    }),
    vscode.workspace.onDidChangeWorkspaceFolders(() => journal.clear()),
    vscode.workspace.onDidChangeConfiguration(e => {
      if (e.affectsConfiguration('configforge.assets.explorerSync') || e.affectsConfiguration('configforge.languageServer')) {
        journal.clear();
      }
    }),
    { dispose() { for (const job of pending.values()) clearTimeout(job.timer); pending.clear(); journal.clear(); } });
  return external;
};
exports.planBatch = planBatch;
