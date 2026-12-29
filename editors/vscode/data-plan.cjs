// SPDX-License-Identifier: Apache-2.0
// Serialize only occurrences of the selected spelling. Group cardinalities
// let Rust reject aliases and missing locations without sending entire tables.
function project(index, selected) {
  const value = selected[0]?.value;
  if (!value) throw Error('Select a bound enum member, foreign key or asset reference.');
  const entries = new Map(), groups = new Map(), sites = new Map(), cells = new Map();
  const id = (map, item) => {
    if (!map.has(item)) map.set(item, map.size);
    return map.get(item);
  };
  const rows = [], lines = new Set();
  const location = cell => JSON.stringify([cell.location.uri.toString(), cell.location.range]);
  for (const items of index.files.values()) for (const cell of items) {
    if (cell.value !== value || cell.anchor || cell.property || !cell.location || cells.has(cell)) continue;
    cells.set(cell, cells.size);
    lines.add(cell.location.range.start.line);
    const site = id(sites, location(cell));
    const roles = [...(cell.groups || [])].filter(g => g.key[0] !== 'property').map(g => id(groups, g));
    rows.push({ site, roles, scalar: cell.scalar });
  }
  // A different interpretation of the same physical range is not editable.
  // Mark it as unbound without sending unrelated cell contents.
  for (const items of index.files.values()) for (const cell of items) {
    if (!cell.value || cell.value === value || cell.anchor || cell.property || !cell.location) continue;
    // An alias must start on a selected line. Avoid serializing every
    // unrelated URI and range in large tables for a single key.
    if (!lines.has(cell.location.range.start.line)) continue;
    const site = sites.get(location(cell));
    if (site !== undefined) rows.push({ site, roles: [] });
  }
  const bindings = [...groups.keys()].map(group => ({
    entry: id(entries, group.entry), key: group.key, definitions: group.definitions.size, uses: group.uses.size
  }));
  const selection = selected.map(cell => cells.get(cell));
  if (selection.some(i => i === undefined)) throw Error('The selection is no longer indexed.');
  return {
    params: { cells: rows, groups: bindings, selected: selection, value },
    cells: [...cells.keys()], groups: [...groups.keys()], entries: [...entries.keys()]
  };
}

async function planDataRename(index, selected, request) {
  const data = project(index, selected);
  const { kind, entry, cells, groups, rule } = await request('configforge/planDataRename', data.params);
  const affected = cells.map(id => data.cells[id]);
  const unique = new Map(cells.map(id => [data.params.cells[id].site, data.cells[id]]));
  const bindings = groups.map(id => data.groups[id]);
  // Only the compact replacement rule crosses the protocol on each edit.
  async function validate(next) {
    const key = await request('configforge/dataRenameKey', { ...rule, next });
    if (kind === 'asset') {
      if (affected.some(c => !c.catalog || !Object.hasOwn(c.catalog, next) || c.catalog[next] === rule.key[1])) {
        throw Error('Choose a different existing asset valid for every affected target and asset kind.');
      }
    } else if (bindings.some(group => group.exists(key))) throw Error('The new name or key already exists.');
  }
  return { kind, entry: data.entries[entry], value: rule.value, cells: [...unique.values()], validate };
}

module.exports = { planDataRename, project };
