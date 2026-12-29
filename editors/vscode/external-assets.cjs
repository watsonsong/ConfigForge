// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs/promises');
const path = require('node:path');
const volume = require('./volume-assets.cjs');
const assets = require('./asset-rename.cjs');
const { contains, owner } = require('./asset-paths.cjs');

const binding = c => JSON.stringify([c.entry, c.target, c.kind, c.value]);
async function identify(file) {
  try {
    const s = await fs.lstat(file, { bigint: true });
    if (s.ino === 0n || (!s.isDirectory() && (!s.isFile() || s.nlink !== 1n))) return;
    const id = [s.dev, s.ino, s.birthtimeNs].join(':');
    return s.isDirectory() ? 'd:' + id : ['f', id, s.size, s.mtimeNs].join(':');
  } catch (e) {
    if (e.code !== 'ENOENT' && e.code !== 'ENOTDIR') throw e;
  }
}

function safe(root, file) {
  const base = owner(root, file);
  return base && !path.relative(base, file).split(path.sep).some(p => p.toLowerCase() === '.git');
}

// Persist identities and logical bindings only, never CSV or workbook contents.
async function capture(root, index, revision) {
  const roots = [...index.assetRoots].map(r => path.resolve(r)).filter(r => safe(root, r));
  const bindings = new Map(), names = new Map();
  for (const cells of index.files.values()) for (const c of cells) {
    const file = c.assetGroup?.key[1];
    if (!file || !safe(root, file)) continue;
    const base = roots.filter(r => contains(r, file)).sort((a, b) => b.length - a.length)[0];
    if (!base) continue;
    bindings.set(binding(c), file);
    const suffixes = assets.suffixes(c).filter(s => !/[\\/:{}]/.test(s));
    for (let current = file; current !== base && contains(base, current); current = path.dirname(current)) {
      names.set(current, true);
      for (const suffix of suffixes) {
        const sidecar = current + suffix;
        if (!names.has(sidecar)) names.set(sidecar, current === file);
      }
      if (path.dirname(current) === current) break;
    }
  }
  const items = [];
  for (const [name, required] of names) {
    const id = await identify(name);
    if (!id && !required) continue;
    if (!id || await fs.realpath(name) !== name) throw Error('Cannot track linked or missing asset: ' + name);
    items.push([name, id]);
  }
  const snapshot = { root, roots, revision, items, bindings: [...bindings] };
  if (items.length) {
    try { snapshot.volume = await volume.baseline(roots, items); }
    catch (error) { console.warn('ConfigForge cross-volume tracking unavailable:', error.message); }
  }
  return snapshot;
}

// File watchers can coalesce events or report only a parent directory.
// Search for missing identities, never infer a move from similar names.
async function detect(snapshot) {
  const { root, roots, items } = snapshot;
  let changed = false;
  const missing = new Map(), pairs = new Map();
  for (const [name, id] of items) {
    const current = await identify(name);
    if (current && await fs.realpath(name) === name) {
      if (current !== id) changed = true;
      continue;
    }
    changed = true;
    missing.set(id, name);
  }
  if (!missing.size) return { pairs, changed };
  let budget = 50000;
  const seen = new Set();
  async function visit(dir) {
    if (seen.has(dir) || !safe(root, dir) || !missing.size) return;
    seen.add(dir);
    if (!(await identify(dir))?.startsWith('d:') || await fs.realpath(dir) !== dir) return;
    for (const entry of await fs.readdir(dir, { withFileTypes: true })) {
      if (!missing.size) break;
      if (--budget < 0) throw Error('External asset scan exceeded 50000 entries.');
      if (entry.isSymbolicLink() || entry.name.toLowerCase() === '.git') continue;
      const file = path.join(dir, entry.name);
      const id = await identify(file);
      if (missing.has(id)) {
        pairs.set(missing.get(id), file);
        missing.delete(id);
      }
      if (entry.isDirectory()) await visit(file);
    }
  }
  for (const dir of roots) await visit(dir);
  if (missing.size && snapshot.volume) await volume.match(snapshot, missing, pairs, identify);
  if (!pairs.size) throw Error('Missing asset or sidecar. No matching file identity in the configured roots.');
  if (missing.size) throw Error('Some files are missing or changed. Cannot safely match the whole external move.');
  const dirs = items.filter(([name, id]) => id.startsWith('d:') && pairs.has(name));
  for (const [dir] of dirs.sort(([a], [b]) => a.length - b.length)) {
    if (!pairs.has(dir)) continue;
    for (const [file, to] of pairs) {
      if (file === dir || !contains(dir, file)) continue;
      if (to !== path.join(pairs.get(dir), path.relative(dir, file))) throw Error('Overlapping external moves.');
      pairs.delete(file);
    }
  }
  return { pairs, changed };
}

async function inspect(snapshot, plan, pairs) {
  const known = new Map(snapshot.items), hashes = new Map(snapshot.volume?.hashes);
  if (pairs.size !== plan.moves.filter(m => m.native).length) throw Error('Unmatched external sidecar move.');
  for (const m of plan.moves) {
    const file = m.native ? m.to : m.from;
    if (!known.has(m.from) || !safe(snapshot.root, file) || !safe(snapshot.root, m.to) ||
        await fs.realpath(file) !== file) {
      throw Error('External asset identity changed: ' + file);
    }
    const id = await identify(file);
    if (!id) throw Error('Missing asset: ' + file);
    if (id !== known.get(m.from)) {
      if (!m.native || volume.device(id) === volume.device(known.get(m.from)) || !hashes.has(m.from)) {
        throw Error('External asset identity changed: ' + file);
      }
      m.digest = hashes.get(m.from);
      plan.crossVolume = true;
    }
    if (m.native && pairs.get(m.from) !== m.to) throw Error('Unexpected external move.');
    if (m.directory) {
      const tree = await assets.treeStamp(file);
      m.original = tree.hash;
      m.count = tree.count;
    } else m.original = await assets.stamp(file);
    m.caseOnly = m.from.toLowerCase() === m.to.toLowerCase() && await identify(m.from) === known.get(m.from);
  }
}

module.exports = { binding, capture, detect, inspect };
