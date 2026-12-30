// SPDX-License-Identifier: Apache-2.0
// @ts-check
/**
 * @typedef {{get(name: string): PromiseLike<string|undefined>, store(name: string, value: string): PromiseLike<void>}} Secrets
 * @typedef {{file: string, encrypt: boolean, secrets: Secrets, secret?: Buffer, assertLock?: () => Promise<void>}} Store
 */
const fs = require('node:fs/promises');
const path = require('node:path');
const { createCipheriv, createDecipheriv, randomBytes, randomUUID } = require('node:crypto');

class InvalidPayload extends Error {}

const magic = Buffer.from('CFH2');
const overhead = magic.length + 12 + 16;
const day = 86400000;
const defaults = { steps: 24, bytes: 64 * 1024 * 1024, age: 30 * day };
const uuid = /^[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12}$/;
/** @param {Store} state */
const group = state => path.basename(state.file, '.json');

/** @param {{get(name:string):unknown}} settings */
function limits(settings) {
  /**
   * @param {string} name
   * @param {number} fallback
   * @param {number} max
   */
  function value(name, fallback, max) {
    const n = settings.get('assets.workspaceHistory' + name);
    return typeof n === 'number' && Number.isSafeInteger(n) && n >= 1 && n <= max ? n : fallback;
  }
  return { steps: value('MaxSteps', 24, 128), bytes: value('MaxMiB', 64, 256) * 1024 * 1024,
    age: value('RetentionDays', 30, 365) * day };
}

/** @param {Store} state */
const secretName = state => 'workspace-history-v2.' + group(state);
/**
 * @param {Store} state
 * @param {boolean} create
 */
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

/**
 * @param {Store} state
 * @param {string} purpose
 * @param {Buffer} data
 */
function seal(state, purpose, data) {
  if (!state.secret) throw Error('Workspace history is locked.');
  const nonce = randomBytes(12);
  const cipher = createCipheriv('aes-256-gcm', state.secret, nonce);
  cipher.setAAD(Buffer.from(JSON.stringify(['CFH2', group(state), purpose])));
  return Buffer.concat([magic, nonce, cipher.update(data), cipher.final(), cipher.getAuthTag()]);
}

/**
 * @param {Store} state
 * @param {string} purpose
 * @param {Buffer} data
 */
function open(state, purpose, data) {
  if (data.length < overhead || !data.subarray(0, 4).equals(magic)) throw new InvalidPayload('Invalid workspace history format.');
  if (!state.secret) throw Error('Workspace history is locked.');
  const decipher = createDecipheriv('aes-256-gcm', state.secret, data.subarray(4, 16), { authTagLength: 16 });
  decipher.setAAD(Buffer.from(JSON.stringify(['CFH2', group(state), purpose])));
  decipher.setAuthTag(data.subarray(-16));
  try { return Buffer.concat([decipher.update(data.subarray(16, -16)), decipher.final()]); }
  catch { throw new InvalidPayload('Workspace history authentication failed. Check the profile and history files.'); }
}

/**
 * @param {string} file
 * @param {number} max
 */
async function read(file, max) {
  const stat = await fs.lstat(file).catch(e => { if (e.code !== 'ENOENT') throw e; });
  if (!stat) return;
  if (!stat.isFile() || stat.nlink !== 1 || stat.size > max) throw Error('Unsafe or oversized workspace history file.');
  return fs.readFile(file);
}

/**
 * @param {string} file
 * @param {Buffer} bytes
 * @param {Store['assertLock']} check
 */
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

/**
 * @param {Store} state
 * @param {string|undefined} json
 */
async function save(state, json) {
  const file = state.file, backup = file + '.recovery';
  await fs.mkdir(path.dirname(file), { recursive: true, mode: 0o700 });
  await state.assertLock?.();
  const bytes = json && (state.encrypt ? seal(state, 'snapshot', Buffer.from(json)) : Buffer.from(json));
  // Invalidate the prior generation first. A crash can leave a missing
  // mirror, but cannot make an older cursor look like the current one.
  await fs.rm(backup, { force: true });
  if (!bytes) return fs.rm(file, { force: true });
  await atomic(file, bytes, state.assertLock);
  if (state.encrypt) {
    await atomic(backup, bytes, state.assertLock).catch(e => console.warn('ConfigForge history mirror:', e.message));
  }
}

/** @param {Store} state */
async function load(state) {
  const file = state.file, backup = file + '.recovery', max = 4 * 1024 * 1024 + overhead;
  let primaryError, mirrorError;
  const primary = await read(file, max).catch(e => { primaryError = e; return undefined; });
  const mirror = await read(backup, max).catch(e => { mirrorError = e; return undefined; });
  if (!primary && !mirror && (primaryError || mirrorError)) throw primaryError || mirrorError;
  const sealed = primary?.subarray(0, 4).equals(magic);
  const encrypted = sealed || !!mirror || !!mirrorError;
  if (primary && !sealed) {
    // A valid plaintext index must not be overwritten by an unrelated mirror.
    let snapshot;
    try { snapshot = JSON.parse(primary.toString('utf8')); }
    catch {
      if (!mirror) throw new InvalidPayload('Invalid workspace snapshot format. Back up the files before clearing history.');
    }
    if (snapshot !== undefined) {
      if (encrypted || !Array.isArray(snapshot?.items) || Object.hasOwn(snapshot, 'history')) {
        throw new InvalidPayload('Unsupported workspace snapshot or plaintext history. Back up the files before clearing history.');
      }
      if (state.encrypt) await unlock(state, true);
      return { snapshot };
    }
  }
  if (encrypted || state.encrypt) await unlock(state, !encrypted);
  if (!primary && !mirror) return {};
  /** @param {Buffer} bytes */
  const decode = bytes => JSON.parse(open(state, 'snapshot', bytes).toString('utf8'));
  let snapshot;
  try {
    if (!primary) throw new InvalidPayload('Missing workspace history snapshot.');
    snapshot = decode(primary);
  }
  catch (error) {
    if (!mirror) throw error;
    snapshot = decode(mirror);
    await atomic(file, mirror, state.assertLock);
    return { snapshot, encrypted: true, recovered: true };
  }
  if (!mirror?.equals(primary)) await atomic(backup, primary, state.assertLock);
  return { snapshot, encrypted: true };
}

/** @param {Store} state */
async function sweep(state) {
  const base = path.basename(state.file);
  for (const name of await fs.readdir(path.dirname(state.file)).catch(e => { if (e.code !== 'ENOENT') throw e; return []; })) {
    if (name.startsWith(base + '.') && uuid.test(name.slice(base.length + 1).replace(/^recovery\./, ''))) {
      await fs.unlink(path.join(path.dirname(state.file), name));
    }
  }
}

module.exports = { InvalidPayload, defaults, limits, uuid, overhead, seal, open, load, save, sweep, secretName };
