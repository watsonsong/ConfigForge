// SPDX-License-Identifier: Apache-2.0
// Keep lexical spans and integer spellings. JSON.parse on an entire record
// loses both offsets and precision for 64-bit keys.
function parse(text) {
  let i = 0;
  const skip = () => { while (/[ \r\t\n]/.test(text[i])) i++; };
  const requireChar = ch => { if (text[i++] !== ch) throw SyntaxError(); };
  function string() {
    const start = i;
    requireChar('"');
    while (i < text.length && text[i] !== '"') i += text[i] === '\\' ? 2 : 1;
    requireChar('"');
    return { value: JSON.parse(text.slice(start, i)), start: start + 1, end: i - 1, string: true };
  }
  function read(depth) {
    if (depth > 64) throw SyntaxError();
    skip();
    if (text[i] === '"') return string();
    if (text[i] === '{') {
      const object = new Map();
      i++; skip();
      while (text[i] !== '}') {
        const token = string(), key = token.value;
        if (object.has(key)) throw SyntaxError();
        skip(); requireChar(':');
        object.set(key, { ...read(depth + 1), token });
        skip();
        if (text[i] === '}') break;
        requireChar(','); skip();
      }
      return { object, close: i++ };
    }
    if (text[i] === '[') {
      const array = [];
      i++; skip();
      // The insertion slot in [] or after a trailing comma supports completion.
      for (;;) {
        array.push(read(depth + 1));
        skip();
        if (text[i] === ']') break;
        requireChar(','); skip();
      }
      i++;
      return { array };
    }
    const start = i;
    while (i < text.length && !/[\s,\]}]/.test(text[i])) i++;
    const raw = text.slice(start, i);
    if (raw) JSON.parse(raw);
    return { value: raw === 'null' ? '' : raw, start, end: i };
  }
  const root = read(0);
  skip();
  if (i !== text.length) throw SyntaxError();
  return root;
}

function elements(c, table, shapes) {
  const fields = shapes?.tables?.[table];
  if (!fields) return [c];
  let shape, owner, member, scope = '', path = '';
  for (const part of c.field.split('.')) {
    const match = /^([^\[\]]+)(?:\[(\d+)\])?$/.exec(part);
    if (!match) return [c];
    if (shape) {
      if (!shape.struct || shape.list) return [c];
      owner = shape.struct;
      scope = path;
    }
    member = match[1];
    shape = (owner ? shapes.structs[owner] : fields)?.[member];
    if (!shape?.scalar) return [c];
    if (match[2] !== undefined) {
      if (!shape.list) return [c];
      shape = { ...shape, list: false, element: true };
    }
    path = scope ? scope + '.' + part : part;
  }
  if (!shape.list && !shape.struct) {
    return [Object.assign(c, { member, owner, scope, type: shape.type, kind: shape.kind,
      many: shape.element, scalar: shape.scalar, description: shape.description })];
  }

  let root;
  try { root = parse(c.value); } catch { return []; }
  const result = [];
  // JSON offsets are in the decoded CSV cell, or in the raw workbook value.
  // Quote doubling and the sheet preview's escaped whitespace expand positions.
  const offsets = [c.start + (c.quoted ? 1 : 0)];
  for (let i = 0; i < c.value.length; i++) {
    const expanded = c.sheet ? /[\r\n\t]/.test(c.value[i]) : c.quoted && c.value[i] === '"';
    offsets.push(offsets[i] + (expanded ? 2 : 1));
  }
  function walk(node, spec, field, owner, scope, member) {
    if (spec.list) {
      node.array?.forEach((item, i) => walk(item, { ...spec, list: false, element: true },
        field + '[' + i + ']', owner, scope, member));
    } else if (spec.struct) {
      if (!node.object) return;
      const members = shapes.structs[spec.struct];
      const property = (key, start, end, slot) => {
        const definition = Object.hasOwn(members, key) ? members[key] : undefined;
        result.push({ ...c, field, owner: spec.struct, property: true, slot, type: null, kind: null,
          definition, description: definition?.description,
          value: key, start: offsets[start], end: offsets[end], nested: true, string: true,
          csvQuoted: c.quoted, quoted: false, available: () =>
            Object.keys(members).filter(k => !node.object.has(k) || k === key) });
      };
      if (!node.object.size) property('', node.close, node.close, true);
      for (const [key, child] of node.object) {
        property(key, child.token.start, child.token.end, false);
        const sub = members?.[key];
        if (sub?.scalar) walk(child, sub, field + '.' + key, spec.struct, field, key);
      }
    } else if (node.value !== undefined) {
      result.push({ ...c, field, member, scope, owner, many: spec.element,
        type: spec.type, kind: spec.kind, scalar: spec.scalar, description: spec.description,
        value: node.value, start: offsets[node.start], end: offsets[node.end],
        rawCell: c.value, rawStart: node.start, rawEnd: node.end,
        nested: true, string: node.string, csvQuoted: c.quoted, quoted: false });
    }
  }
  walk(root, shape, path, owner, scope, member);
  return result;
}

function literal(cell, value) {
  if (cell.slot) return JSON.stringify(value) + ': null';
  if (cell.string) return JSON.stringify(value).slice(1, -1);
  if (cell.type || cell.kind || ['string', 'text'].includes(cell.scalar)) return JSON.stringify(value);
  return /^(?:true|false|-?(?:0|[1-9]\d*))$/.test(value) ? value : undefined;
}

function insertElement(cell, value) {
  const raw = literal(cell, value);
  if (raw === undefined || cell.sheet) return raw;
  if (cell.csvQuoted) return raw.replaceAll('"', '""');
  return raw; // The provider wraps a previously unquoted cell if required.
}
// Only remove one trailing comma when doing so produces a complete document.
// Preserve all other bytes, including large integers and escaped strings.
function trailingComma(cell) {
  const text = cell.value;
  let string = false, escaped = false, comma = -1, offset = cell.start + (cell.quoted ? 1 : 0);
  let at;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (escaped) escaped = false;
    else if (string && ch === '\\') escaped = true;
    else if (ch === '"') string = !string;
    else if (!string && ch === ',') {
      let next = i + 1;
      while (/\s/.test(text[next])) next++;
      if (text[next] === ']' || text[next] === '}') {
        if (comma !== -1) return;
        comma = i;
        at = offset;
      }
    }
    offset += (cell.sheet ? /[\r\n\t]/.test(ch) : cell.quoted && ch === '"') ? 2 : 1;
  }
  if (comma === -1) return;
  const fixed = text.slice(0, comma) + text.slice(comma + 1);
  try {
    JSON.parse(fixed);
    parse(fixed);
    return { at, fixed };
  } catch { return; }
}
module.exports = { elements, insertElement, trailingComma };
