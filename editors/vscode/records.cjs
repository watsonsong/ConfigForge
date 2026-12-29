// SPDX-License-Identifier: Apache-2.0
// Data locations are one-based CSV record/column numbers, not physical lines.
// Keep UTF-16 offsets into the original text, including escaped quotes and CRLF.
function cells(text, wanted) {
  const found = new Map();
  let i = 0, row = 0;
  while (i < text.length) {
    if (text[i] === '\r' || text[i] === '\n') { i++; continue; }
    row++;
    let column = 0;
    for (;;) {
      column++;
      const start = i;
      let inside = text[i] === '"';
      if (inside) i++;
      while (i < text.length) {
        if (inside && text[i] === '"') {
          if (text[i + 1] === '"') { i += 2; continue; }
          inside = false;
        } else if (!inside && ',\r\n'.includes(text[i])) break;
        i++;
      }
      const key = row + ',' + column;
      if (!inside && wanted.has(key)) {
        const raw = text.slice(start, i);
        const quoted = raw.startsWith('"') && raw.endsWith('"');
        const value = quoted ? raw.slice(1, -1).replaceAll('""', '"') : raw;
        found.set(key, { start, end: i, quoted, value });
      }
      if (text[i] !== ',') break;
      i++;
    }
  }
  return found;
}

function replacement(cell, before, after) {
  if (!cell || cell.value !== before || !after || /^[\s=+\-@]/.test(after)) return;
  return cell.quoted || /[,"\r\n]/.test(after) ? '"' + after.replaceAll('"', '""') + '"' : after;
}
module.exports = { cells, replacement };
