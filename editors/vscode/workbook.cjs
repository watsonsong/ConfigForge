// SPDX-License-Identifier: Apache-2.0
// Replace only plain cell contents. Never edit shared strings in place:
// unrelated cells can refer to the same shared-string ID.
const { posix } = require('node:path');
const { promisify } = require('node:util');
const { buffer } = require('node:stream/consumers');
const sax = require('sax');
const yauzl = require('yauzl');
const yazl = require('yazl');
const limit = 128 * 1024 * 1024;

async function unpack(bytes) {
  const zip = await promisify(yauzl.fromBuffer)(bytes, { lazyEntries: true, strictFileNames: true });
  const parts = new Map();
  let total = 0;
  try {
    await new Promise((resolve, reject) => {
      zip.on('error', reject).on('end', resolve).on('entry', entry => {
        const name = entry.fileName;
        total += entry.uncompressedSize;
        if (total > limit || parts.has(name) || entry.isEncrypted() ||
            /(^|\/)(_xmlsignatures|vbaProjectSignature)/i.test(name)) {
          return reject(Error('Unsupported, signed or oversized workbook.'));
        }
        if (name.endsWith('/')) return zip.readEntry();
        zip.openReadStream(entry, (err, stream) => {
          if (err) return reject(err);
          buffer(stream).then(data => {
            parts.set(name, data);
            zip.readEntry();
          }).catch(reject);
        });
      });
      zip.readEntry();
    });
  } finally { zip.close(); }
  return parts;
}

async function pack(parts) {
  const zip = new yazl.ZipFile();
  const result = buffer(zip.outputStream);
  zip.on('error', err => zip.outputStream.destroy(err));
  for (const [name, bytes] of parts) zip.addBuffer(bytes, name);
  zip.end();
  return result;
}

function xml(parts, name) {
  if (!parts.has(name)) throw Error('Missing workbook part ' + name);
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(parts.get(name));
  if (/<!DOCTYPE/i.test(text)) throw Error('Unsupported XML document type.');
  return text;
}

// SAX offsets are UTF-16 positions. Preserve the original XML before and
// after the selected tag, including styles, whitespace and namespace prefixes.
function scan(text, tag, visit) {
  const parser = sax.parser(true);
  let current;
  parser.onopentag = node => {
    const local = node.name.split(':').pop();
    if (local === tag) {
      if (current) throw Error('Ambiguous workbook XML.');
      current = { node, start: parser.startTagPosition - 1, open: parser.position, text: '', tags: [] };
    } else if (current) current.tags.push(local);
  };
  parser.ontext = parser.oncdata = value => { if (current) current.text += value; };
  parser.onclosetag = name => {
    if (current && name === current.node.name) {
      visit({ ...current, end: parser.position });
      current = undefined;
    }
  };
  parser.write(text).close();
}

function address(row, col) {
  let name = '';
  for (; col > 0; col = Math.floor((col - 1) / 26)) name = String.fromCharCode(65 + (col - 1) % 26) + name;
  return name + row;
}

function replaceSheet(text, changes, strings) {
  const pending = new Map(changes.map(c => [address(c.row, c.column), c]));
  const result = [];
  let cursor = 0;
  scan(text, 'c', ({ node, start, open, end, tags, text: raw }) => {
    const { r, t = 'n' } = node.attributes;
    const change = pending.get(r);
    if (!change) return;
    const number = t === 'n';
    const valid = t === 'inlineStr' ? tags.join() === 'is,t' : (t === 's' || number) && tags.join() === 'v';
    if (!valid || node.isSelfClosing) throw Error('Formula, rich text or unsupported cell at ' + r);
    const value = t === 's' ? strings[Number(raw)] : number ? raw.trim() : raw;
    if (value !== change.before) throw Error('Workbook value changed or unsupported encoding at ' + r);
    const replacement = change.after;
    if (number && (!/^-?(0|[1-9]\d*)$/.test(replacement) || replacement.replace('-', '').length > 15)) {
      throw Error('Expected an exact Excel integer at ' + r);
    }
    if (!number && (replacement.length > 32767 || /[\x00-\x08\x0b\x0c\x0e-\x1f]|_x[\da-f]{4}_/i.test(replacement))) {
      throw Error('Unsupported Excel string at ' + r);
    }
    const prefix = node.name.slice(0, -1);
    const esc = replacement.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('\r', '&#13;');
    const content = number ? '<' + prefix + 'v>' + replacement + '</' + prefix + 'v>'
      : '<' + prefix + 'is><' + prefix + 't xml:space="preserve">' + esc + '</' + prefix + 't></' + prefix + 'is>';
    const head = text.slice(start, open);
    result.push(text.slice(cursor, start), t === 's' ? head.replace(/\st\s*=\s*["']s["']/, ' t="inlineStr"') : head,
      content, '</' + node.name + '>');
    cursor = end;
    pending.delete(r);
  });
  if (pending.size) throw Error('Missing workbook cell ' + [...pending.keys()].join(', '));
  return result.join('') + text.slice(cursor);
}

async function rewrite(bytes, changes) {
  const parts = await unpack(bytes);
  const links = new Map(), sheets = new Map(), strings = [];
  scan(xml(parts, 'xl/_rels/workbook.xml.rels'), 'Relationship', ({ node }) => {
    const { Id, Target, TargetMode } = node.attributes;
    if (TargetMode !== 'External') links.set(Id, posix.resolve('/xl', Target).slice(1));
  });
  scan(xml(parts, 'xl/workbook.xml'), 'sheet', ({ node }) => {
    const attrs = node.attributes;
    sheets.set(attrs.name, links.get(attrs['r:id']));
  });
  if (parts.has('xl/sharedStrings.xml')) scan(xml(parts, 'xl/sharedStrings.xml'), 'si', item => {
    strings.push(item.tags.join() === 't' ? item.text : undefined);
  });
  for (const name of new Set(changes.map(c => c.sheet))) {
    const file = sheets.get(name);
    if (!file?.startsWith('xl/worksheets/')) throw Error('Unsupported worksheet ' + name);
    const edited = replaceSheet(xml(parts, file), changes.filter(c => c.sheet === name), strings);
    parts.set(file, Buffer.from(edited));
  }
  return pack(parts);
}

module.exports = { rewrite, replaceSheet };
