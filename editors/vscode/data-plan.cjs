// SPDX-License-Identifier: Apache-2.0
// @ts-check
/**
 * @typedef {{uri: {toString(): string}, range: {start: {line: number}}}} Location
 * @typedef {{entry: string, key: unknown[], definitions: Set<Cell>, uses: Set<Cell>, exists(key: unknown[]): boolean}} Group
 * @typedef {{value?: string, anchor?: boolean, property?: boolean, location?: Location, groups?: Set<Group>, scalar?: string, catalog?: Record<string,string>}} Cell
 * @typedef {{files: Map<string,Cell[]>}} Index
 * @typedef {{key: unknown[], value: string, scalars: string[]}} Rule
 * @typedef {{kind: 'asset'|'enum'|'key', entry: number, cells: number[], groups: number[], rule: Rule}} Plan
 * @typedef {{
 *   (method: 'configforge/planDataRename', params: ReturnType<typeof project>['params']): Promise<Plan>,
 *   (method: 'configforge/dataRenameKey', params: Rule & {next: string}): Promise<unknown[]>
 * }} Request
 */
// Serialize only occurrences of the selected spelling. Group cardinalities
// let Rust reject aliases and missing locations without sending entire tables.
/**
 * @param {Index} index
 * @param {Cell[]} selected
 */
function project(index, selected) {
  const value = selected[0]?.value;
  if (!value) throw Error('Select a bound enum member, foreign key or asset reference.');
  /** @type {Map<string, number>} */
  const entries = new Map(), sites = new Map();
  /** @type {Map<Group, number>} */
  const groups = new Map();
  /** @type {Map<Cell, number>} */
  const cells = new Map();
  /**
   * @template T
   * @param {Map<T,number>} map
   * @param {T} item
   */
  function id(map, item) {
    const known = map.get(item);
    if (known !== undefined) return known;
    const next = map.size;
    map.set(item, next);
    return next;
  }
  const rows = [], lines = new Set();
  /** @param {Location} location */
  const siteKey = location => JSON.stringify([location.uri.toString(), location.range]);
  for (const items of index.files.values()) for (const cell of items) {
    if (cell.value !== value || cell.anchor || cell.property || !cell.location || cells.has(cell)) continue;
    cells.set(cell, cells.size);
    lines.add(cell.location.range.start.line);
    const site = id(sites, siteKey(cell.location));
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
    const site = sites.get(siteKey(cell.location));
    if (site !== undefined) rows.push({ site, roles: [] });
  }
  const bindings = [...groups.keys()].map(group => ({
    entry: id(entries, group.entry), key: group.key, definitions: group.definitions.size, uses: group.uses.size
  }));
  const selection = selected.map(cell => {
    const index = cells.get(cell);
    if (index === undefined) throw Error('The selection is no longer indexed.');
    return index;
  });
  return {
    params: { cells: rows, groups: bindings, selected: selection, value },
    cells: [...cells.keys()], groups: [...groups.keys()], entries: [...entries.keys()]
  };
}

/**
 * @param {Index} index
 * @param {Cell[]} selected
 * @param {Request} request
 */
async function planDataRename(index, selected, request) {
  const data = project(index, selected);
  const { kind, entry, cells, groups, rule } = await request('configforge/planDataRename', data.params);
  // Unbound alias rows are sent for conflict detection only. They have no
  // corresponding editable cell, even if their site appears in the plan.
  if (!Number.isSafeInteger(entry) || !data.entries[entry] ||
      !Array.isArray(cells) || !cells.length || cells.some(i => !Number.isSafeInteger(i) || !data.cells[i]) ||
      !Array.isArray(groups) || !groups.length || groups.some(i => !Number.isSafeInteger(i) || !data.groups[i])) {
    throw Error('Invalid data rename plan. Refresh the index and check the language server version.');
  }
  const affected = cells.map(id => data.cells[id]);
  const unique = new Map(cells.map(id => [data.params.cells[id].site, data.cells[id]]));
  const bindings = groups.map(id => data.groups[id]);
  // Only the compact replacement rule crosses the protocol on each edit.
  /** @param {string} next */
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
