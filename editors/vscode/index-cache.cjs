// SPDX-License-Identifier: Apache-2.0
const path = require('node:path');
const { contains } = require('./asset-paths.cjs');

const key = folder => folder.uri.toString();
const affectsAssets = (roots, file) => {
  for (const root of roots) if (contains(root, file) || contains(file, root)) return true;
  return false;
};
const schema = /\.(toml|ya?ml|cfs)$/i;

// Cache immutable CLI results separately from live editor bindings. Disk-only
// verification and explicit refreshes never join an earlier navigation read.
function createCache(read, build, notify) {
  const states = new Map();

  function load(folder) {
    const id = key(folder);
    let state = states.get(id);
    if (!state) {
      state = { folder, revision: 0, reuse: new Map() };
      states.set(id, state);
    }
    if (state.task) return state.task;
    const revision = state.revision;
    const current = () => states.get(id) === state && state.revision === revision;
    if (!state.saved) {
      state.controller = new AbortController();
      state.saved = read(folder, state.controller.signal, state.reuse);
    }
    state.task = (async () => {
      const saved = await state.saved;
      if (!current()) return;
      const index = await build(saved, current);
      if (!current()) return;
      // A cold read has no known resource roots. Check notifications received
      // during the read before exposing its catalog to the editor.
      if (state.pending && [...state.pending].some(file => affectsAssets(index.assetRoots, file))) {
        drop(id);
        notify(new Set([id]));
        return;
      }
      state.pending = undefined;
      state.root = saved.root;
      state.inputs = index.inputs;
      state.assets = index.assetRoots;
      state.reuse = new Map(saved.snapshots.map(item => [item.entry, item]));
      return index;
    })().catch(error => {
      if (!current()) return;
      drop(id);
      throw error;
    });
    return state.task;
  }

  function drop(id) {
    const state = states.get(id);
    states.delete(id);
    state?.controller?.abort();
  }

  function reset(roots) {
    const ids = new Set();
    for (const [id, state] of states) {
      if (roots && !roots.some(root => root === state.folder.uri.fsPath || root === state.root ||
          [...(state.inputs || [])].some(file => contains(root, file)))) continue;
      drop(id);
      ids.add(id);
    }
    if (!roots || ids.size) notify(roots ? ids : undefined);
  }

  function invalidate(uri, input, change) {
    const ids = new Set();
    const file = path.normalize(uri.fsPath);
    // A change may replace an entry with its reusable subset. Visit it once.
    for (const [id, state] of [...states]) {
      const local = contains(state.folder.uri.fsPath, file) || (state.root && contains(state.root, file));
      const asset = state.assets && affectsAssets(state.assets, file);
      // Pending reads do not have a dependency list yet. Discard a possibly
      // stale result rather than publishing it after a cross-root edit.
      if (!input && !asset) {
        if (!local || state.assets) continue;
        state.pending ??= new Set();
        state.pending.add(file);
        if (state.pending.size <= 256) continue;
      }
      if (!asset && input && !local && state.inputs && !state.inputs.has(file)) continue;
      drop(id);
      ids.add(id);
      // The CLI lists all imported schemas, but empty tables can have no
      // indexed cells. Data writes and file creation/deletion need a fresh plan.
      if (change && schema.test(file) && !asset && state.inputs?.has(file)) {
        const reuse = new Map([...state.reuse].filter(([entry, item]) =>
          entry !== file && item.schemaFiles && !item.schemaFiles.includes(file)));
        if (reuse.size) states.set(id, { folder: state.folder, revision: 0, reuse });
      }
    }
    if (ids.size) notify(ids);
  }

  function edited(folder) {
    const state = folder && states.get(key(folder));
    if (!state) return;
    state.revision++;
    state.task = undefined;
  }

  return { load, invalidate, reset, edited, drop, cached: folder => states.get(key(folder))?.task,
    dispose() { for (const id of states.keys()) drop(id); } };
}

module.exports = { createCache };
