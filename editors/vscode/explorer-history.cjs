// SPDX-License-Identifier: Apache-2.0
const { transact } = require('./asset-transaction.cjs');
const { createHash } = require('node:crypto');
const assets = require('./asset-rename.cjs');
const { readLocal } = require('./rename-files.cjs');

// Only retain exact file bytes, identities and a digest of the verified
// bindings. A navigation index holds document objects and must not be cached here.
function bindings(index) {
  const rows = [];
  for (const cells of index.files.values()) for (const c of cells) {
    if (c.assetGroup) rows.push(JSON.stringify([assets.address(c), c.value, c.assetGroup.key[1]]));
  }
  const hash = createHash('sha256');
  for (const row of rows.sort()) hash.update(row);
  return hash.digest('hex');
}

function eventKey(files, reverse = false) {
  return JSON.stringify(files.map(({ oldUri, newUri }) => {
    const pair = [oldUri.toString(), newUri.toString()];
    return reverse ? pair.reverse() : pair;
  }).sort());
}

// The native undo stack can span different workspace folders. Limit the
// process-wide byte cost, and match only the current step in each folder.
function history(maxBytes = 64 * 1024 * 1024, maxSteps = 24) {
  let steps = [];
  function clear(root) {
    steps = root ? steps.filter(s => s.root !== root) : [];
  }
  function push(step) {
    steps = steps.filter(s => s.root !== step.root || !s.undone);
    const size = step.files.reduce((n, f) => n + f.before.length + f.after.length, 0);
    if (size > maxBytes) {
      clear(step.root);
      return false;
    }
    let total = steps.reduce((n, s) => n + s.size, size);
    while (steps.length && (steps.length >= maxSteps || total > maxBytes)) total -= steps.shift().size;
    steps.push({ ...step, size, undone: false });
    return true;
  }
  function find(root, id) {
    const local = steps.filter(s => s.root === root);
    const undo = local.filter(s => !s.undone).at(-1);
    const redo = local.find(s => s.undone);
    if (undo?.backward === id) return undo;
    if (redo?.forward === id) return redo;
  }
  return { push, find, clear };
}

function record(events, state, files, verified) {
  const { root, plan, index } = state;
  return {
    root, inputs: index.inputs, entries: plan.entries,
    forward: eventKey(events), backward: eventKey(events, true),
    moves: plan.moves.map(({ from, to, native, directory, caseOnly, original }) =>
      ({ from, to, native, directory, caseOnly, original })),
    files: files.map(({ file, before, after }) => ({ file, before, after })),
    previous: bindings(index), next: bindings(verified)
  };
}

async function replay(step, check, validate) {
  const undo = !step.undone;
  const moves = step.moves.map(m => undo ? { ...m, from: m.to, to: m.from } : { ...m });
  const remaining = moves.filter(m => !m.native);
  await check(moves);
  await assets.inspect(step.root, step, remaining);
  const files = [];
  for (const snapshot of step.files) {
    const current = await readLocal(step.root, snapshot.file);
    if (current.file !== snapshot.file || !current.before.equals(undo ? snapshot.after : snapshot.before)) {
      throw Error('File changed since Explorer sync: ' + snapshot.file);
    }
    files.push({ ...current, after: undo ? snapshot.before : snapshot.after });
  }
  await check(moves);
  await assets.inspect(step.root, step, remaining);
  await transact({ files, moves, async verify() {
    await check(moves);
    const index = await validate();
    if (index.incomplete || bindings(index) !== (undo ? step.previous : step.next)) {
      throw Error('Restored references no longer match their verified bindings.');
    }
  } });
  step.undone = undo;
}

module.exports = { bindings, history, eventKey, record, replay };
