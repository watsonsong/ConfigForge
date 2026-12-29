// SPDX-License-Identifier: Apache-2.0
const { createHash } = require('node:crypto');
const vscode = require('vscode');
const { config, inputs } = require('./project.cjs');
const { store, load } = require('./asset-snapshot.cjs');
const { planBatch } = require('./asset-plan.cjs');
const history = require('./workspace-history.cjs');
const windows = require('./asset-windows.cjs');
const workspaces = require('./asset-workspaces.cjs');
const { capture, detect, inspect } = require('./external-assets.cjs');

exports.createScanner = (api, enabled, schedule) => {
  const schemaRevision = (root, index) => api.fingerprint(root, {
    inputs: [...index.inputs].filter(file => !/\.(csv|xlsx|xlsm)$/i.test(file))
  });
  return async function scan(folder, state, manual) {
    if (!enabled(folder)) return;
    state.retries = 0;
    const generation = state.generation;
    const valid = () => !state.obsolete && generation === state.generation && state.folders.every(enabled);
    if (!valid()) {
      if (manual) vscode.window.showWarningMessage('Enable external checks for all participating folders.');
      return false;
    }
    const direction = typeof manual === 'string' ? manual : undefined;
    const previous = await load(state, config(folder), direction, valid,
      message => vscode.window.showWarningMessage(message));
    if (!valid()) return;
    if (direction === 'expire') return true;
    if (direction === 'clear' || direction === 'recover') {
      vscode.window.showInformationMessage(direction === 'clear' ? 'Cleared workspace asset history.' :
        'Checked workspace asset history. Remaining steps: ' + (previous?.history?.steps.length || 0));
      return true;
    }
    const keepHistory = state.encrypt;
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
    let revision, continuous = false;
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
    async function guard(index, moves) {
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
    async function applyBatch(pairs, replay) {
      const signature = createHash('sha256').update(JSON.stringify([...pairs].sort(([a], [b]) => a.localeCompare(b)))).digest('hex');
      if (!manual && (previous.skipped === signature ||
          (previous.failure?.revision === revision && previous.failure.signature === signature))) return;
      const index = await scope.reindex(new Map(previous.bindings));
      if (index.incomplete || revision !== await api.fingerprint(root, index)) throw Error('Inputs changed. Retry the external check.');
      const plan = await planBatch(index, direction ? replay.original : pairs, true);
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
        const verified = await api.after(folder, {
          root, index, plan, revision, valid, scope, recheck, checkpoint, replay, restore,
          guard: moves => guard(index, moves)
        });
        if (!verified) {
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
        api.reset(scope.roots);
      }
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
        if (pairs.size || replay) return applyBatch(pairs, replay);
      }
    }
    if (!valid()) return;
    scope.clean();
    const index = await scope.reindex();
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
  };
};
