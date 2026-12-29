// SPDX-License-Identifier: Apache-2.0
const volume = require('./volume-assets.cjs');
const fs = require('node:fs/promises');
const assets = require('./asset-rename.cjs');
const { contains: inside } = require('./asset-paths.cjs');
const exists = async file => {
  try { await fs.lstat(file); return true; }
  catch (e) { if (e.code === 'ENOENT') return false; throw e; }
};

// VS Code reports a directory once. Its descendants have already travelled
// with it by the time onDidRenameFiles fires.
async function planBatch(index, pairs, external = false) {
  const owners = new Map(), paths = new Set(), changes = new Map();
  for (const cells of index.files.values()) for (const c of cells) {
    const asset = c.assetGroup?.key[1];
    if (!asset) continue;
    paths.add(asset);
    for (const suffix of ['', ...assets.suffixes(c)]) {
      const file = asset + suffix;
      if (!owners.has(file)) owners.set(file, new Map());
      owners.get(file).set(asset, suffix);
    }
  }
  for (const [from, to] of pairs) {
    if (from === to) continue;
    const candidates = owners.get(from);
    if (candidates) {
      if (candidates.size !== 1) throw Error('Ambiguous sidecar ownership.');
      const [[asset, suffix]] = candidates;
      if (!to.endsWith(suffix)) throw Error('Keep the declared sidecar suffix.');
      const destination = to.slice(0, to.length - suffix.length);
      if (changes.has(asset) && changes.get(asset).to !== destination) throw Error('Inconsistent asset and sidecar moves.');
      changes.set(asset, { from: asset, to: destination });
    } else if ([...paths].some(file => inside(from, file))) {
      changes.set(from, { from, to, directory: true });
    }
  }
  if (!changes.size) return;
  const plan = assets.planChanges(index, [...changes.values()], external);
  // A directory may have a sibling metadata file, e.g. Icons.meta.
  // Only follow an existing sibling with a declared suffix.
  for (const change of changes.values()) {
    if (!change.directory) continue;
    const suffixes = new Set();
    for (const cells of index.files.values()) for (const c of cells) {
      if (c.assetGroup && inside(change.from, c.assetGroup.key[1])) {
        for (const suffix of assets.suffixes(c)) suffixes.add(suffix);
      }
    }
    for (const suffix of suffixes) {
      const from = change.from + suffix;
      if (!pairs.has(from) && !await exists(from)) continue;
      if (owners.has(from)) throw Error('Directory sidecar is independently referenced.');
      plan.moves.push({ from, to: change.to + suffix });
    }
  }
  const targets = new Set();
  for (const m of plan.moves) {
    m.native = pairs.has(m.from);
    if ((m.native && pairs.get(m.from) !== m.to) || targets.has(m.to)) throw Error('Conflicting Explorer destinations.');
    targets.add(m.to);
    for (const [from, to] of pairs) {
      if (m.from !== from && (inside(from, m.from) || inside(to, m.to) || inside(m.to, to) ||
          inside(from, m.to) || inside(to, m.from))) {
        throw Error('Overlapping Explorer moves.');
      }
    }
  }
  return { ...plan, explorer: true, external };
}

async function checkNative(moves) {
  for (const m of moves) {
    if (!m.native) continue;
    const actual = await fs.realpath(m.to);
    const current = m.directory ? (await assets.treeStamp(actual)).hash : await assets.stamp(actual);
    if (m.digest && await volume.reader()(actual) !== m.digest) throw Error('Cross-volume content changed: ' + actual);
    if (actual !== m.to || current !== m.original || (!m.caseOnly && await exists(m.from))) {
      throw Error('Moved asset changed: ' + m.to);
    }
  }
}

module.exports = { planBatch, checkNative };
