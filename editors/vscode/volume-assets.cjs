// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs/promises');
const path = require('node:path');
const { createHash } = require('node:crypto');

const hash = () => createHash('sha256');
const key = file => hash().update(file).digest('base64url').slice(0, 22);
const device = id => id.split(':')[1];

async function fileHash(file) {
  const h = hash();
  const handle = await fs.open(file, fs.constants.O_RDONLY | (fs.constants.O_NOFOLLOW || 0));
  try {
    const stat = await handle.stat();
    if (!stat.isFile() || stat.nlink !== 1) throw Error('Not a regular asset: ' + file);
    for await (const chunk of handle.createReadStream({ autoClose: false })) h.update(chunk);
    return h.digest('hex');
  } finally { await handle.close(); }
}

// Hash a directory independently of inode numbers and timestamps. Include
// unreferenced files and empty directories so partial copies never qualify.
function reader() {
  const cache = new Map();
  let left = 50000;
  async function digest(file) {
    if (cache.has(file)) return cache.get(file);
    if (--left < 0) throw Error('Asset digest limit exceeded.');
    const stat = await fs.lstat(file, { bigint: true });
    let value;
    if (stat.isDirectory()) {
      const h = hash();
      for (const name of (await fs.readdir(file)).sort()) {
        if (name.toLowerCase() === '.git') throw Error('Protected directory: ' + file);
        h.update(JSON.stringify([name, await digest(path.join(file, name))]));
      }
      value = 'd:' + h.digest('hex');
    } else if (stat.isFile() && stat.nlink === 1n) {
      value = 'f:' + await fileHash(file);
    } else throw Error('Linked or unsupported asset: ' + file);
    const after = await fs.lstat(file, { bigint: true });
    if (['dev', 'ino', 'mtimeNs', 'ctimeNs', 'size'].some(k => after[k] !== stat[k])) throw Error('Changed asset: ' + file);
    cache.set(file, value);
    return value;
  }
  return digest;
}

async function inventory(roots, visit) {
  const seen = new Set();
  async function walk(dir) {
    if (await fs.realpath(dir) !== dir) return;
    for (const entry of await fs.readdir(dir, { withFileTypes: true })) {
      const file = path.join(dir, entry.name);
      if (seen.has(file) || entry.name.toLowerCase() === '.git') continue;
      if (seen.size >= 50000) throw Error('External asset scan exceeded 50000 entries.');
      seen.add(file);
      if (!entry.isSymbolicLink()) {
        await visit?.(file, entry);
        if (entry.isDirectory()) await walk(file);
      }
    }
  }
  for (const dir of roots) {
    if ((await fs.lstat(dir).catch(e => { if (e.code !== 'ENOENT') throw e; }))?.isDirectory()) await walk(dir);
  }
  if (!visit) return [...seen].map(key);
}

async function baseline(roots, items) {
  const digest = reader(), hashes = [];
  for (const [file] of items) hashes.push([file, await digest(file)]);
  return { hashes, paths: await inventory(roots) };
}

async function match(snapshot, missing, pairs, identify) {
  const { roots, volume } = snapshot;
  const old = new Set(volume.paths), hashes = new Map(volume.hashes);
  // Compare only the outer directory of a move. Its digest covers every
  // descendant, including otherwise ambiguous identical metadata files.
  const ids = new Map(snapshot.items), candidates = new Map(), digest = reader();
  const groups = new Map(), sizes = new Set(), byHash = new Map();
  const shape = (file, id) => id[0] === 'd' ? 'd' : path.extname(file) + ':' + id.split(':')[4];
  const pending = new Set(missing.values());
  for (const [id, file] of missing) {
    let from = file;
    while (path.dirname(from) !== from && pending.has(path.dirname(from))) from = path.dirname(from);
    if (!groups.has(from)) groups.set(from, []);
    groups.get(from).push(id);
  }
  for (const from of groups.keys()) {
    sizes.add(shape(from, ids.get(from)));
    const hash = hashes.get(from);
    if (!byHash.has(hash)) byHash.set(hash, []);
    byHash.get(hash).push(from);
    // An unmounted source volume must not look like a mass deletion.
    const parent = await identify(path.dirname(from));
    if (!parent || device(parent) !== device(ids.get(from))) throw Error('Source volume unavailable: ' + from);
    candidates.set(from, []);
  }
  await inventory(roots, async (file, entry) => {
    if (old.has(key(file)) || (!entry.isFile() && !entry.isDirectory())) return;
    const id = await identify(file);
    if (!id || !sizes.has(shape(file, id))) return;
    for (const from of byHash.get(await digest(file)) || []) {
      const prior = ids.get(from);
      if (device(prior) !== device(id) && shape(from, prior) === shape(file, id)) candidates.get(from).push(file);
    }
  });
  const used = new Set(pairs.values());
  for (const [from, options] of candidates) {
    if (!options.length) continue;
    if (options.length !== 1 || used.has(options[0])) throw Error('Ambiguous cross-volume move: ' + from);
    const [to] = options;
    used.add(to);
    pairs.set(from, to);
    for (const id of groups.get(from)) missing.delete(id);
  }
}

module.exports = { baseline, match, reader, fileHash, device };
