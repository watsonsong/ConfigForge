// SPDX-License-Identifier: Apache-2.0
const vscode = require('vscode');
const legend = new vscode.SemanticTokensLegend(['enumMember', 'interface', 'namespace', 'property', 'enum', 'number', 'string', 'keyword'], ['declaration']);

function tokenKind(c) {
  if (c.slot || c.anchor) return;
  if (c.property) return 3;
  if (c.type) return 0;
  if (c.branches) return 4;
  if (c.kind) return 2;
  if (c.foreign || c.isKey) return 1;
  if (c.nested || c.many) {
    if (c.scalar === 'bool') return 7;
    return c.string || ['text', 'string'].includes(c.scalar) ? 6 : 5;
  }
}

function describe(cell) {
  const path = cell.field + (cell.property ? '.' + cell.value : '');
  const lines = [cell.table + '.' + path + (cell.property ? '' : ' = ' + cell.value),
    [cell.target, cell.sheet, 'row ' + cell.row, 'column ' + cell.column].filter(Boolean).join(' · ')];
  if (cell.property) {
    const spec = cell.definition;
    lines.push(spec ? cell.owner + '.' + cell.value + ' · ' + spec.scalar + (spec.list ? '[]' : '')
      : 'Unknown property of ' + cell.owner);
    for (const d of cell.propertyGroup.definitions) {
      if (d.location) lines.push(vscode.workspace.asRelativePath(d.location.uri) + ':' + (d.location.range.start.line + 1));
    }
  } else if (cell.nested || cell.many) {
    lines.push((cell.owner ? cell.owner + '.' + cell.member + ' · ' : '') + cell.scalar);
  }
  if (cell.branches) {
    const active = cell.branches.get(cell.value);
    lines.push(active ? 'Active branch → ' + [...active].join(' / ') : 'No matching branch');
    for (const [value, targets] of cell.branches) lines.push(value + ' → ' + [...targets].join(' / '));
  }
  if (typeof cell.description === 'string') lines.push(cell.description);
  if (cell.type) {
    lines.push('Enum ' + cell.type + ' · ' + cell.enumValues.slice(0, 12).join(', ') +
      (cell.enumValues.length > 12 ? ' …' : ''));
    for (const d of cell.enumGroup.definitions) {
      if (d.description) lines.push(d.description);
      if (d.location) lines.push(vscode.workspace.asRelativePath(d.location.uri) + ':' + (d.location.range.start.line + 1));
    }
  }
  for (const key of cell.foreign || []) {
    if (key.when) lines.push(key.when.field + ' = ' + key.when.value);
    lines.push('Foreign key → ' + key.target + '.' + key.keys[key.column] +
      ' (' + key.tuple.join(', ') + ')');
    const targets = key.group?.definitions;
    if (!targets?.size) lines.push('No exact match in the data index.');
    else for (const d of [...targets].slice(0, 3)) {
      lines.push([vscode.workspace.asRelativePath(d.file), d.sheet, 'row ' + d.row,
        'column ' + d.column].filter(Boolean).join(' · '));
    }
  }
  if (cell.isKey) {
    const uses = new Set();
    for (const group of cell.groups || []) {
      if (group.definitions.has(cell)) for (const item of group.uses) uses.add(item);
    }
    lines.push('Target key · ' + uses.size + ' references');
  }
  if (cell.kind) {
    lines.push('Asset ' + cell.kind);
    const file = cell.assetGroup?.definitions.values().next().value;
    if (file) lines.push(vscode.workspace.asRelativePath(file.location.uri));
    else lines.push('No local file in the data index.');
    const policy = cell.policy;
    if (policy?.extensions.length) lines.push('Extensions · ' + policy.extensions.join(', '));
    if (policy?.required) lines.push('File required');
    if (policy?.caseSensitive) lines.push('Case sensitive');
    if (policy?.sidecars.length) lines.push('Sidecars · ' + policy.sidecars.join(', '));
  }
  return lines.join('\n');
}

exports.install = (context, selector, select, entries, onDidChangeSemanticTokens) => {
  context.subscriptions.push(
    vscode.languages.registerHoverProvider(selector, {
      async provideHover(doc, pos, token) {
        const selected = (await select(doc, pos, token)).filter(c => tokenKind(c) !== undefined);
        if (!selected.length) return;
        const blocks = new Set(selected.map(describe));
        for (const d of vscode.languages.getDiagnostics(doc.uri)) {
          if (d.source === 'ConfigForge Data' && d.range.contains(pos)) blocks.add(d.code + ' · ' + d.message);
        }
        return new vscode.Hover([...blocks].map(text => new vscode.MarkdownString().appendText(text)),
          selected[0].location.range);
      }
    }),
    vscode.languages.registerDocumentSemanticTokensProvider(selector, {
      onDidChangeSemanticTokens,
      async provideDocumentSemanticTokens(doc, token) {
        const version = doc.version;
        const cells = await entries(doc);
        if (version !== doc.version || token.isCancellationRequested) return;
        const builder = new vscode.SemanticTokensBuilder(legend);
        const seen = new Set();
        for (const c of cells) {
          const kind = tokenKind(c);
          if (kind === undefined || seen.has(c.start)) continue;
          seen.add(c.start);
          const { start, end } = c.location.range;
          for (let line = start.line; line <= end.line; line++) {
            const left = line === start.line ? start.character + (c.quoted ? 1 : 0) : 0;
            const right = line === end.line ? end.character - (c.quoted ? 1 : 0) : doc.lineAt(line).text.length;
            if (right > left) builder.push(line, left, right - left, kind, c.isKey ? 1 : 0);
          }
        }
        return builder.build();
      }
    }, legend));
};
