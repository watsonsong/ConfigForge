// SPDX-License-Identifier: Apache-2.0
// Each binding belongs to one project and target. A cell can participate in
// several independent relationships (for example an enum in a compound key).
function bind({ declarations, literals = [], properties = [], descriptions, policies, entry }, { rows, assets, relations, bindingPlan, name }, assetLocation) {
  const groups = new Map(), tables = new Map(), structs = new Map(), enums = new Map();
  function attach(cell, key, declaration = false) {
    const id = JSON.stringify(key);
    if (!groups.has(id)) groups.set(id, { key, entry, exists: other => groups.has(JSON.stringify(other)), definitions: new Set(), uses: new Set() });
    const group = groups.get(id);
    (declaration ? group.definitions : group.uses).add(cell);
    (cell.groups ??= new Set()).add(group);
    return group;
  }
  for (const p of properties) attach(p, ['property', p.owner, p.value], true);
  for (const d of literals) attach(d, ['enum', d.type, d.value]);
  for (const d of declarations) {
    attach(d, ['enum', d.type, d.value], true);
    if (!enums.has(d.type)) enums.set(d.type, []);
    enums.get(d.type).push(d.value);
  }
  for (const row of rows) {
    if (!tables.has(row.table)) tables.set(row.table, []);
    const fields = new Map(), scopes = new Map();
    tables.get(row.table).push(fields);
    for (const c of row.cells) {
      if (c.property) {
        c.propertyGroup = attach(c, ['property', c.owner, c.value]);
        c.choices = [c.available];
        continue;
      }
      // A sibling lookup is local to one occurrence, including its list index.
      let siblings = fields;
      if (c.owner) {
        if (!scopes.has(c.scope)) {
          scopes.set(c.scope, new Map());
          if (!structs.has(c.owner)) structs.set(c.owner, []);
          structs.get(c.owner).push(scopes.get(c.scope));
        }
        siblings = scopes.get(c.scope);
      }
      const member = c.member || c.field;
      if (c.many) {
        if (!siblings.has(member)) siblings.set(member, []);
        if (Array.isArray(siblings.get(member))) siblings.get(member).push(c);
      } else siblings.set(member, c);
      c.table = row.table;
      c.target = name;
      c.entry = entry;
      c.description ??= descriptions?.[row.table]?.[c.field];
      c.choices = [];
      if (c.type) {
        c.enumGroup = attach(c, ['enum', c.type, c.value]);
        c.enumValues = enums.get(c.type) || [];
        c.choices.push(() => enums.get(c.type) || []);
      }
      if (c.kind && Object.hasOwn(assets, c.kind)) {
        c.policy = policies?.[c.kind];
        const catalog = assets[c.kind];
        c.catalog = catalog;
        c.choices.push(() => Object.keys(catalog));
        if (!Object.hasOwn(catalog, c.value)) continue;
        const file = catalog[c.value];
        const key = ['asset', file];
        c.assetGroup = attach(c, key);
        const location = assetLocation(file);
        if (location) attach(location, key, true);
      }
    }
  }
  if (!relations.length) return;
  if (!bindingPlan) throw Error('Update the ConfigForge CLI to use data bindings.');
  const sources = ({ table, struct }) => (struct ? structs.get(struct) : tables.get(table)) || [];
  function connect(row, { target, keys, fields, when }, definition = false) {
    const targets = tables.get(target) || [];
    const names = definition ? keys : fields;
    const tuple = names.map(name => row.get(name)?.value);
    names.forEach((name, i) => {
      const c = row.get(name);
      if (!c) return;
      const group = tuple.every(Boolean) ? attach(c, ['key', target, keys, tuple, i], definition) : undefined;
      if (definition) {
        c.isKey = true;
        return;
      }
      function* candidates() {
        for (const other of targets) {
          if (keys.every((key, j) => other.get(key)?.value &&
              (i === j || !tuple[j] || tuple[j] === other.get(key).value))) {
            yield other.get(keys[i]).value;
          }
        }
      }
      (c.foreign ??= []).push({ target, keys, tuple, column: i, group, candidates, when });
      c.choices.push(candidates);
    });
  }
  function use(source, relation) {
    const { fields } = relation;
    const list = source.get(fields[0]);
    if (fields.length === 1 && Array.isArray(list)) {
      for (const item of list) connect(new Map([[fields[0], item]]), relation);
    } else if (fields.every(f => !Array.isArray(source.get(f)))) connect(source, relation);
  }

  for (const id of bindingPlan.definitions) {
    const relation = relations[id];
    for (const row of tables.get(relation.target) || []) connect(row, relation, true);
  }
  for (const id of bindingPlan.direct) {
    const relation = relations[id];
    for (const row of sources(relation)) use(row, relation);
  }
  // Rust groups cases by owner and discriminator. Evaluate the live tag
  // separately for each JSON object, including unsaved CSV edits.
  for (const branch of bindingPlan.switches) {
    // Preserve declared order for hover and fixes, including numeric tags.
    const cases = Object.entries(branch.cases).sort((a, b) => a[1][0] - b[1][0]);
    const labels = new Map(cases.map(([value, ids]) => [value, new Set(ids.map(id => {
      const { target, keys } = relations[id];
      return target + '.' + keys.join(', ');
    }))]));
    for (const row of sources(branch.owner)) {
      const tag = row.get(branch.field);
      if (tag && !Array.isArray(tag)) {
        tag.branches = labels;
        if (!tag.type) tag.choices.push(() => labels.keys());
      }
      const value = tag?.value || branch.default;
      if (value != null && Object.hasOwn(branch.cases, value)) {
        for (const id of branch.cases[value]) use(row, relations[id]);
      }
    }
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
// Prefer an adjacent swap, one changed character or a case-only correction.
// Keep the cost bounded even for a long malformed JSON property.
function nearby(a, b) {
  a = a.toLowerCase();
  b = b.toLowerCase();
  if (a === b) return true;
  if (a.length > b.length) [a, b] = [b, a];
  if (b.length - a.length > 1) return false;
  let i = 0;
  while (i < a.length && a[i] === b[i]) i++;
  if (a.length !== b.length) return a.slice(i) === b.slice(i + 1);
  return a.slice(i + 1) === b.slice(i + 1) ||
    (a[i] === b[i + 1] && a[i + 1] === b[i] && a.slice(i + 2) === b.slice(i + 2));
}

// Offer a small explicit choice, never an inferred replacement for a numeric ID.
function suggestions(cell, code, preferred) {
  const values = new Set();
  const add = value => {
    if (!value || value === cell?.value) return;
    if (!/^[\s=+\-@]|[\r\n\t]/.test(value) || (cell?.nested && /^-\d+$/.test(value))) values.add(value);
  };
  if (!cell?.branches || cell.branches.has(preferred)) add(preferred);
  if (!cell) return [...values];
  let candidates;
  if (cell.property && !cell.definition && !cell.slot) {
    const unused = cell.available();
    const matches = unused.filter(name => nearby(cell.value, name));
    candidates = matches.length ? matches : unused;
  } else if (cell.branches && (code === 'CF_DATA_INVALID_TYPE' || code === 'CF_VALIDATION_FOREIGN_KEY')) {
    candidates = cell.branches.keys();
  } else if (code === 'CF_DATA_INVALID_FOREIGN_KEY' || code === 'CF_VALIDATION_FOREIGN_KEY') {
    if (cell.foreign?.length === 1) candidates = cell.foreign[0].candidates();
  } else if (code === 'CF_DATA_INVALID_TYPE' && cell.type) candidates = cell.enumValues;
  else if (code === 'CF_DATA_INVALID_ASSET_REF' && cell.kind && !preferred) candidates = cell.choices[0]?.();
  for (const value of candidates || []) {
    add(value);
    if (values.size >= 6) break;
  }
  return [...values];
}
module.exports = { bind, sheetText, suggestions };
