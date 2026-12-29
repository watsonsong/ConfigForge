// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs/promises');
const path = require('node:path');
const { createCipheriv, createDecipheriv, randomBytes, randomUUID } = require('node:crypto');

const magic = Buffer.from('CFH2');
const overhead = magic.length + 12 + 16;
const day = 86400000;
const defaults = { steps: 24, bytes: 64 * 1024 * 1024, age: 30 * day };
const uuid = /^[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12}$/;
const group = state => path.basename(state.file, '.json');

function limits(settings) {
  function value(name, fallback, max) {
    const n = settings.get('assets.workspaceHistory' + name);
    return Number.isSafeInteger(n) && n >= 1 && n <= max ? n : fallback;
  }
  return { steps: value('MaxSteps', 24, 128), bytes: value('MaxMiB', 64, 256) * 1024 * 1024,
    age: value('RetentionDays', 30, 365) * day };
}

// Keep only a contiguous range reachable from the current cursor. Removing
// an undo step cuts off all earlier undos, and vice versa for redo.
function trim(history, policy = defaults, now = Date.now(), invalid = new Set()) {
  const { cursor, steps } = history;
  if (!Array.isArray(steps) || !Number.isInteger(cursor) || cursor < 0 || cursor > steps.length ||
      steps.length > 129) throw Error('Invalid workspace history cursor.');
  let first = 0, end = steps.length;
  for (const [i, step] of steps.entries()) {
    if (invalid.has(step.id) || !Number.isSafeInteger(step.size) || step.size < 0 ||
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

const secretName = state => 'workspace-history-v2.' + group(state);
async function unlock(state, create) {
  const name = secretName(state);
  let value;
  try {
    value = await state.secrets.get(name);
    if (value === undefined && create) {
      const generated = randomBytes(32).toString('base64');
      await state.secrets.store(name, generated);
      value = await state.secrets.get(name);
      if (value !== generated) throw Error();
    }
  } catch {
    throw Error('VS Code secret storage unavailable. Workspace history was not updated.');
  }
  if (!value || Buffer.from(value, 'base64').length !== 32) {
    throw Error('Missing workspace history key. Restore the original VS Code profile or clear this group’s history.');
  }
  state.secret = Buffer.from(value, 'base64');
}

function seal(state, purpose, data) {
  const nonce = randomBytes(12);
  const cipher = createCipheriv('aes-256-gcm', state.secret, nonce);
  cipher.setAAD(Buffer.from(JSON.stringify(['CFH2', group(state), purpose])));
  return Buffer.concat([magic, nonce, cipher.update(data), cipher.final(), cipher.getAuthTag()]);
}

function open(state, purpose, data) {
  if (data.length < overhead || !data.subarray(0, 4).equals(magic)) throw Error('Invalid workspace history format.');
  const decipher = createDecipheriv('aes-256-gcm', state.secret, data.subarray(4, 16), { authTagLength: 16 });
  decipher.setAAD(Buffer.from(JSON.stringify(['CFH2', group(state), purpose])));
  decipher.setAuthTag(data.subarray(-16));
  try { return Buffer.concat([decipher.update(data.subarray(16, -16)), decipher.final()]); }
  catch { throw Error('Workspace history authentication failed. Check the profile and history files.'); }
}

async function read(file, max) {
  const stat = await fs.lstat(file).catch(e => { if (e.code !== 'ENOENT') throw e; });
  if (!stat) return;
  if (!stat.isFile() || stat.nlink !== 1 || stat.size > max) throw Error('Unsafe or oversized workspace history file.');
  return fs.readFile(file);
}

async function atomic(file, bytes, check) {
  const tmp = file + '.' + randomUUID();
  const handle = await fs.open(tmp, 'wx', 0o600);
  try {
    try { await handle.writeFile(bytes); await handle.sync(); }
    finally { await handle.close(); }
    await check?.();
    await fs.rename(tmp, file);
  } catch (error) {
    await fs.rm(tmp, { force: true });
    throw error;
  }
}

async function save(state, json) {
  const file = state.file, backup = file + '.recovery';
  await fs.mkdir(path.dirname(file), { recursive: true, mode: 0o700 });
  await state.assertLock?.();
  // Invalidate the prior generation first. A crash can leave a missing
  // mirror, but cannot make an older cursor look like the current one.
  await fs.rm(backup, { force: true });
  if (!json) return fs.rm(file, { force: true });
  const bytes = state.encrypt ? seal(state, 'snapshot', Buffer.from(json)) : Buffer.from(json);
  await atomic(file, bytes, state.assertLock);
  if (state.encrypt) {
    await atomic(backup, bytes, state.assertLock).catch(e => console.warn('ConfigForge history mirror:', e.message));
  }
}

async function load(state) {
  const file = state.file, backup = file + '.recovery', max = 4 * 1024 * 1024 + overhead;
  let primaryError, mirrorError;
  const primary = await read(file, max).catch(e => { primaryError = e; });
  const mirror = await read(backup, max).catch(e => { mirrorError = e; });
  if (!primary && !mirror && (primaryError || mirrorError)) throw primaryError || mirrorError;
  const encrypted = primary?.subarray(0, 4).equals(magic) || !!mirror || !!mirrorError;
  if (encrypted || state.encrypt) await unlock(state, !encrypted);
  if (!primary && !mirror) return {};
  if (!encrypted) return { snapshot: JSON.parse(primary), legacy: state.encrypt };
  const decode = bytes => JSON.parse(open(state, 'snapshot', bytes));
  let snapshot;
  try { snapshot = decode(primary || Buffer.alloc(0)); }
  catch (error) {
    if (!mirror) throw error;
    snapshot = decode(mirror);
    await atomic(file, mirror, state.assertLock);
    return { snapshot, encrypted: true, recovered: true };
  }
  if (!mirror?.equals(primary)) await atomic(backup, primary, state.assertLock);
  return { snapshot, encrypted: true };
}

async function sweep(state) {
  const base = path.basename(state.file);
  for (const name of await fs.readdir(path.dirname(state.file)).catch(e => { if (e.code !== 'ENOENT') throw e; return []; })) {
    if (name.startsWith(base + '.') && uuid.test(name.slice(base.length + 1).replace(/^recovery\./, ''))) {
      await fs.unlink(path.join(path.dirname(state.file), name));
    }
  }
}

module.exports = { defaults, limits, trim, uuid, overhead, seal, open, load, save, sweep, secretName };
