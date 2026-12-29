// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs/promises');
const { fileHash } = require('./volume-assets.cjs');
const path = require('node:path');
const { createHash, randomUUID } = require('node:crypto');
const { contains: inside, owner, relocate } = require('./asset-paths.cjs');

function suffixes(c) {
  return (c.policy?.sidecars || []).filter(t => t.startsWith('{path}')).map(t => t.slice(6)).filter(Boolean);
}

function source(index, file, selection) {
  const matches = new Set();
  for (const cells of index.files.values()) for (const c of cells) {
    const asset = c.assetGroup?.key[1];
    if (!asset) continue;
    if (asset === file || selection.includes(c) || suffixes(c).some(s => asset + s === file)) matches.add(asset);
  }
  if (matches.size !== 1) throw Error('Select one indexed asset, its required sidecar or a bound asset reference.');
  return [...matches][0];
}

function newName(asset, name, directory = false) {
  if (!name || name === path.basename(asset) || name !== name.trim() ||
      /^[.=+@-]|[\\/:*?"<>|\x00-\x1f]|[. ]$|^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i.test(name) ||
      (!directory && path.extname(name) !== path.extname(asset))) {
    if (directory) throw Error('Enter a different directory name without path separators.');
    throw Error('Enter a different filename in the same directory, keeping the extension.');
  }
  return path.join(path.dirname(asset), name);
}

function spelling(value, asset, name) {
  const start = Math.max(value.lastIndexOf('/'), value.lastIndexOf('\\')) + 1;
  const leaf = value.slice(start);
  if (leaf === path.basename(asset)) return value.slice(0, start) + name;
  if (leaf === path.parse(asset).name) return value.slice(0, start) + path.parse(name).name;
  throw Error('Unsupported asset spelling: ' + value);
}

function address(c) {
  return JSON.stringify([c.entry, c.target, c.table, c.file, c.sheet, c.row, c.column, c.field]);
}

function planRename(index, asset, name, { directory = false, folder } = {}) {
  const destination = folder ? path.join(folder, path.basename(asset)) : newName(asset, name, directory);
  if (folder && (!path.isAbsolute(folder) || destination === asset)) throw Error('Select another destination folder.');
  const plan = planChanges(index, [{ from: asset, to: destination, directory }]);
  return { ...plan, value: path.basename(asset), destination };
}

// Merge all selected assets before patching. Multiple references in one
// JSON cell must be written together, using offsets in the original string.
function planChanges(index, changes, external = false) {
  const edits = new Map(), expected = new Map(), entries = new Set();
  const key = c => JSON.stringify([c.file, c.sheet, c.row, c.column, c.rawStart, c.rawEnd]);
  const others = [], filenames = new Set(), moves = new Map();
  function add(move) {
    const existing = moves.get(move.from);
    if (existing && existing.to !== move.to) throw Error('Conflicting sidecar destinations.');
    moves.set(move.from, move);
  }
  for (const change of changes) {
    const { from, to, directory } = change;
    if (!directory && path.extname(from) !== path.extname(to)) throw Error('Keep the asset extension.');
    if (directory) {
      for (const file of [...index.inputs, ...index.assetRoots]) {
        if (inside(from, file) || inside(to, file)) throw Error('Cannot rename a configured root or a directory containing project inputs.');
      }
    }
    add(change);
  }
  const matched = new Set();
  const direct = new Map(changes.filter(m => !m.directory).map(m => [m.from, m]));
  const directories = changes.filter(m => m.directory);
  for (const cells of index.files.values()) for (const c of cells) {
    if (!c.field || c.property || c.anchor) continue;
    const from = c.assetGroup?.key[1];
    const matches = from && directories.filter(m => inside(m.from, from));
    if (from && direct.has(from)) matches.push(direct.get(from));
    if (!matches?.length) { others.push(c); continue; }
    if (matches.length !== 1 || !c.policy || c.groups.size !== 1 || c.policy.sidecars.some(t => !/^\{path\}[^{}\\/:]*$/.test(t))) {
      throw Error('Unsupported sidecar template or conflicting asset binding.');
    }
    const [change] = matches;
    matched.add(change);
    const to = change.directory ? path.join(change.to, path.relative(change.from, from)) : change.to;
    if (external && c.currentAsset && c.currentAsset !== to) {
      throw Error('Reference now resolves to a different asset: ' + c.value);
    }
    if (!change.directory) for (const s of suffixes(c)) add({ from: from + s, to: to + s });
    filenames.add(path.basename(from));
    const replacement = !change.directory && path.dirname(from) === path.dirname(to)
      ? spelling(c.value, from, path.basename(to)) : relocate(c.value, c.policy, from, to);
    if (Object.hasOwn(c.catalog, replacement) && c.catalog[replacement] !== from && !(external && c.catalog[replacement] === to)) {
      throw Error('Another asset already resolves as ' + replacement);
    }
    if (edits.has(key(c)) && edits.get(key(c)).replacement !== replacement) throw Error('Conflicting target spellings.');
    entries.add(c.entry);
    expected.set(address(c), { value: replacement, file: to });
    edits.set(key(c), { ...c, replacement });
  }
  if (!edits.size || matched.size !== changes.length) throw Error('No indexed asset references.');
  const destinations = new Set([...moves.values()].map(m => m.to));
  if (destinations.size !== moves.size) throw Error('Duplicate asset destination.');
  for (const c of others) {
    const other = c.assetGroup?.key[1];
    if (!other && c.kind && c.value && filenames.has(c.value.split(/[\\/]/).pop())) {
      throw Error('Unresolved reference with the same filename: ' + c.value);
    }
    const related = other && [other, ...suffixes(c).map(s => other + s)];
    if (edits.has(key(c)) || related?.some(file => moves.has(file) || destinations.has(file))) {
      throw Error('Conflicting source or sidecar binding.');
    }
    if (other) {
      entries.add(c.entry);
      expected.set(address(c), { value: c.value, file: other });
    }
  }
  const cells = [...edits.values()].filter(c => c.replacement !== c.value);
  return { cells, unchanged: edits.size - cells.length, entries, expected, moves: [...moves.values()] };
}

function verify(plan, index) {
  const pending = new Map(plan.expected);
  for (const cells of index.files.values()) for (const c of cells) {
    if (!c.assetGroup) continue;
    const key = address(c), expected = pending.get(key);
    if (expected && c.value === expected.value && c.assetGroup.key[1] === expected.file) pending.delete(key);
  }
  if (pending.size) throw Error('Some references did not resolve to the expected assets.');
}

async function stamp(file) {
  const s = await fs.lstat(file, { bigint: true });
  if (!s.isFile() || s.nlink !== 1n) throw Error('Expected an unlinked regular file: ' + file);
  return [s.dev, s.ino, s.size, s.mtimeNs].join(':');
}

async function treeStamp(dir) {
  const hash = createHash('sha256');
  let count = 0;
  async function visit(folder) {
    const stat = await fs.lstat(folder, { bigint: true });
    if (!stat.isDirectory()) throw Error('Expected a local directory: ' + folder);
    hash.update(JSON.stringify([path.relative(dir, folder), String(stat.dev), String(stat.ino)]));
    for (const item of (await fs.readdir(folder, { withFileTypes: true })).sort((a,b) => a.name.localeCompare(b.name))) {
      const file = path.join(folder, item.name);
      if (item.isSymbolicLink() || item.name.toLowerCase() === '.git') throw Error('Linked or protected path: ' + file);
      if (item.isDirectory()) await visit(file);
      else {
        count++;
        hash.update(JSON.stringify([path.relative(dir, file), await stamp(file)]));
      }
    }
  }
  await visit(dir);
  return { hash: hash.digest('hex'), count };
}

async function absent(file) {
  try { await fs.lstat(file); }
  catch (e) { if (e.code === 'ENOENT') return; throw e; }
  throw Error('Destination already exists: ' + file);
}

async function inspect(root, index, moves, external = false) {
  for (const m of moves) {
    const actual = await fs.realpath(m.from);
    const parent = await fs.realpath(path.dirname(m.to));
    const destination = owner(root, m.to);
    if (!destination || actual !== path.normalize(m.from) || !owner(root, actual) || !inside(destination, parent) || parent !== path.dirname(m.to) ||
        path.relative(destination, m.to).split(path.sep).some(part => part.toLowerCase() === '.git') ||
        index.inputs.has(actual) || index.inputs.has(m.from) || index.inputs.has(m.to)) {
      throw Error('External, aliased or protected path: ' + m.to);
    }
    const parentStat = await fs.stat(parent, { bigint: true });
    const parentId = [parentStat.dev, parentStat.ino].join(':');
    if (m.parentId && m.parentId !== parentId) throw Error('Destination folder changed during preview.');
    m.parentId = parentId;
    m.transfer = parentStat.dev !== (await fs.stat(actual, { bigint: true })).dev;
    if (m.transfer && (!external || (m.directory && !m.replay))) throw Error('Move within the same filesystem.');
    const tree = m.directory && await treeStamp(m.from);
    const current = tree ? tree.hash : await stamp(m.from);
    if (tree) m.count = tree.count;
    if (m.actual && m.actual !== actual) throw Error('Asset path changed during preview.');
    m.actual = actual;
    if (m.original && current !== m.original) throw Error('Asset changed during preview: ' + m.from);
    m.original = current;
    m.caseOnly = false;
    if (m.from.toLowerCase() === m.to.toLowerCase()) {
      const other = await fs.lstat(m.to).catch(e => { if (e.code !== 'ENOENT') throw e; });
      const source = await fs.lstat(m.from);
      if (other && other.dev === source.dev && other.ino === source.ino) {
        m.caseOnly = true;
        continue;
      }
    }
    await absent(m.to);
  }
}

// The original stays intact until the exclusive copy is verified. Reverse
// transfers use the new stamp, since a copy has a different device and inode.
async function transfer(from, to, original) {
  if (await stamp(from) !== original) throw Error('Changed file: ' + from);
  const digest = await fileHash(from);
  await fs.copyFile(from, to, fs.constants.COPYFILE_EXCL);
  const copied = await stamp(to);
  try {
    if (await fileHash(to) !== digest || await stamp(to) !== copied || await stamp(from) !== original) {
      throw Error('Cross-volume copy changed: ' + to);
    }
    await fs.unlink(from);
    return copied;
  } catch (error) {
    if (await stamp(to) !== copied) throw Error(error.message + ' Inspect manually: ' + to);
    await fs.unlink(to);
    throw error;
  }
}

// Cross-device history replay cannot rename a directory atomically. Journal
// every exclusive creation and verified transfer. Only remove empty folders.
async function transferTree(from, to, original, history) {
  const entries = [];
  async function collect(dir, target) {
    const stat = await fs.lstat(dir);
    if (!stat.isDirectory() || await fs.realpath(dir) !== dir) throw Error('Directory changed: ' + dir);
    const mode = stat.mode & 0o777;
    entries.push({ create: target, mode });
    for (const item of await fs.readdir(dir, { withFileTypes: true })) {
      const file = path.join(dir, item.name), dest = path.join(target, item.name);
      if (item.isDirectory()) await collect(file, dest);
      else entries.push({ file, dest, stamp: await stamp(file) });
    }
    entries.push({ remove: dir, mode });
  }
  await collect(from, to);
  if ((await treeStamp(from)).hash !== original) throw Error('Directory contents changed: ' + from);
  for (const entry of entries) {
    const { create, remove, mode, file, dest } = entry;
    if (create) {
      await fs.mkdir(create, { mode });
      history.push({ path: create, rollback: () => fs.rmdir(create) });
    } else if (remove) {
      await fs.rmdir(remove);
      history.push({ path: remove, rollback: () => fs.mkdir(remove, { mode }) });
    } else {
      const copied = await transfer(file, dest, entry.stamp);
      history.push({ path: dest, rollback: () => transfer(dest, file, copied) });
    }
  }
}

async function moveAndCheck(moves, check) {
  const history = [];
  async function move(from, to, original, directory, cross) {
    if (cross) return transfer(from, to, original);
    if (directory) {
      if ((await treeStamp(from)).hash !== original) throw Error('Directory contents changed: ' + from);
      await absent(to);
      await fs.rename(from, to);
      return;
    }
    if (await stamp(from) !== original) throw Error('Changed file: ' + from);
    await fs.link(from, to);
    try { await fs.unlink(from); }
    catch (e) {
      await fs.unlink(to);
      throw e;
    }
  }
  try {
    for (const { from, to, original, caseOnly, directory, transfer: cross } of moves) {
      if (cross && directory) {
        await transferTree(from, to, original, history);
        continue;
      }
      let current = from;
      if (caseOnly) {
        current = path.join(path.dirname(from), '.configforge-' + randomUUID());
        await move(from, current, original, directory);
        history.push([current, from, original, directory]);
      }
      const copied = await move(current, to, original, directory, cross);
      history.push([to, current, copied || original, directory, cross]);
    }
    await check();
  } catch (error) {
    const recovery = [];
    for (const step of history.reverse()) {
      try {
        if (step.rollback) await step.rollback();
        else await move(...step);
      } catch { recovery.push(step.path || step[0] + ' → ' + step[1]); }
    }
    if (recovery.length) throw Error(error.message + ' Restore manually: ' + recovery.join(', '));
    throw error;
  }
}

module.exports = { address, planChanges, suffixes, stamp, treeStamp, absent, source, newName, planRename, inspect, moveAndCheck, verify };
