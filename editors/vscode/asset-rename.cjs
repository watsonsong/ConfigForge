// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs/promises');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const { inside } = require('./project.cjs');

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

function newName(asset, name) {
  if (!name || name === path.basename(asset) || name !== name.trim() ||
      /^[.=+@-]|[\\/:*?"<>|\x00-\x1f]|[. ]$|^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i.test(name) ||
      path.extname(name) !== path.extname(asset)) {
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

function planRename(index, asset, name) {
  const destination = newName(asset, name);
  const suffix = new Set(['']), edits = new Map(), expected = new Map(), entries = new Set();
  const key = c => JSON.stringify([c.file, c.sheet, c.row, c.column, c.rawStart, c.rawEnd]);
  const others = [];
  for (const cells of index.files.values()) for (const c of cells) {
    if (!c.field || c.property || c.anchor) continue;
    if (c.assetGroup?.key[1] !== asset) { others.push(c); continue; }
    if (!c.policy || c.groups.size !== 1 || c.policy.sidecars.some(t => !/^\{path\}[^{}\\/]*$/.test(t))) {
      throw Error('Unsupported sidecar template or conflicting asset binding.');
    }
    for (const s of suffixes(c)) suffix.add(s);
    const replacement = spelling(c.value, asset, name);
    if (Object.hasOwn(c.catalog, replacement) && c.catalog[replacement] !== asset) {
      throw Error('Another asset already resolves as ' + replacement);
    }
    entries.add(c.entry);
    expected.set(address(c), replacement);
    edits.set(key(c), { ...c, replacement });
  }
  if (!edits.size) throw Error('No indexed asset references.');
  const moves = [...suffix].map(s => ({ from: asset + s, to: destination + s }));
  for (const c of others) {
    const other = c.assetGroup?.key[1];
    if (!other && c.kind && c.value && c.value.split(/[\\/]/).pop() === path.basename(asset)) {
      throw Error('Unresolved reference with the same filename: ' + c.value);
    }
    const related = other && [other, ...suffixes(c).map(s => other + s)];
    if (edits.has(key(c)) || (related && moves.some(m => related.includes(m.from) || related.includes(m.to)))) {
      throw Error('Conflicting source or sidecar binding.');
    }
  }
  return { value: path.basename(asset), cells: [...edits.values()], entries, expected, moves, destination };
}

function verify(plan, index) {
  const pending = new Map(plan.expected);
  for (const cells of index.files.values()) for (const c of cells) {
    if (!c.assetGroup) continue;
    const key = address(c);
    if (pending.has(key) && c.value === pending.get(key) && c.assetGroup.key[1] === plan.destination) pending.delete(key);
  }
  if (pending.size) throw Error('Some updated references did not resolve to the renamed asset.');
}

async function stamp(file) {
  const s = await fs.lstat(file, { bigint: true });
  if (!s.isFile() || s.nlink !== 1n) throw Error('Expected an unlinked regular file: ' + file);
  return [s.dev, s.ino, s.size, s.mtimeNs].join(':');
}

async function inspect(root, index, moves) {
  for (const m of moves) {
    const actual = await fs.realpath(m.from);
    if (!inside(root, actual) || index.inputs.has(actual) || index.inputs.has(m.from) || index.inputs.has(m.to)) {
      throw Error('External file or project input: ' + m.from);
    }
    const current = await stamp(m.from);
    if (m.actual && m.actual !== actual) throw Error('Asset path changed during preview.');
    m.actual = actual;
    if (m.original && current !== m.original) throw Error('Asset changed during preview: ' + m.from);
    m.original = current;
    try {
      if (m.from.toLowerCase() !== m.to.toLowerCase()) {
        await fs.lstat(m.to);
      } else if (await stamp(m.to) === current) {
        m.caseOnly = true;
        continue;
      }
      throw Error('Destination already exists: ' + m.to);
    } catch (e) {
      if (e.code !== 'ENOENT') throw e;
    }
  }
}

// Hard links preserve the original inode and fail if a destination appears
// after preview. Use a temporary name for case-only changes on folded volumes.
async function moveAndCheck(moves, check) {
  const history = [];
  async function move(from, to, original) {
    if (await stamp(from) !== original) throw Error('Changed file: ' + from);
    await fs.link(from, to);
    try { await fs.unlink(from); }
    catch (e) {
      await fs.unlink(to);
      throw e;
    }
  }
  try {
    for (const { from, to, original, caseOnly } of moves) {
      let current = from;
      if (caseOnly) {
        current = path.join(path.dirname(from), '.configforge-' + randomUUID());
        await move(from, current, original);
        history.push([current, from, original]);
      }
      await move(current, to, original);
      history.push([to, current, original]);
    }
    await check();
  } catch (error) {
    const recovery = [];
    for (const step of history.reverse()) {
      try { await move(...step); } catch { recovery.push(step[0] + ' → ' + step[1]); }
    }
    if (recovery.length) throw Error(error.message + ' Restore manually: ' + recovery.join(', '));
    throw error;
  }
}

module.exports = { source, newName, planRename, inspect, moveAndCheck, verify };
