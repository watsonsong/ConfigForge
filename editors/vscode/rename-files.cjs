// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs/promises');
const { owner } = require('./asset-paths.cjs');
const { randomUUID } = require('node:crypto');
const { replacement } = require('./records.cjs');
const { insertElement } = require('./elements.cjs');
const { rewrite } = require('./workbook.cjs');

function identity(cell) {
  return [...(cell.groups || [])].filter(g => ['key', 'asset', 'enum'].includes(g.key[0]));
}

// Follow shared physical cells across target views. Equal values in disjoint
// sources must remain independent, even if their table names are identical.
function occurrence(cell) {
  const { uri, range } = cell.location;
  return JSON.stringify([uri.toString(), range]);
}

function expand(index, selected) {
  const pending = new Set(selected);
  const visited = new Set(), occurrences = new Map();
  for (const cells of index.files.values()) for (const c of cells) {
    if (c.anchor || c.property || !c.value) continue;
    const id = occurrence(c);
    if (!occurrences.has(id)) occurrences.set(id, []);
    occurrences.get(id).push(c);
  }
  for (const c of pending) for (const group of identity(c)) {
    if (visited.has(group)) continue;
    visited.add(group);
    const affected = group.key[0] === 'asset' ? group.uses : [...group.definitions, ...group.uses];
    for (const item of affected) {
      if (!item.location) throw Error('Unavailable source.');
      for (const other of occurrences.get(occurrence(item)) || []) {
        if (!identity(other).length) throw Error('Unbound occurrence in another target.');
        pending.add(other);
      }
    }
  }
  return [...pending];
}

function resolve(selected, next) {
  const groups = new Set(selected.flatMap(identity));
  const first = [...groups][0];
  if (!first || !selected[0].value) throw Error('Select a bound enum member, foreign key or asset reference.');
  const key = first.key, kind = key[0], value = selected[0].value;
  const edits = new Map();
  if (next !== undefined) {
    if (!next || next === value || next.trim() !== next || /[\x00-\x1f]/.test(next)) throw Error('Enter a different, nonempty value.');
    if (kind === 'enum' && (!/^[\p{L}_][\p{L}\p{N}_]*$/u.test(next) || /^(true|false|null|yes|no|on|off)$/i.test(next))) {
      throw Error('Choose an unambiguous enum identifier.');
    }
  }
  for (const group of groups) {
    if (group.entry !== first.entry || JSON.stringify(group.key) !== JSON.stringify(key) || group.definitions.size !== 1) {
      throw Error('The selected value has missing or conflicting definitions.');
    }
    if (next !== undefined && kind !== 'asset') {
      const candidate = structuredClone(key);
      if (kind === 'enum') candidate[2] = next;
      else candidate[3][candidate[4]] = next;
      if (group.exists(candidate)) throw Error('The new name or key already exists.');
    }
    const affected = kind === 'asset' ? group.uses : [...group.definitions, ...group.uses];
    for (const cell of affected) {
      if (!cell.location || cell.value !== value || identity(cell).some(g => JSON.stringify(g.key) !== JSON.stringify(key) || g.entry !== first.entry)) {
        throw Error('An occurrence has an ambiguous role, alias or unavailable source.');
      }
      if (next !== undefined && kind === 'asset' &&
          (!cell.catalog || !Object.hasOwn(cell.catalog, next) || cell.catalog[next] === key[1])) {
        throw Error('Choose a different existing asset valid for every affected target and asset kind.');
      }
      if (next !== undefined && kind === 'key' && /^(u?int\d*|[iu]\d+)$/.test(cell.scalar)) {
        if (!/^(0|-?[1-9]\d*)$/.test(next) || (cell.scalar.startsWith('u') && next.startsWith('-'))) {
          throw Error('Expected a canonical integer key.');
        }
        const bits = Number(cell.scalar.match(/\d+$/)?.[0]);
        if (bits) {
          const unsigned = cell.scalar.startsWith('u');
          const bound = 1n << BigInt(unsigned ? bits : bits - 1);
          if (next.length > 40 || BigInt(next) < (unsigned ? 0n : -bound) || BigInt(next) >= bound) {
            throw Error('Key is outside the range of ' + cell.scalar);
          }
        }
      }
      edits.set(occurrence(cell), cell);
    }
  }
  return { kind, value, entry: first.entry, cells: [...edits.values()] };
}

function spliceAll(text, patches) {
  const pieces = [];
  let cursor = 0;
  for (const p of patches.sort((a,b) => a.start - b.start)) {
    if (p.start < cursor || p.end > text.length || p.end <= p.start) throw Error('Invalid or overlapping edits.');
    pieces.push(text.slice(cursor, p.start), p.insert);
    cursor = p.end;
  }
  return pieces.join('') + text.slice(cursor);
}

function workbookCells(cells, next) {
  const changes = new Map();
  for (const c of cells) {
    const key = JSON.stringify([c.sheet, c.row, c.column]);
    if (!changes.has(key)) changes.set(key, {
      sheet: c.sheet, row: c.row, column: c.column, before: c.rawCell ?? c.value, patches: []
    });
    const item = changes.get(key);
    const value = c.replacement ?? next;
    const insert = c.nested ? insertElement(c, value) : value;
    if (!insert || /^[=+@]/.test(insert)) throw Error('Invalid Excel value.');
    item.patches.push({ start: c.rawStart ?? 0, end: c.rawEnd ?? c.value.length, insert });
  }
  return [...changes.values()].map(c => ({ ...c, after: spliceAll(c.before, c.patches) }));
}

function textPatches(text, cells, next) {
  const starts = [0];
  for (const m of text.matchAll(/\r\n?|\n/g)) starts.push(m.index + m[0].length);
  const offset = p => starts[p.line] + p.character;
  return cells.map(c => {
    const { range } = c.location;
    const start = offset(range.start), end = offset(range.end);
    const value = c.replacement ?? next;
    let insert = value;
    if (c.nested) {
      insert = insertElement(c, value);
      if (!c.csvQuoted && /[",]/.test(insert)) throw Error('Quote the CSV cell before renaming.');
    } else if (c.field) {
      insert = replacement(c, c.value, value);
      if (!insert && /^-\d+$/.test(value)) insert = c.quoted ? '"' + value + '"' : value;
    }
    const raw = text.slice(start, end);
    const current = c.nested ? (c.csvQuoted ? raw.replaceAll('""', '"') : raw)
      : c.quoted ? raw.slice(1,-1).replaceAll('""', '"') : raw;
    if (!insert || !Number.isInteger(start) || !Number.isInteger(end) ||
        current !== (c.nested ? c.rawCell.slice(c.rawStart, c.rawEnd) : c.value)) {
      throw Error('Source changed or incompatible replacement. Refresh the data index.');
    }
    return { start, end, insert, range };
  });
}

async function readLocal(root, file) {
  const actual = await fs.realpath(file);
  const base = owner(root, file);
  const stat = await fs.lstat(file);
  if (!stat.isFile() || stat.nlink !== 1 || !base || owner(root, actual) !== base || stat.size > 128 * 1024 * 1024) {
    throw Error('Unsupported, linked, oversized or external input: ' + file);
  }
  return { file: actual, mode: stat.mode & 0o777, before: await fs.readFile(actual) };
}

async function prepare(root, plan, next) {
  const files = new Map();
  for (const c of plan.cells) {
    if (!files.has(c.file)) files.set(c.file, []);
    files.get(c.file).push(c);
  }
  const result = [];
  for (const [file, cells] of files) {
    const source = await readLocal(root, file);
    if (cells[0].sheet) {
      const changes = workbookCells(cells, next);
      result.push({ ...source, cells, changes, after: await rewrite(source.before, changes) });
    } else {
      const text = new TextDecoder('utf-8', { fatal: true }).decode(source.before);
      const patches = textPatches(text, cells, next);
      const bom = source.before.subarray(0,3).equals(Buffer.from([239,187,191])) ? '\uFEFF' : '';
      result.push({ ...source, cells, patches, after: Buffer.from(bom + spliceAll(text, patches)) });
    }
  }
  return result;
}

// Prepare every replacement first. Roll back only files still equal to our
// output, preserving the backup if another writer has intervened.
async function apply(files, check, guard) {
  const written = [], scratch = new Set(), recovery = [];
  try {
    for (const file of files) {
      const prefix = file.file + '.configforge-' + randomUUID();
      file.temp = prefix + '.tmp';
      file.backup = prefix + '.bak';
      for (const [name, data] of [[file.temp,file.after],[file.backup,file.before]]) {
        const handle = await fs.open(name, 'wx', file.mode);
        scratch.add(name);
        try { await handle.writeFile(data); await handle.sync(); } finally { await handle.close(); }
      }
    }
    if (guard) await guard();
    for (const file of files) {
      if (!(await fs.readFile(file.file)).equals(file.before)) throw Error('Input changed: ' + file.file);
      await fs.rename(file.temp, file.file);
      written.push(file);
    }
    if (guard) await guard();
    await check();
  } catch (error) {
    for (const file of written.reverse()) {
      try {
        if (!(await fs.readFile(file.file)).equals(file.after)) throw Error();
        await fs.rename(file.backup, file.file);
      } catch {
        scratch.delete(file.backup);
        recovery.push(file.backup);
      }
    }
    if (recovery.length) error.message += ' Restore manually from: ' + recovery.join(', ');
    if (written.length) error.wroteFiles = true;
    throw error;
  } finally {
    for (const name of scratch) await fs.unlink(name).catch(() => {});
  }
}
module.exports = { readLocal, expand, resolve, prepare, apply, workbookCells, textPatches, spliceAll };
