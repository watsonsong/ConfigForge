// SPDX-License-Identifier: Apache-2.0
const vscode = require('vscode');
const fs = require('node:fs/promises');
const path = require('node:path');
const assets = require('./asset-rename.cjs');
const { prepare, apply } = require('./rename-files.cjs');
const { config, inside, projects } = require('./project.cjs');

const mode = folder => config(folder).get('assets.explorerSync', 'prompt');
const key = files => JSON.stringify(files.map(f => [f.oldUri.toString(), f.newUri.toString()]).sort());
const exists = async file => {
  try { await fs.lstat(file); return true; }
  catch (e) { if (e.code === 'ENOENT') return false; throw e; }
};

// VS Code reports a directory once. Its descendants have already travelled
// with it by the time onDidRenameFiles fires.
async function planBatch(index, pairs) {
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
  const plan = assets.planChanges(index, [...changes.values()]);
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
      if (!await exists(from)) continue;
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
  return { ...plan, explorer: true };
}

async function checkNative(moves) {
  for (const m of moves) {
    if (!m.native) continue;
    const actual = await fs.realpath(m.to);
    const current = m.directory ? (await assets.treeStamp(actual)).hash : await assets.stamp(actual);
    if (actual !== m.to || current !== m.original || (!m.caseOnly && await exists(m.from))) {
      throw Error('Moved asset changed: ' + m.to);
    }
  }
}

exports.install = (context, api) => {
  const pending = new Map();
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

  async function after(folder, { root, index, plan, revision }) {
    const remaining = plan.moves.filter(m => !m.native);
    async function check() {
      clean(folder);
      if (mode(folder) === 'never' || revision !== await fingerprint(root, index)) throw Error('Project inputs or settings changed.');
      if (vscode.workspace.textDocuments.some(d => d.isDirty && plan.moves.some(m =>
        inside(m.from, d.fileName) || inside(m.to, d.fileName)))) throw Error('Unsaved asset or sidecar.');
      await checkNative(plan.moves);
      await assets.inspect(root, index, remaining);
    }
    await check();
    const files = await prepare(root, plan);
    if (mode(folder) !== 'always') {
      const detail = summary(plan, undefined, files, root);
      const choice = await vscode.window.showWarningMessage(
        'VS Code moved the asset. Save related changes to disk? Close Excel first.',
        { modal: true, detail: detail + '\n\nSkipping leaves the original VS Code move in place. Editor Undo does not cover these additional changes.' },
        'Update references and sidecars');
      if (!choice) throw Error('Update skipped.');
    }
    await check();
    await apply(files, () => assets.moveAndCheck(remaining, async () => {
      await checkNative(plan.moves);
      for (const entry of plan.entries) await validate(folder, entry);
      assets.verify(plan, await reindex(folder, plan.entries));
    }));
    vscode.window.showInformationMessage('ConfigForge updated ' + plan.cells.length + ' references and ' + remaining.length + ' related files.');
  }

  context.subscriptions.push(
    vscode.workspace.onWillRenameFiles(event => {
      if (!vscode.workspace.isTrusted) return;
      const groups = new Map();
      for (const f of event.files) {
        if (f.oldUri.scheme !== 'file' || f.newUri.scheme !== 'file') continue;
        const folder = vscode.workspace.getWorkspaceFolder(f.oldUri);
        if (!folder || mode(folder) === 'never' || !config(folder).get('languageServer.enabled', true)) continue;
        if (!groups.has(folder)) groups.set(folder, []);
        groups.get(folder).push(f);
      }
      if (!groups.size) return;
      const id = key(event.files);
      const task = Promise.all([...groups].map(async ([folder, files]) => {
        try { return { folder, state: await before(folder, files) }; }
        catch (error) { return { folder, error }; }
      }));
      // A cancelled operation has no did-event. Expire its read-only snapshot.
      const timer = setTimeout(() => pending.delete(id), 60000);
      clearTimeout(pending.get(id)?.timer);
      pending.set(id, { task, timer });
      event.waitUntil(task.then(() => undefined));
    }),
    vscode.workspace.onDidRenameFiles(async event => {
      const id = key(event.files), job = pending.get(id);
      if (!job) return;
      pending.delete(id);
      clearTimeout(job.timer);
      for (const { folder, state, error } of await job.task) {
        if (!state && !error) continue;
        let acquired = false;
        try {
          if (error) throw error;
          if (api.busy()) throw Error('Another asset operation is running.');
          api.lock(true);
          acquired = true;
          await after(folder, state);
        } catch (e) {
          console.warn('ConfigForge Explorer sync:', e.message);
          vscode.window.showWarningMessage('ConfigForge could not synchronize the VS Code move. ' + e.message +
            ' Check the paths or undo the original move and retry.');
        } finally {
          reset();
          if (acquired) api.lock(false);
        }
      }
    }),
    { dispose() { for (const job of pending.values()) clearTimeout(job.timer); pending.clear(); } });
};
exports.planBatch = planBatch;
