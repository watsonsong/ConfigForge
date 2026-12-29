// SPDX-License-Identifier: Apache-2.0
// @ts-check
/**
 * @typedef {{file: string, before: Buffer, after?: Buffer}} Source
 * @typedef {Source & {after: Buffer}} Change
 * @typedef {{file: string, before: number, after: number}} TableSize
 * @typedef {{from: string, to: string, native?: boolean, directory?: boolean, hash?: string}} Move
 * @typedef {{id: string, moves: Move[], tables: TableSize[], size: number, hash: string, before: string, after: string}} Capture
 * @typedef {Capture & {created: number}} Step
 * @typedef {{cursor: number, steps: Step[]}} History
 * @typedef {{source: History, step: Step, undo: boolean, moves: Move[], cursor: number}} Replay
 * @typedef {{steps: number, age: number, bytes: number}} Policy
 * @typedef {{value: string, assetGroup?: {key: string[]}}} Cell
 * @typedef {{files: Map<string, Cell[]>, incomplete?: boolean}} Index
 */
const { createHash, randomUUID } = require('node:crypto');
const assets = require('./asset-rename.cjs');

/** @returns {History} */
const empty = () => ({ cursor: 0, steps: [] });
/** @param {Buffer} bytes */
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
/** @param {Change[]} files */
const byteLength = files => files.reduce((sum, f) => sum + f.before.length + f.after.length, 0);

// Only retain exact file bytes, identities and a digest of the verified
// bindings. A navigation index holds document objects and must not be cached here.
/** @param {Index} index */
function bindings(index) {
  const rows = [];
  for (const cells of index.files.values()) for (const c of cells) {
    if (c.assetGroup) rows.push(JSON.stringify([assets.address(c), c.value, c.assetGroup.key[1]]));
  }
  const hash = createHash('sha256');
  for (const row of rows.sort()) hash.update(row);
  return hash.digest('hex');
}

// Keep only a contiguous range reachable from the current cursor. Removing
// an undo step cuts off all earlier undos, and vice versa for redo.
/**
 * @param {History} history
 * @param {Policy} policy
 * @param {Set<string>} [invalid]
 * @returns {History}
 */
function trim(history, policy, now = Date.now(), invalid = new Set()) {
  const { cursor, steps } = history;
  if (!Array.isArray(steps) || !Number.isInteger(cursor) || cursor < 0 || cursor > steps.length ||
      steps.length > 129) throw Error('Invalid asset history cursor.');
  let first = 0, end = steps.length;
  for (const [i, step] of steps.entries()) {
    if (!step || invalid.has(step.id) || !Number.isSafeInteger(step.size) || step.size < 0 ||
        !Number.isSafeInteger(step.created) || step.created <= now - policy.age) {
      if (i < cursor) first = i + 1;
      else end = Math.min(end, i);
    }
  }
  let bytes = steps.slice(first, end).reduce((sum, s) => sum + s.size, 0);
  while (end - first > policy.steps || bytes > policy.bytes) {
    bytes -= cursor - first >= end - cursor ? steps[first++].size : steps[--end].size;
  }
  return { cursor: cursor - first, steps: steps.slice(first, end) };
}

/**
 * @param {History} history
 * @param {Capture} step
 * @param {Policy} policy
 */
function append(history, step, policy) {
  const steps = history.steps.slice(0, history.cursor);
  steps.push({ created: Date.now(), ...step });
  return trim({ steps, cursor: steps.length }, policy);
}

// A selection is a proposed transition. It never mutates the recorded moves
// or cursor, even when inspection adds temporary fields to the move objects.
/**
 * @param {History|undefined} history
 * @param {(step:Step,undo:boolean,moves:Move[])=>boolean} matches
 * @returns {Replay|undefined}
 */
function select(history, matches) {
  if (!history) return;
  for (const undo of [true, false]) {
    const step = history.steps[history.cursor - Number(undo)];
    if (!step) continue;
    const moves = step.moves.map(m => undo ? { ...m, from: m.to, to: m.from } : { ...m });
    if (matches(step, undo, moves)) {
      return { source: history, step, undo, moves, cursor: history.cursor + (undo ? -1 : 1) };
    }
  }
}

/**
 * @param {History|undefined} history
 * @param {Replay} replay
 * @param {Index} verified
 * @returns {History}
 */
function advance(history, replay, verified) {
  const { step, undo, cursor } = replay;
  if (!history || history !== replay.source || history.steps[history.cursor - Number(undo)] !== step ||
      cursor !== history.cursor + (undo ? -1 : 1)) throw Error('Asset history changed during replay.');
  if (verified.incomplete || bindings(verified) !== (undo ? step.before : step.after)) {
    throw Error('Restored references no longer match their verified bindings.');
  }
  return { steps: history.steps, cursor };
}

// Keep the v2 layout for both media. The session retains data in memory
// while the workspace adapter seals it separately from the manifest.
/**
 * @param {Index} index
 * @param {Index} verified
 * @param {Move[]} moves
 * @param {Change[]} files
 * @returns {{step:Capture,data:Buffer}}
 */
function capture(index, verified, moves, files) {
  const tables = files.map(f => ({ file: f.file, before: f.before.length, after: f.after.length }));
  const data = Buffer.concat(files.flatMap(f => [f.before, f.after]));
  const step = { id: randomUUID(), moves, size: data.length, tables, hash: digest(data),
    before: bindings(index), after: bindings(verified) };
  return { step, data };
}

class Damage extends Error {}

/**
 * @param {Capture} step
 * @param {Buffer} [data]
 */
function checkPayload(step, data) {
  if (!Array.isArray(step.tables) || !Array.isArray(step.moves) ||
      step.moves.some(m => !m || typeof m.from !== 'string' || typeof m.to !== 'string')) {
    throw new Damage('Invalid asset history operation.');
  }
  let size = 0;
  const seen = new Set();
  for (const table of step.tables) {
    if (!table || typeof table.file !== 'string' || seen.has(table.file) ||
        !Number.isSafeInteger(table.before) || table.before < 0 ||
        !Number.isSafeInteger(table.after) || table.after < 0) throw new Damage('Invalid table history.');
    seen.add(table.file);
    size += table.before + table.after;
  }
  if (size !== step.size || (data && (data.length !== size || digest(data) !== step.hash))) {
    throw new Damage('Asset history payload has changed.');
  }
}

// Resolve all current files and compare all bytes before changing any plan.
/**
 * @param {Replay} replay
 * @param {Source[]} files
 * @param {Buffer} data
 */
function restore({ step, undo }, files, data) {
  checkPayload(step, data);
  const current = new Map(files.map(file => [file.file, file]));
  if (current.size !== files.length || files.length !== step.tables.length) {
    throw Error('The set of affected tables changed.');
  }
  let offset = 0;
  const changes = step.tables.map(table => {
    const file = current.get(table.file);
    const before = data.subarray(offset, offset + table.before);
    offset += table.before;
    const after = data.subarray(offset, offset + table.after);
    offset += table.after;
    if (!file || !file.before.equals(undo ? after : before)) throw Error('Table changed since this operation: ' + table.file);
    return { file, replacement: undo ? before : after };
  });
  for (const { file, replacement } of changes) file.after = replacement;
}

module.exports = { empty, bindings, byteLength, trim, append, select, advance, capture, Damage, checkPayload, restore };
