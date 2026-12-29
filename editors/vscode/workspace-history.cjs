// SPDX-License-Identifier: Apache-2.0
// @ts-check
/**
 * @typedef {import('./history-store.cjs').Store & {policy: model.Policy, folders: unknown[]}} State
 * @typedef {{moves: model.Move[]}} Plan
 * @typedef {{replay: model.Replay} | {replay?: undefined, index: model.Index, files: model.Change[], plan: Plan}} Operation
 */
const fs = require('node:fs/promises');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const model = require('./history-model.cjs');
const { reader } = require('./volume-assets.cjs');

const vault = require('./history-store.cjs');
/** @param {State} state */
const folder = state => state.file + '.history';

/**
 * @param {model.History|undefined} history
 * @param {'undo'|'redo'|undefined} direction
 * @param {Map<string,string>} [pairs]
 */
function select(history, direction, pairs = new Map()) {
  const selection = model.select(history, (_, undo, moves) => {
    if (direction) return direction === (undo ? 'undo' : 'redo');
    return pairs.size > 0 && [...pairs].every(([a, b]) => moves.some(m => m.from === a && m.to === b)) &&
      moves.every(m => !m.native || pairs.get(m.from) === m.to);
  });
  if (!selection) return;
  const original = new Map(selection.moves.filter(m => m.native).map(m => [m.from, m.to]));
  return { ...selection, original };
}

// Never take write targets from a history payload. The current policies and
// bindings must independently produce the same moves and physical table set.
/**
 * @param {model.Replay} replay
 * @param {Plan} plan
 * @param {model.Index} index
 */
async function verifyMoves(replay, plan, index) {
  const { step, undo, moves } = replay;
  if (model.bindings(index) !== (undo ? step.after : step.before) || plan.moves.length !== moves.length) {
    throw Error('Asset bindings changed since this operation.');
  }
  const hash = reader();
  for (const m of plan.moves) {
    const old = moves.find(x => x.from === m.from && x.to === m.to && !!x.directory === !!m.directory);
    if (!old || await hash(m.native ? m.to : m.from) !== old.hash) {
      throw Error('Resource or companion changed since this operation: ' + m.from);
    }
  }
}

/**
 * @param {State} state
 * @param {model.Step} step
 * @param {boolean} legacy
 */
async function inspectPayload(state, step, legacy) {
  if (!vault.uuid.test(step.id) || step.size > 256 * 1024 * 1024) throw new model.Damage('Invalid workspace history entry.');
  if (!(await fs.lstat(folder(state))).isDirectory()) throw Error('Unsafe workspace history folder.');
  const file = path.join(folder(state), step.id);
  const stat = await fs.lstat(file);
  if (!stat.isFile() || stat.nlink !== 1 || stat.size !== step.size + (legacy ? 0 : vault.overhead)) {
    throw new model.Damage('Incomplete workspace history.');
  }
  return { file, created: Math.floor(stat.mtimeMs) };
}

/**
 * @param {State} state
 * @param {model.Step} step
 * @param {boolean} legacy
 */
async function payload(state, step, legacy) {
  const { file, created } = await inspectPayload(state, step, legacy);
  const bytes = await fs.readFile(file);
  const data = legacy ? bytes : vault.open(state, step.id, bytes);
  return { data, created };
}

/**
 * @param {State} state
 * @param {string} id
 * @param {Buffer} data
 */
async function writePayload(state, id, data) {
  const dir = folder(state);
  await fs.mkdir(dir, { recursive: true, mode: 0o700 });
  if (!(await fs.lstat(dir)).isDirectory()) throw Error('Unsafe workspace history folder.');
  const handle = await fs.open(path.join(dir, id), 'wx', 0o600);
  try { await handle.writeFile(vault.seal(state, id, data)); await handle.sync(); }
  finally { await handle.close(); }
}

// Migration stages new blobs under new IDs. Until the index is published,
// the original plaintext generation remains intact and can be retried.
/**
 * @param {State} state
 * @param {model.History} history
 * @param {boolean} legacy
 * @param {boolean} verify
 */
async function maintain(state, history, legacy, verify) {
  const now = Date.now(), invalid = /** @type {Set<string>} */ (new Set());
  const steps = history.steps.map(step => legacy && step ? { ...step, created: now } : step);
  const kept = model.trim({ ...history, steps }, state.policy, now);
  for (const step of kept.steps) {
    let item;
    try {
      if (legacy || verify) item = await payload(state, step, legacy);
      else await inspectPayload(state, step, false);
      model.checkPayload(step, item?.data);
    } catch (e) {
      // Permissions, lock failures and other transient errors must not prune
      // a recoverable branch. Only a missing or damaged blob breaks the chain.
      const missing = e instanceof Error && 'code' in e && e.code === 'ENOENT';
      if (!(e instanceof model.Damage || e instanceof vault.InvalidPayload || missing)) throw e;
      invalid.add(step.id);
      continue;
    }
    if (legacy && item) {
      step.created = item.created;
      step.id = randomUUID();
      await writePayload(state, step.id, item.data);
    }
  }
  return { records: model.trim(kept, state.policy, now, invalid), damaged: invalid.size };
}

/**
 * @param {State} state
 * @param {model.Replay} replay
 * @param {model.Source[]} files
 */
async function restore(state, replay, files) {
  const { data } = await payload(state, replay.step, false);
  model.restore(replay, files, data);
}

// Only the manifest and cursor live in the atomic project snapshot. Keep
// exact table bytes separately so shared strings and ZIP layout round-trip.
/**
 * @param {State} state
 * @param {model.History|undefined} history
 * @param {Operation} operation
 * @param {model.Index} verified
 * @param {(next:model.History)=>Promise<void>} publish
 */
async function commit(state, history, operation, verified, publish) {
  if (operation.replay) {
    const next = model.advance(history, operation.replay, verified);
    const hash = reader();
    for (const move of operation.replay.moves) {
      if (await hash(move.to) !== move.hash) throw Error('Resource changed during replay: ' + move.to);
    }
    return publish(next);
  }
  const { index, files, plan } = operation;
  const size = model.byteLength(files);
  if (size > state.policy.bytes) return publish(model.empty());
  const hash = reader(), moves = [];
  for (const { from, to, native, directory } of plan.moves) {
    moves.push({ from, to, native, directory, hash: await hash(to) });
  }
  const { step, data } = model.capture(index, verified, moves, files);
  await writePayload(state, step.id, data);
  await publish(model.append(history || model.empty(), step, state.policy));
}

/**
 * @param {State} state
 * @param {model.History|undefined} history
 */
async function prune(state, history) {
  if (!state.file || state.folders.length < 2) return;
  const keep = new Set(history?.steps.map(step => step.id));
  const dir = folder(state);
  const stat = await fs.lstat(dir).catch(e => { if (e.code !== 'ENOENT') throw e; });
  if (!stat) return;
  if (!stat.isDirectory()) throw Error('Unsafe workspace history folder.');
  const names = await fs.readdir(dir);
  for (const name of names) {
    if (vault.uuid.test(name) && !keep.has(name)) await fs.unlink(path.join(dir, name));
  }
}

module.exports = { select, verifyMoves, restore, commit, maintain, prune };
