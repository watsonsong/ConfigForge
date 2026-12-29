// SPDX-License-Identifier: Apache-2.0
// Each binding belongs to one project and target. A cell can participate in
// several independent relationships (for example an enum in a compound key).
function bind({ declarations }, { rows, assets, relations }, assetLocation) {
  const groups = new Map(), tables = new Map(), enums = new Map();
  function attach(cell, key, declaration = false) {
    const id = JSON.stringify(key);
    if (!groups.has(id)) groups.set(id, { definitions: new Set(), uses: new Set() });
    const group = groups.get(id);
    (declaration ? group.definitions : group.uses).add(cell);
    (cell.groups ??= new Set()).add(group);
  }
  for (const d of declarations) {
    attach(d, ['enum', d.type, d.value], true);
    if (!enums.has(d.type)) enums.set(d.type, []);
    enums.get(d.type).push(d.value);
  }
  for (const row of rows) {
    if (!tables.has(row.table)) tables.set(row.table, []);
    const fields = new Map(row.cells.map(c => [c.field, c]));
    tables.get(row.table).push(fields);
    for (const c of row.cells) {
      c.choices = [];
      if (c.type) {
        attach(c, ['enum', c.type, c.value]);
        c.choices.push(() => enums.get(c.type) || []);
      }
      if (c.kind && Object.hasOwn(assets, c.kind)) {
        const catalog = assets[c.kind];
        c.choices.push(() => Object.keys(catalog));
        if (!Object.hasOwn(catalog, c.value)) continue;
        const file = catalog[c.value];
        const key = ['asset', file];
        attach(c, key);
        const location = assetLocation(file);
        if (location) attach(location, key, true);
      }
    }
  }
  for (const { table, fields, target, keys } of relations) {
    const targets = tables.get(target) || [];
    const connect = (row, names, definition) => {
      const tuple = names.map(name => row.get(name)?.value);
      if (tuple.every(Boolean)) {
        names.forEach((name, i) => attach(row.get(name), ['key', target, keys, tuple, i], definition));
      }
      if (definition) return;
      names.forEach((name, i) => {
        const c = row.get(name);
        if (!c) return;
        c.choices.push(function* () {
          for (const other of targets) {
            if (keys.every((key, j) => other.get(key)?.value &&
                (i === j || !tuple[j] || tuple[j] === other.get(key).value))) {
              yield other.get(keys[i]).value;
            }
          }
        });
      });
    };
    for (const row of targets) connect(row, keys, true);
    for (const row of tables.get(table) || []) connect(row, fields, false);
  }
}

// A sparse read-only preview keeps physical row and column numbers visible,
// even with skipped headers, empty rows and cells containing tabs or newlines.
function sheetText(cells) {
  const rows = new Map();
  for (const cell of cells) {
    if (!rows.has(cell.row)) rows.set(cell.row, new Map());
    const cols = rows.get(cell.row);
    if (!cols.has(cell.column)) cols.set(cell.column, []);
    cols.get(cell.column).push(cell);
  }
  let text = '';
  for (const n of [...rows.keys()].sort((a, b) => a - b)) {
    text += n;
    for (const [column, entries] of [...rows.get(n)].sort(([a], [b]) => a - b)) {
      const first = entries[0];
      text += '\t' + column + ' ' + first.field + '=';
      const start = text.length;
      text += first.value.replaceAll('\n', '\\n').replaceAll('\r', '\\r').replaceAll('\t', '\\t');
      for (const cell of entries) Object.assign(cell, { start, end: text.length });
    }
    text += '\n';
  }
  return text;
}
module.exports = { bind, sheetText };
