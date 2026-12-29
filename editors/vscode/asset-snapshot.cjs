// SPDX-License-Identifier: Apache-2.0
const vault = require('./history-store.cjs');
const history = require('./workspace-history.cjs');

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

async function load(state, settings, direction, valid, warn) {
  const multi = state.folders.length > 1;
  const keepHistory = multi && settings.get('assets.workspaceHistory', true);
  state.encrypt = keepHistory;
  state.policy = vault.limits(settings);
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
      if (saved.recovered) warn('Recovered workspace history from the encrypted mirror.');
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
      if (damaged) warn('Removed damaged workspace history and unreachable steps.');
    }
  }
  return state.previous;
}

module.exports = { store, load };
