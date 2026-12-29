// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs/promises');
const path = require('node:path');
const { createHash, randomUUID } = require('node:crypto');
const { bindings } = require('./explorer-history.cjs');
const { reader } = require('./volume-assets.cjs');

const limit = 64 * 1024 * 1024;
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const folder = state => state.file + '.history';
const empty = () => ({ cursor: 0, steps: [] });

function append(history, step) {
  if (step.size > limit) return empty();
  const steps = history.steps.slice(0, history.cursor);
  steps.push(step);
  let total = steps.reduce((sum, item) => sum + item.size, 0);
  while (steps.length > 24 || total > limit) total -= steps.shift().size;
  return { steps, cursor: steps.length };
}

function select(history, direction, pairs) {
  if (!history) return;
  for (const undo of [true, false]) {
    if (direction && direction !== (undo ? 'undo' : 'redo')) continue;
    const step = history.steps[history.cursor - Number(undo)];
    if (!step) continue;
    const moves = step.moves.map(m => undo ? { ...m, from: m.to, to: m.from } : m);
    const original = new Map(moves.filter(m => m.native).map(m => [m.from, m.to]));
    if (!direction && (!pairs.size || ![...pairs].every(([a, b]) => moves.some(m => m.from === a && m.to === b)) ||
        ![...original].every(([a, b]) => pairs.get(a) === b))) continue;
    return { step, undo, moves, original, cursor: history.cursor + (undo ? -1 : 1) };
  }
}

// Never take write targets from a history payload. The current policies and
// bindings must independently produce the same moves and physical table set.
async function verifyMoves(replay, plan, index) {
  const { step, undo, moves } = replay;
  if (bindings(index) !== (undo ? step.after : step.before) || plan.moves.length !== moves.length) {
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

async function restore(state, replay, files) {
  const { step, undo } = replay;
  if (!/^[a-f0-9-]{36}$/.test(step.id) || step.size > limit || step.tables.length !== files.length) {
    throw Error('The set of affected tables changed.');
  }
  const file = path.join(folder(state), step.id);
  const stat = await fs.lstat(file);
  if (!stat.isFile() || stat.size !== step.size) throw Error('Incomplete workspace history.');
  const data = await fs.readFile(file);
  if (digest(data) !== step.hash) throw Error('Workspace history has changed.');
  let offset = 0;
  for (const table of step.tables) {
    const current = files.find(f => f.file === table.file);
    const before = data.subarray(offset, offset + table.before);
    offset += table.before;
    const after = data.subarray(offset, offset + table.after);
    offset += table.after;
    if (!current || !current.before.equals(undo ? after : before)) {
      throw Error('Table changed since this operation: ' + table.file);
    }
    current.after = undo ? before : after;
  }
}

// Only the manifest and cursor live in the atomic project snapshot. Keep
// exact table bytes separately so shared strings and ZIP layout round-trip.
async function commit(state, history, operation, verified, publish) {
  if (operation.replay) {
    const { cursor, step, undo } = operation.replay;
    if (bindings(verified) !== (undo ? step.before : step.after)) throw Error('Unexpected restored bindings.');
    const hash = reader();
    for (const move of operation.replay.moves) {
      if (await hash(move.to) !== move.hash) throw Error('Resource changed during replay: ' + move.to);
    }
    return publish({ ...history, cursor });
  }
  const { index, files, plan } = operation;
  const size = files.reduce((n, f) => n + f.before.length + f.after.length, 0);
  if (size > limit) return publish(empty());
  const hash = reader(), moves = [];
  for (const { from, to, native, directory } of plan.moves) {
    moves.push({ from, to, native, directory, hash: await hash(to) });
  }
  const tables = files.map(f => ({ file: f.file, before: f.before.length, after: f.after.length }));
  const data = Buffer.concat(files.flatMap(f => [f.before, f.after]));
  const step = { id: randomUUID(), moves, size, tables, hash: digest(data),
    before: bindings(index), after: bindings(verified) };
  const dir = folder(state), file = path.join(dir, step.id);
  await fs.mkdir(dir, { recursive: true, mode: 0o700 });
  if (!(await fs.lstat(dir)).isDirectory()) throw Error('Unsafe workspace history folder.');
  const handle = await fs.open(file, 'wx', 0o600);
  try {
    try { await handle.writeFile(data); await handle.sync(); }
    finally { await handle.close(); }
    await publish(append(history || empty(), step));
  } catch (error) {
    await fs.unlink(file).catch(() => {});
    throw error;
  }
}

async function prune(state, history) {
  if (!state.file || state.folders.length < 2) return;
  const keep = new Set(history?.steps.map(step => step.id));
  const dir = folder(state);
  const stat = await fs.lstat(dir).catch(e => { if (e.code !== 'ENOENT') throw e; });
  if (!stat) return;
  if (!stat.isDirectory()) throw Error('Unsafe workspace history folder.');
  const names = await fs.readdir(dir);
  for (const name of names) {
    if (/^[a-f0-9-]{36}$/.test(name) && !keep.has(name)) await fs.unlink(path.join(dir, name));
  }
}

module.exports = { append, select, verifyMoves, restore, commit, prune };
