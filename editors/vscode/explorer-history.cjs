// SPDX-License-Identifier: Apache-2.0
const { transact } = require('./asset-transaction.cjs');
const model = require('./history-model.cjs');
const assets = require('./asset-rename.cjs');
const { readLocal } = require('./rename-files.cjs');

function eventKey(files, reverse = false) {
  return JSON.stringify(files.map(({ oldUri, newUri }) => {
    const pair = [oldUri.toString(), newUri.toString()];
    return reverse ? pair.reverse() : pair;
  }).sort());
}

// Each root has an independent cursor. The extension host shares a single
// quota, so evict the oldest remaining operation across all roots.
function history(maxBytes = 64 * 1024 * 1024, maxSteps = 24) {
  const roots = new Map();
  const policy = { bytes: maxBytes, steps: maxSteps, age: Infinity };
  let sequence = 0;

  function clear(root) {
    if (root) roots.delete(root);
    else roots.clear();
  }

  function discard(step) {
    const current = roots.get(step.root);
    if (!current) return;
    const next = model.trim(current, policy, Date.now(), new Set([step.id]));
    if (next.steps.length) roots.set(step.root, next);
    else clear(step.root);
  }

  function push(step) {
    if (step.size > maxBytes) {
      clear(step.root);
      return false;
    }
    const current = roots.get(step.root) || model.empty();
    roots.set(step.root, model.append(current, { ...step, sequence: ++sequence }, policy));
    for (;;) {
      const steps = [...roots.values()].flatMap(h => h.steps);
      if (steps.length <= maxSteps && steps.reduce((n, s) => n + s.size, 0) <= maxBytes) return true;
      discard(steps.reduce((a, b) => a.sequence < b.sequence ? a : b));
    }
  }

  function find(root, id) {
    return model.select(roots.get(root), (step, undo) => (undo ? step.backward : step.forward) === id);
  }

  function commit(selection, verified) {
    const { root } = selection.step;
    roots.set(root, model.advance(roots.get(root), selection, verified));
  }

  async function replay(selection, check, validate) {
    const { step, moves } = selection;
    const remaining = moves.filter(m => !m.native);
    await check(moves);
    await assets.inspect(step.root, step, remaining);
    const files = [];
    try {
      model.checkPayload(step);
      for (const table of step.tables) files.push(await readLocal(step.root, table.file));
      model.restore(selection, files, step.data);
    } catch (error) {
      if (error instanceof model.Damage) discard(step);
      throw error;
    }
    await check(moves);
    await assets.inspect(step.root, step, remaining);
    await transact({
      files, moves,
      async verify() {
        await check(moves);
        return validate();
      },
      async publish(verified, confirm) {
        await confirm();
        commit(selection, verified);
      }
    });
  }

  function record(events, state, files, verified) {
    const { root, plan, index } = state;
    const size = model.byteLength(files);
    if (size > maxBytes) return push({ root, size });
    const moves = plan.moves.map(({ from, to, native, directory, caseOnly, original }) =>
      ({ from, to, native, directory, caseOnly, original }));
    const { step, data } = model.capture(index, verified, moves, files);
    return push({ ...step, data, root, inputs: index.inputs, entries: plan.entries,
      forward: eventKey(events), backward: eventKey(events, true) });
  }

  return { push, find, clear, record, replay, commit };
}

module.exports = { history, eventKey };
