// SPDX-License-Identifier: Apache-2.0
// Run with --extensionTestsPath in an isolated VS Code extension host.
const vscode = require('vscode');
const assert = require('node:assert/strict');

async function eventually(check, message) {
  for (let i = 0; i < 100; i++) {
    if (await check()) return;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  assert.fail(message);
}

async function check() {
  const doc = await vscode.workspace.openTextDocument({
    language: 'configforge-cfs',
    content: 'enum State { Ready }\nstruct Item { mode: '
  });
  await vscode.window.showTextDocument(doc);
  const extension = vscode.extensions.getExtension('configforge.configforge-cfs');
  await extension.activate();
  const manifest = require('./compatibility.cjs').check(extension.extensionPath);
  const source = require('./package.json');
  for (const field of ['version', 'main', 'engines', 'activationEvents', 'contributes', 'capabilities']) {
    assert.deepEqual(manifest[field], source[field], 'Packaged extension drift: ' + field);
  }
  const registered = new Set(await vscode.commands.getCommands(true));
  for (const { command } of manifest.contributes.commands) assert(registered.has(command), command);
  for (const [id, setting] of Object.entries(manifest.contributes.configuration.properties)) {
    const info = vscode.workspace.getConfiguration().inspect(id);
    assert.deepEqual(info?.defaultValue, setting.default, id);
  }
  if (process.env.CFS_TEST_STATIC) {
    assert(extension.packageJSON.contributes.snippets.length);
    assert.equal(doc.languageId, 'configforge-cfs');
    await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
    return;
  }
  const diagnostics = () => vscode.languages.getDiagnostics(doc.uri).filter(d => d.source === 'ConfigForge');
  await eventually(() => diagnostics().length > 0, 'Missing CFS diagnostics');
  const end = doc.lineAt(1).range.end;
  const items = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', doc.uri, end);
  assert(items.items.some(item => item.label === 'State'));
  const change = new vscode.WorkspaceEdit();
  change.insert(doc.uri, end, 'State; }');
  assert(await vscode.workspace.applyEdit(change));
  await eventually(() => diagnostics().length === 0, 'Stale CFS diagnostics');
  const formatted = await vscode.commands.executeCommand('vscode.executeFormatDocumentProvider',
    doc.uri, { tabSize: 2, insertSpaces: true });
  const formatting = new vscode.WorkspaceEdit();
  formatting.set(doc.uri, formatted);
  assert(await vscode.workspace.applyEdit(formatting));
  assert(doc.getText().includes('  mode: State;'), JSON.stringify({ text: doc.getText(), formatted }));
  const tokens = await vscode.commands.executeCommand('vscode.provideDocumentSemanticTokens', doc.uri);
  assert(tokens?.data?.length >= 20);
  const typo = new vscode.WorkspaceEdit();
  const index = doc.getText().lastIndexOf('State');
  const range = new vscode.Range(doc.positionAt(index), doc.positionAt(index + 5));
  typo.replace(doc.uri, range, 'Stte');
  assert(await vscode.workspace.applyEdit(typo));
  await eventually(() => diagnostics().length > 0, 'Expected unknown type');
  await eventually(async () => {
    const actions = await vscode.commands.executeCommand('vscode.executeCodeActionProvider',
      doc.uri, range, 'quickfix');
    return actions.some(action => action.title.includes('Stte') && action.title.includes('State'));
  }, 'Missing State quick fix');
  await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
}

async function checkProjectData() {
  const fs = require('node:fs/promises');
  const path = require('node:path');
  const root = process.env.CFS_TEST_PROJECT;
  if (!process.env.AGENT_WORK || path.dirname(root) !== process.env.AGENT_WORK) return;
  const create = (file, text) => fs.writeFile(path.join(root, file), text, { flag: 'wx' });
  await create('ConfigForge.yaml', `project: {name: Example, input: "."}
assets: {require_existing: true, case_sensitive: true, search_paths: [{name: game, root: "."}]}
asset_kinds: {Icon: {search_paths: [game], require_sidecars: ["{path}.meta"]}}
tables:
  pics:
    kind: collection
    sources: [{ path: pics.csv }]
    fields:
      id: int
      art: {type: asset, asset_kind: Icon, default: "icon.png"}
    indexes: {pk: {fields: [id], unique: true, primary: true}}
`);
  await create('Icon.png', '');
  await create('Icon.png.meta', '');
  await create('pics.csv', 'id,art\n1,Icon.png\n2,"icon.png"\n');
  const csv = await vscode.workspace.openTextDocument(vscode.Uri.file(path.join(root, 'pics.csv')));
  await vscode.window.showTextDocument(csv);
  const data = () => vscode.languages.getDiagnostics(csv.uri).filter(d => d.source === 'ConfigForge Data');
  await vscode.commands.executeCommand('configforge.validateProject');
  await eventually(() => data().length === 1, 'Missing CSV diagnostics');
  const schema = await vscode.workspace.openTextDocument(vscode.Uri.file(path.join(root, 'ConfigForge.yaml')));
  const problem = vscode.languages.getDiagnostics(schema.uri).find(d => d.source === 'ConfigForge Data');
  assert(problem);
  assert.equal(schema.getText(problem.range), 'icon.png');
  const fixes = await vscode.commands.executeCommand('vscode.executeCodeActionProvider', schema.uri, problem.range);
  const change = fixes.find(a => a.title === 'Replace icon.png with Icon.png');
  assert(change?.edit && await vscode.workspace.applyEdit(change.edit));
  assert(await schema.save());
  await vscode.commands.executeCommand('configforge.validateProject');
  await eventually(() => data().length === 1, 'Missing CSV diagnostics after YAML repair');
  assert(!vscode.languages.getDiagnostics(schema.uri).some(d => d.source === 'ConfigForge Data'));
  const range = data()[0].range;
  assert.equal(csv.getText(range), '"icon.png"');
  const actions = await vscode.commands.executeCommand('vscode.executeCodeActionProvider', csv.uri, range);
  const fix = actions.find(a => a.title === 'Replace icon.png with Icon.png');
  assert(fix?.edit && await vscode.workspace.applyEdit(fix.edit));
  assert(csv.getText().includes('2,"Icon.png"'));
  assert(await csv.save());
  await vscode.commands.executeCommand('configforge.validateProject');
  await eventually(() => data().length === 0, 'Stale CSV diagnostics');
  if (vscode.workspace.getConfiguration('configforge', csv.uri).get('validation.onSave')) {
    const typo = new vscode.WorkspaceEdit();
    typo.replace(csv.uri, range, '"icon.png"');
    assert(await vscode.workspace.applyEdit(typo));
    assert(await csv.save());
    await eventually(() => data().length === 1, 'Missing CSV diagnostics on save');
  }
  console.log('CFS extension data test passed');
}

async function checkCellHelp(doc, checks) {
  const legend = await vscode.commands.executeCommand('vscode.provideDocumentSemanticTokensLegend', doc.uri);
  const result = await vscode.commands.executeCommand('vscode.provideDocumentSemanticTokens', doc.uri);
  const tokens = [];
  let line = 0, col = 0;
  for (let i = 0; i < result.data.length; i += 5) {
    const [delta, start, length, kind] = result.data.slice(i, i + 4);
    line += delta;
    col = delta ? start : col + start;
    tokens.push([doc.getText(new vscode.Range(line, col, line, col + length)), legend.tokenTypes[kind]]);
  }
  for (const [value, type, expected] of checks) {
    assert(tokens.some(([v, k]) => v === value && k === type), JSON.stringify(tokens));
    const pos = doc.positionAt(doc.getText().indexOf(value) + 1);
    const hovered = await vscode.commands.executeCommand('vscode.executeHoverProvider', doc.uri, pos);
    assert(hovered.some(h => h.contents.some(c => c.value?.replaceAll('&nbsp;', ' ').includes(expected))), String(hovered[0]?.contents[0]?.value) + JSON.stringify(hovered));
  }
}

async function checkDataErrors() {
  const root = vscode.Uri.file(process.env.CFS_TEST_PROJECT);
  const open = name => vscode.workspace.openTextDocument(vscode.Uri.joinPath(root, name));
  const uses = await open('uses.csv'), items = await open('items.csv');
  await vscode.commands.executeCommand('configforge.openSheet', vscode.Uri.joinPath(root, 'links.xlsx'));
  const sheet = vscode.window.activeTextEditor.document;
  assert.equal(sheet.uri.scheme, 'configforge-sheet');
  const errors = doc => vscode.languages.getDiagnostics(doc.uri).filter(d => d.source === 'ConfigForge Data');
  await vscode.commands.executeCommand('configforge.validateProject');
  await eventually(() => errors(sheet).length === 3, 'Missing Excel cell diagnostics');
  const changes = new vscode.WorkspaceEdit();
  for (const [doc, value, title] of [
    [sheet, 'Bsy', 'Copy Busy for Links R3C3'],
    [sheet, '9', 'Copy 2 for Links R3C2'],
    [sheet, 'Str.svg', 'Copy Star.svg for Links R3C4'],
    [items, 'Bsy', 'Replace Bsy with Busy'],
    [uses, '"49"', 'Replace 49 with 42'],
    [uses, 'Str.svg', 'Replace Str.svg with Star.svg']
  ]) {
    const issue = errors(doc).find(d => doc.getText(d.range) === value);
    assert(issue, 'Missing diagnostic ' + value);
    const actions = await vscode.commands.executeCommand('vscode.executeCodeActionProvider', doc.uri, issue.range);
    const fix = actions.find(a => a.title === title);
    assert(fix, title + ' / ' + actions.map(a => a.title).join(', '));
    if (doc === sheet) {
      assert(!fix.edit && fix.command.command === 'configforge.copySheetFix');
    } else {
      for (const change of fix.edit.get(doc.uri)) changes.replace(doc.uri, change.range, change.newText);
    }
  }
  assert(await vscode.workspace.applyEdit(changes));
  assert(uses.getText().includes('1,"42",Star.svg'));
  assert(items.getText().includes('2,Busy'));
  assert(await items.save() && await uses.save());
  await vscode.commands.executeCommand('configforge.validateProject');
  await eventually(() => !errors(uses).length && !errors(items).length && errors(sheet).length === 3,
    'Expected only the three Excel diagnostics after CSV repairs');
  console.log('CFS extension cell repair test passed');
}

async function checkNestedErrors() {
  const root = vscode.Uri.file(process.env.CFS_TEST_PROJECT);
  const csv = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(root, 'bundles.csv'));
  await vscode.window.showTextDocument(csv);
  await vscode.commands.executeCommand('configforge.openSheet', vscode.Uri.joinPath(root, 'bundles.xlsx'));
  const sheet = vscode.window.activeTextEditor.document;
  const errors = doc => vscode.languages.getDiagnostics(doc.uri).filter(d => d.source === 'ConfigForge Data');
  const validate = () => vscode.commands.executeCommand('configforge.validateProject');
  await validate();
  const changes = new vscode.WorkspaceEdit();
  for (const doc of [sheet, csv]) {
    const diagnostics = errors(doc);
    const comma = diagnostics.find(d => doc.getText(d.range) === ',');
    assert(comma, 'Missing trailing comma');
    const repairs = await vscode.commands.executeCommand('vscode.executeCodeActionProvider', doc.uri, comma.range);
    if (doc === sheet) {
      const copy = repairs.find(r => r.title === 'Copy corrected JSON for Bundles R6C2');
      assert(!copy.edit && copy.command.arguments.at(-1) === '[42]');
    } else {
      const fix = repairs.find(r => r.title === 'Remove trailing JSON comma');
      for (const change of fix.edit.get(doc.uri)) changes.replace(doc.uri, change.range, change.newText);
    }
    const matches = diagnostics.filter(d => doc.getText(d.range) === '49');
    assert.equal(matches.length, 2, JSON.stringify(diagnostics.map(d => doc.getText(d.range))));
    assert(!matches[0].range.isEqual(matches[1].range));
    for (const [before, after, field] of [
      ['49', '42', 'links[0]'], ['49', '43', 'links[1]'],
      ['8', '2', 'recipients[0].key'], ['9', '42', 'recipients[1].key'],
      ['Str.svg', 'Star.svg', 'recipients[1].icon'],
      ['Itm', 'Item', 'recipients[0].kind'], ['staet', 'state', 'recipients[0]']
    ]) {
      const issue = diagnostics.find(d => doc.getText(d.range) === before && d.message.includes(field));
      assert(issue, before + ' ' + JSON.stringify(diagnostics.map(d => doc.getText(d.range))));
      const actions = await vscode.commands.executeCommand('vscode.executeCodeActionProvider', doc.uri, issue.range);
      const fix = actions.find(a => doc === sheet ? a.title.startsWith('Copy ' + after + ' for Bundles ')
        : a.title === 'Replace ' + before + ' with ' + after);
      assert(fix, before + ' ' + actions.map(a => a.title).join(', '));
      if (before === '8') assert(!actions.some(a => a.title.includes('42')));
      if (doc === sheet) assert(!fix.edit && fix.command.command === 'configforge.copySheetFix');
      else for (const change of fix.edit.get(doc.uri)) {
        assert(issue.range.isEqual(change.range));
        changes.replace(doc.uri, change.range, change.newText);
      }
    }
  }
  assert(await vscode.workspace.applyEdit(changes));
  assert(csv.getText().includes('1,"[42,43]"'));
  assert(await csv.save());
  await validate();
  assert.equal(errors(csv).length, 0, JSON.stringify(errors(csv)));
  assert.equal(errors(sheet).length, 8);
  console.log('CFS extension nested repair test passed');
}

async function checkElements(root, links) {
  const csv = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(root, 'bundles.csv'));
  await vscode.commands.executeCommand('configforge.openSheet', vscode.Uri.joinPath(root, 'bundles.xlsx'));
  const sheet = vscode.window.activeTextEditor.document;
  assert.equal(sheet.uri.query, 'Bundles');
  const query = (cmd, doc, offset) => vscode.commands.executeCommand('vscode.execute' + cmd + 'Provider',
    doc.uri, doc.positionAt(offset));
  for (const doc of [csv, sheet]) {
    const text = doc.getText();
    await checkCellHelp(doc, [['recipients', 'property', 'Bundle.recipients'],
      ['Item', 'enumMember', 'Active branch'], ['43', 'interface', 'Foreign key']]);
    const first = text.indexOf('[') + 1;
    const item = text.indexOf(':2') + 1;
    const link = text.indexOf(':4') + 1;
    for (const at of [first, first + 3, link]) {
      const defs = await query('Definition', doc, at);
      assert.equal(defs.length, 1);
      assert.equal(defs[0].uri.toString(), links.uri.toString());
      assert.equal(links.getText(defs[0].range), text.slice(at, at + 2));
    }
    const [def] = await query('Definition', doc, item);
    assert(def.uri.fsPath.endsWith('items.csv'));
    const options = async at => (await query('CompletionItem', doc, at)).items.map(i => i.label);
    assert.deepEqual(await options(item), ['2']);
    assert.deepEqual((await options(link)).sort(), ['42', '43']);
    assert.deepEqual((await options(first)).sort(), ['42', '43']);
    const [property] = await query('Definition', doc, text.indexOf('key'));
    assert(property.uri.fsPath.endsWith('ConfigForge.cfs'));
    const schema = await vscode.workspace.openTextDocument(property.uri);
    assert.equal(schema.getText(property.range), 'key');
    const uses = await query('Reference', schema, schema.offsetAt(property.range.start));
    assert(uses.some(r => r.uri.toString() === csv.uri.toString() && csv.getText(r.range) === 'key'));
    assert(uses.some(r => r.uri.toString() === sheet.uri.toString() && sheet.getText(r.range) === 'key'));
    assert((await options(text.indexOf('key'))).includes('key'));
    const [asset] = await query('Definition', doc, text.indexOf('Moon.svg'));
    assert(asset.uri.fsPath.endsWith('Moon.svg'));
    assert((await options(text.indexOf('Moon.svg'))).includes('Star.svg'));
    const [state] = await query('Definition', doc, text.indexOf('Busy'));
    assert(state.uri.fsPath.endsWith('Types.yaml'));
    assert((await options(text.indexOf('Busy'))).includes('Ready'));
    const refs = await query('Reference', doc, first);
    assert(refs.some(r => r.uri.toString() === csv.uri.toString() && csv.getText(r.range) === text.slice(first, first + 2)));
    assert(refs.some(r => r.uri.toString() === sheet.uri.toString() && sheet.getText(r.range) === text.slice(first, first + 2)));
  }
  await vscode.window.showTextDocument(csv);
  const text = csv.getText();
  const pos = text.indexOf('Item');
  const change = new vscode.WorkspaceEdit();
  change.replace(csv.uri, new vscode.Range(csv.positionAt(pos), csv.positionAt(pos + 4)), 'Link');
  assert(await vscode.workspace.applyEdit(change));
  const at = text.indexOf(':2') + 1;
  const defs = await query('Definition', csv, at);
  assert.equal(defs.length, 0);
  const items = (await query('CompletionItem', csv, at)).items;
  assert.deepEqual(items.map(i => i.label).sort(), ['42', '43']);
  const fix = items.find(i => i.label === '43');
  const edit = new vscode.WorkspaceEdit();
  edit.replace(csv.uri, fix.range.replacing || fix.range, fix.insertText);
  assert(await vscode.workspace.applyEdit(edit));
  assert.equal(csv.getText(), text.replace('Item', 'Link').replace(':2', ':43'));
  await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
  console.log('CFS extension nested navigation passed');
}

async function checkNavigation() {
  const root = vscode.Uri.file(process.env.CFS_TEST_PROJECT);
  const open = name => vscode.workspace.openTextDocument(vscode.Uri.joinPath(root, name));
  const uses = await open('uses.csv');
  const items = await open('items.csv');
  await vscode.window.showTextDocument(uses);
  const at = (doc, value) => {
    const offset = doc.getText().indexOf(value);
    assert(offset >= 0, value);
    return doc.positionAt(offset + 1);
  };
  const query = (method, doc, value) => vscode.commands.executeCommand(
    'vscode.execute' + method + 'Provider', doc.uri, at(doc, value));
  const labels = async (doc, value) => (await query('CompletionItem', doc, value)).items.map(i => i.label);
  const [link] = await query('Definition', uses, '42');
  assert.equal(link?.uri.scheme, 'configforge-sheet');
  const sheet = await vscode.workspace.openTextDocument(link.uri);
  assert.equal(sheet.getText(link.range), '42');
  await checkElements(root, sheet);
  await checkCellHelp(uses, [['42', 'interface', 'Foreign key'], ['Star.svg', 'namespace', 'Sidecars']]);
  await checkCellHelp(items, [['Busy', 'enumMember', 'Enum State']]);
  await checkCellHelp(sheet, [['42', 'interface', 'Target key'], ['Busy', 'enumMember', 'Enum State'],
    ['Star.svg', 'namespace', 'Asset Icon']]);
  const values = await query('CompletionItem', uses, '42');
  const next = values.items.find(i => i.label === '43');
  assert.equal(next?.insertText, '"43"');
  const [def] = await query('Definition', items, 'Busy');
  assert(def.uri.fsPath.endsWith('Types.yaml'));
  const types = await open('Types.yaml');
  assert.equal(types.getText(def.range), 'Busy');
  assert((await labels(items, 'Busy')).includes('Ready'));
  assert((await query('Reference', types, 'Busy')).some(r => r.uri.scheme === 'configforge-sheet'));
  assert((await query('Reference', sheet, '42')).some(r => r.uri.fsPath.endsWith('uses.csv')));
  assert((await query('Reference', uses, 'Star.svg')).some(r => r.uri.scheme === 'configforge-sheet'));
  assert((await query('Definition', sheet, 'Star.svg')).some(r => r.uri.fsPath.endsWith('Star.svg')));
  assert((await query('Definition', sheet, 'Busy')).some(r => r.uri.fsPath.endsWith('Types.yaml')));
  const art = await labels(sheet, 'Star.svg');
  assert(art.includes('Moon.svg') && !art.includes('Sun.svg'));
  const pos = sheet.positionAt(sheet.getText().indexOf('item_id=2') + 'item_id='.length);
  const foreign = await vscode.commands.executeCommand('vscode.executeDefinitionProvider', sheet.uri, pos);
  assert(foreign.some(r => r.uri.fsPath.endsWith('items.csv') && items.getText(r.range) === '2'));
  await vscode.commands.executeCommand('configforge.openSheet', vscode.Uri.joinPath(root, 'links.xlsx'));
  assert.equal(vscode.window.activeTextEditor.document.uri.toString(), sheet.uri.toString());
  await vscode.window.showTextDocument(uses);
  const edit = new vscode.WorkspaceEdit();
  edit.replace(uses.uri, new vscode.Range(2, 2, 2, 6), '"43"');
  assert(await vscode.workspace.applyEdit(edit));
  const [updated] = await query('Definition', uses, '43');
  assert.equal(sheet.getText(updated.range), '43');
  await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
  console.log('CFS extension navigation test passed');
}

async function checkImports() {
  const root = vscode.Uri.file(process.env.CFS_TEST_PROJECT);
  const main = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(root, 'ConfigForge.cfs'));
  const yaml = vscode.Uri.joinPath(root, 'Types.yaml');
  await vscode.window.showTextDocument(main);
  const pos = main.positionAt(main.getText().indexOf('State') + 1);
  const definitions = () => vscode.commands.executeCommand('vscode.executeDefinitionProvider', main.uri, pos);
  await eventually(async () => (await definitions()).some(d => d.uri.fsPath === yaml.fsPath), 'Missing YAML definition');
  const rename = await vscode.commands.executeCommand('vscode.executeDocumentRenameProvider',
    main.uri, pos, 'NewState');
  assert.equal(rename.get(main.uri)[0].newText, 'NewState');
  assert.equal(rename.get(yaml)[0].newText, 'NewState');
  const fieldPos = main.positionAt(main.getText().indexOf('id: uint32'));
  const indexPos = main.positionAt(main.getText().indexOf('(id)') + 1);
  const targets = await vscode.commands.executeCommand('vscode.executeDefinitionProvider', main.uri, indexPos);
  assert(targets.some(d => d.uri.fsPath === main.uri.fsPath && d.range.start.isEqual(fieldPos)));
  const refs = await vscode.commands.executeCommand('vscode.executeReferenceProvider', main.uri, fieldPos);
  assert(refs.some(r => r.uri.fsPath === main.uri.fsPath && r.range.start.isEqual(indexPos)));
  const columns = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', main.uri, indexPos);
  assert(columns.items.some(item => item.label === 'state'));
  const field = await vscode.commands.executeCommand('vscode.executeDocumentRenameProvider',
    main.uri, fieldPos, 'item_id');
  assert.equal(field.size, 1);
  assert.deepEqual(field.get(main.uri).map(e => [main.getText(e.range), e.newText]),
    [['id', 'item_id'], ['id', 'item_id']]);
  const hover = await vscode.commands.executeCommand('vscode.executeHoverProvider', main.uri, indexPos);
  assert(hover.some(h => h.contents.some(c => (c.value || c).includes('uint32'))));
  const typo = new vscode.WorkspaceEdit();
  const tokenRange = main.getWordRangeAtPosition(indexPos);
  typo.replace(main.uri, tokenRange, 'idd');
  assert(await vscode.workspace.applyEdit(typo));
  const fieldErrors = () => vscode.languages.getDiagnostics(main.uri)
    .filter(d => d.source === 'ConfigForge' && d.message.includes('idd'));
  await eventually(() => fieldErrors().length === 1, 'Missing index field diagnostic');
  const actions = await vscode.commands.executeCommand('vscode.executeCodeActionProvider',
    main.uri, fieldErrors()[0].range, 'quickfix');
  const fix = actions.find(a => a.title === 'Change idd to id');
  assert(fix && fix.edit && await vscode.workspace.applyEdit(fix.edit));
  await eventually(() => fieldErrors().length === 0, 'Stale index diagnostic');
  assert.equal(main.getText(tokenRange), 'id');
  const sample = new vscode.WorkspaceEdit();
  sample.insert(main.uri, main.positionAt(main.getText().length),
    '\nasset_kind Icon {}\nstruct Art { icon: asset; item: string @ref(items); }\n');
  assert(await vscode.workspace.applyEdit(sample));
  const errors = () => vscode.languages.getDiagnostics(main.uri).filter(d => d.source === 'ConfigForge');
  for (const [issue, title] of [['requires asset_kind', 'Use asset kind Icon'],
    ['Incompatible foreign key', 'Change source field type to uint32']]) {
    await eventually(() => errors().some(d => d.message.includes(issue)), 'Missing ' + issue);
    const problem = errors().find(d => d.message.includes(issue));
    const choices = await vscode.commands.executeCommand('vscode.executeCodeActionProvider',
      main.uri, problem.range, 'quickfix');
    const choice = choices.find(a => a.title === title);
    assert(choice?.edit && await vscode.workspace.applyEdit(choice.edit), title);
    await eventually(() => !errors().some(d => d.message.includes(issue)), 'Stale ' + issue);
  }
  await eventually(() => errors().length === 0, 'Unexpected schema diagnostic');
  assert(main.getText().includes('item: uint32 @ref(items)'));
  const types = await vscode.workspace.openTextDocument(yaml);
  await vscode.window.showTextDocument(types);
  const change = new vscode.WorkspaceEdit();
  const i = types.getText().indexOf('State');
  change.replace(yaml, new vscode.Range(types.positionAt(i), types.positionAt(i + 5)), 'NewState');
  assert(await vscode.workspace.applyEdit(change));
  await eventually(async () => (await definitions()).length === 0, 'Stale imported definition');
  const items = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', main.uri, pos);
  assert(items.items.some(item => item.label === 'NewState'));
  await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
}

async function addWorkbookList(root, entry, raw) {
  const path = require('node:path');
  const fs = require('node:fs/promises');
  const { rewrite } = require('./workbook.cjs');
  const book = path.join(root, 'bundles.xlsx');
  const payload = JSON.parse(raw);
  payload.icons = ['Moon.svg', 'Star.svg', 'Moon.svg'];
  await fs.writeFile(entry, (await fs.readFile(entry, 'utf8')).replace('struct Bundle {',
    'struct Bundle {\n    icons: asset[] @asset_kind(Icon);'));
  await fs.writeFile(book, await rewrite(await fs.readFile(book), [
    { sheet: 'Bundles', row: 3, column: 3, before: raw, after: JSON.stringify(payload) }
  ]));
}

async function checkRename() {
  const path = require('node:path');
  const fs = require('node:fs/promises');
  const { invoke } = require('./project.cjs');
  const { makeIndex, prepare } = require('./navigation.cjs');
  const { planDataRename } = await vscode.extensions.getExtension('configforge.configforge-cfs').activate();
  const run = async (folder, index, selection, next, confirm) =>
    require('./data-rename.cjs').run(folder, index, await planDataRename(index, selection), next, confirm);
  const folder = vscode.workspace.workspaceFolders[0];
  const root = await fs.realpath(folder.uri.fsPath);
  assert(process.env.AGENT_WORK && root === path.join(await fs.realpath(process.env.AGENT_WORK), 'editor'));
  const entry = path.join(root, 'ConfigForge.cfs');
  await fs.appendFile(entry, '\nenum Local { North, South }\ncollection local {\n source csv("local.csv");\n id: uint32;\n mode: Local;\n primary unique index pk(id);\n}\n');
  const local = path.join(root, 'local.csv');
  await fs.writeFile(local, 'id,mode\n,\n1,North\n');
  async function load() {
    const index = makeIndex();
    await prepare({ ...await invoke(folder, entry, undefined, '--index-data'), entry }, root, index);
    return index;
  }
  let index = await load();
  function cell(table, field, value) {
    const c = [...index.files.values()].flat().find(c => c.table === table && c.field === field && c.value === value);
    assert(c, [table, field, value].join(' '));
    return c;
  }
  const read = file => fs.readFile(path.join(root, file), 'utf8');
  const yes = async () => true;
  const snapshot = () => Promise.all([...index.inputs].map(file => fs.readFile(file)));
  const original = await snapshot();
  const key = [cell('bundles', 'payload.recipients[1].key', '42')];
  await assert.rejects(run(folder, index, key, '43', yes), /already exists/);
  await assert.rejects(run(folder, index, key, '4294967296', yes), /outside the range/);
  const stalePlan = await planDataRename(index, key);
  const validate = stalePlan.validate;
  stalePlan.validate = async next => {
    await validate(next);
    await fs.appendFile(local, '\n');
  };
  await assert.rejects(require('./data-rename.cjs').run(folder, index, stalePlan, '44', yes), /Project changed/);
  await fs.writeFile(local, 'id,mode\n,\n1,North\n');
  assert.equal(await run(folder, index, key, '44', async detail => {
    assert(detail.includes('links.xlsx') && detail.includes('uses.csv'));
    return false;
  }), false);
  assert.deepEqual(await snapshot(), original);
  await assert.rejects(run(folder, index, key, '44', async () => {
    await fs.appendFile(local, '\n');
    return true;
  }), /changed during preview/);
  await fs.writeFile(local, 'id,mode\n,\n1,North\n');
  assert.deepEqual(await snapshot(), original);
  await assert.rejects(run(folder, index, [cell('items', 'id', '2')], '101', yes), /validation failed/);
  assert.deepEqual(await snapshot(), original);
  async function rename(c, next) {
    assert(await run(folder, index, [c], next, yes));
    index = await load();
  }
  await rename(key[0], '44');
  assert((await read('uses.csv')).includes('"44"'));
  cell('links', 'id', '44');
  await rename(cell('bundles', 'payload.recipients[1].state', 'Busy'), 'Occupied');
  assert((await read('Types.yaml')).includes('Occupied'));
  cell('items', 'state', 'Occupied');
  await rename(cell('sheet_bundles', 'payload.recipients[0].kind', 'Item'), 'Product');
  assert((await read('ConfigForge.cfs')).includes('value = Product'));
  const icon = cell('uses', 'icon', 'Star.svg');
  await assert.rejects(run(folder, index, [icon], 'Sun.svg', yes), /existing asset/);
  await rename(icon, 'Moon.svg');
  for (const table of ['bundles', 'sheet_bundles']) {
    const i = table === 'bundles' ? 0 : 1;
    cell(table, 'links[' + i + ']', '44');
    cell(table, 'links[' + (1-i) + ']', '43');
    cell(table, 'payload.recipients[0].key', '2');
    cell(table, 'payload.recipients[0].kind', 'Product');
    cell(table, 'payload.recipients[1].key', i ? '43' : '44');
    cell(table, 'payload.recipients[' + (1-i) + '].state', 'Occupied');
    cell(table, 'payload.recipients[' + (1-i) + '].icon', 'Moon.svg');
  }
  const { runAsset } = require('./data-rename.cjs');
  const { source } = require('./asset-rename.cjs');
  const { reindex } = require('./navigation.cjs');
  const art = name => path.join(root, 'art', name);
  const asset = art('Moon.svg');
  await fs.appendFile(entry, '\ncollection gallery {\n source csv("gallery.csv");\n id: uint32;\n icons: asset[] @asset_kind(Icon);\n primary unique index pk(id);\n}\n');
  await fs.writeFile(path.join(root, 'gallery.csv'), 'id,icons\n,\n1,"[""Moon.svg"",""Star.svg"",""Moon.svg""]"\n');
  await addWorkbookList(root, entry, cell('sheet_bundles', 'payload.recipients[0].icon', 'Moon.svg').rawCell);
  index = await load();
  assert.equal(source(index, asset + '.meta', []), asset);
  assert.equal(source(index, '', [cell('gallery', 'icons[2]', 'Moon.svg')]), asset);
  const saved = await snapshot();
  const pair = file => Promise.all([fs.readFile(file), fs.readFile(file + '.meta')]);
  const contents = await pair(asset);
  const move = (name, confirm = yes, check = reindex) => runAsset(folder, index, asset, name, confirm, check);
  await assert.rejects(move('../Escape.svg'), /filename/);
  await assert.rejects(move('Star.svg'), /already/);
  await fs.writeFile(art('Blocked.svg.meta'), 'reserved');
  await assert.rejects(move('Blocked.svg'), /already exists/);
  assert.equal(await read('art/Blocked.svg.meta'), 'reserved');
  assert.equal(await move('Orbit.svg', async detail => {
    for (const word of ['Orbit.svg.meta', 'gallery.csv', 'bundles.xlsx', 'bundles.csv', 'uses.csv', 'links.xlsx']) {
      assert(detail.includes(word), word);
    }
    return false;
  }), false);
  await assert.rejects(move('Orbit.svg', async () => {
    await fs.appendFile(asset + '.meta', 'changed externally');
    return true;
  }), /changed during preview/);
  await fs.writeFile(asset + '.meta', contents[1]);
  assert.deepEqual(await snapshot(), saved);
  await assert.rejects(move('Orbit.svg', yes, async () => {
    assert.deepEqual(await pair(art('Orbit.svg')), contents);
    return makeIndex();
  }), /did not resolve/);
  assert.deepEqual(await snapshot(), saved);
  assert.deepEqual(await pair(asset), contents);
  assert(await move('Orbit.svg'));
  assert.deepEqual(await pair(art('Orbit.svg')), contents);
  await assert.rejects(fs.stat(asset), { code: 'ENOENT' });
  await assert.rejects(fs.stat(asset + '.meta'), { code: 'ENOENT' });
  index = await load();
  cell('gallery', 'icons[0]', 'Orbit.svg');
  cell('gallery', 'icons[1]', 'Star.svg');
  cell('gallery', 'icons[2]', 'Orbit.svg');
  cell('sheet_bundles', 'payload.icons[0]', 'Orbit.svg');
  cell('sheet_bundles', 'payload.icons[1]', 'Star.svg');
  cell('sheet_bundles', 'payload.icons[2]', 'Orbit.svg');
  for (const table of ['bundles', 'sheet_bundles']) for (const i of [0, 1]) {
    cell(table, 'payload.recipients[' + i + '].icon', 'Orbit.svg');
  }
  assert(await runAsset(folder, index, art('Orbit.svg'), 'orbit.svg', yes, reindex));
  assert((await fs.readdir(art(''))).includes('orbit.svg.meta'));
  assert((await read('uses.csv')).includes('orbit.svg'));
  index = await load();
  const moveInto = (from, destination, confirm = yes, check = reindex) =>
    runAsset(folder, index, art(from), path.basename(from), confirm, check, { folder: destination });
  const renameDir = (dir, name, confirm = yes, check = reindex) =>
    runAsset(folder, index, art(dir), name, confirm, check, { directory: true });
  await fs.mkdir(art('Icons/small/empty'), { recursive: true });
  await fs.mkdir(art('Taken'));
  await fs.writeFile(art('Icons/notes.txt'), 'keep');
  await fs.writeFile(art('Taken/orbit.svg.meta'), 'other');
  await assert.rejects(moveInto('orbit.svg', root), /configured asset roots/);
  await assert.rejects(moveInto('orbit.svg', art('Taken')), /already exists/);
  await assert.rejects(renameDir('', 'Assets'), /configured root/);
  const beforeMove = await snapshot();
  await fs.mkdir(art('New'));
  await assert.rejects(moveInto('orbit.svg', art('New'), async () => {
    await fs.rename(art('New'), art('Moved'));
    await fs.mkdir(art('New'));
    return true;
  }), /folder changed during preview/);
  assert.equal(await moveInto('orbit.svg', art('Icons'), async detail => {
    assert(detail.includes('Icons') && detail.includes('orbit.svg.meta') && detail.includes('payload.icons[2]'));
    return false;
  }), false);
  await assert.rejects(moveInto('orbit.svg', art('Icons'), yes, async () => makeIndex()), /did not resolve/);
  assert.deepEqual(await pair(art('orbit.svg')), contents);
  assert.deepEqual(await snapshot(), beforeMove);
  assert(await moveInto('orbit.svg', art('Icons')));
  assert.deepEqual(await pair(art('Icons/orbit.svg')), contents);
  index = await load();
  cell('gallery', 'icons[0]', 'Icons/orbit.svg');
  cell('sheet_bundles', 'payload.icons[2]', 'Icons/orbit.svg');
  assert(await moveInto('Star.svg', art('Icons/small')));
  index = await load();
  const beforeDir = await snapshot();
  await assert.rejects(renameDir('Icons', 'Taken'), /already exists/);
  await assert.rejects(renameDir('Icons', 'Sprites', async () => {
    await fs.appendFile(art('Icons/notes.txt'), ' this');
    return true;
  }), /changed during preview/);
  await assert.rejects(renameDir('Icons', 'Sprites', yes, async () => makeIndex()), /did not resolve/);
  assert.deepEqual(await snapshot(), beforeDir);
  assert.deepEqual(await pair(art('Icons/orbit.svg')), contents);
  assert(await renameDir('Icons', 'Sprites'));
  index = await load();
  assert(await renameDir('Sprites', 'sprites'));
  index = await load();
  assert((await fs.stat(art('sprites/small/empty'))).isDirectory());
  assert.equal(await read('art/sprites/notes.txt'), 'keep this');
  assert.deepEqual(await pair(art('sprites/orbit.svg')), contents);
  await pair(art('sprites/small/Star.svg'));
  for (const [table, prefix] of [['gallery', ''], ['sheet_bundles', 'payload.']]) {
    cell(table, prefix + 'icons[0]', 'sprites/orbit.svg');
    cell(table, prefix + 'icons[1]', 'sprites/small/Star.svg');
    cell(table, prefix + 'icons[2]', 'sprites/orbit.svg');
  }
  for (const table of ['bundles', 'sheet_bundles']) for (const i of [0, 1]) {
    cell(table, 'payload.recipients[' + i + '].icon', 'sprites/orbit.svg');
  }
  cell('uses', 'icon', 'sprites/orbit.svg');
  assert(await moveInto('sprites/orbit.svg', art('')));
  index = await load();
  cell('uses', 'icon', 'orbit.svg');
  cell('gallery', 'icons[1]', 'sprites/small/Star.svg');
  const extra = path.join(root, 'extra');
  await fs.mkdir(extra);
  await fs.writeFile(entry, (await read('ConfigForge.cfs'))
    .replace('root = "art" }', 'root = "art", mount = "/Game" }, { name = extra, root = "extra", mount = "/Extra" }')
    .replace('search_paths = [game];', 'search_paths = [game, extra];'));
  index = await load();
  const beforeRoot = await snapshot();
  assert(await moveInto('orbit.svg', extra, async detail => detail.includes('keep their spelling')));
  assert.deepEqual(await snapshot(), beforeRoot);
  assert.deepEqual(await pair(path.join(extra, 'orbit.svg')), contents);
  index = await load();
  assert.equal(cell('uses', 'icon', 'orbit.svg').assetGroup.key[1], path.join(extra, 'orbit.svg'));
  const doc = await vscode.workspace.openTextDocument(local);
  await vscode.window.showTextDocument(doc);
  // Disk writes above can still be delivering file watcher invalidations.
  let edits;
  await eventually(async () => {
    try {
      edits = await vscode.commands.executeCommand('vscode.executeDocumentRenameProvider',
        doc.uri, new vscode.Position(2, 3), 'West');
      return !!edits;
    } catch (error) {
      if (error.message !== 'No result.') throw error;
      return false;
    }
  }, 'Missing text rename after asset index refresh');
  assert.equal(edits.get(doc.uri)[0].newText, 'West');
  assert.equal(edits.get(vscode.Uri.file(entry))[0].newText, 'West');
}

// WorkspaceEdit.renameFile emits VS Code's native will/did pair. Never run
// this test against a user project or the checked-in fixture.
const workspaceHistory = action => vscode.commands.executeCommand('configforge.' + action + 'WorkspaceAssets');

async function checkWindows(role) {
  const fs = require('node:fs/promises');
  const path = require('node:path');
  const { invoke } = require('./project.cjs');
  const folder = vscode.workspace.workspaceFolders[0];
  const root = await fs.realpath(process.env.AGENT_WORK);
  const at = (...parts) => path.join(root, ...parts);
  assert.equal(await fs.realpath(folder.uri.fsPath), at(role));
  const signal = flag => fs.writeFile(at(flag), 'ok');
  const wait = async flag => {
    for (let n = 0; n < 300; n++) {
      if (await fs.stat(at(flag)).catch(() => false)) return;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    assert.fail('Missing other window signal ' + flag);
  };
  const csv = at('peer', 'gallery.csv');
  const lock = at('peer', '~$bundles.xlsx');
  const source = at('editor', 'art', 'Star.svg');
  const target = at('peer', 'art', 'Archive', 'Night.svg');
  const sync = () => vscode.commands.executeCommand('configforge.syncExternalAssets');
  const names = ['gallery.csv', 'uses.csv', 'links.xlsx', 'bundles.csv', 'bundles.xlsx'];
  const snapshot = () => Promise.all(['peer', 'editor'].flatMap(dir => names.map(name => fs.readFile(at(dir, name)))));
  if (role === 'peer') {
    const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(csv));
    const editor = await vscode.window.showTextDocument(doc);
    assert(await editor.edit(edit => edit.insert(new vscode.Position(2, 0), '2,"[""Star.svg""]"\n')));
    assert(doc.isDirty);
    await signal('dirty');
    await wait('blocked');
    assert(doc.isDirty);
    await fs.writeFile(lock, 'test lock', { flag: 'wx' });
    assert(await doc.save());
    await signal('saved');
    await wait('locked');
    await fs.unlink(lock);
    await signal('released');
    await wait('completed');
    assert(!doc.isDirty);
    await eventually(() => doc.getText().includes('Archive/Night.svg'), 'Stale peer CSV');
    const meta = await vscode.workspace.openTextDocument(vscode.Uri.file(at('peer', 'art', 'Archive.meta')));
    const tab = await vscode.window.showTextDocument(meta);
    assert(await tab.edit(edit => edit.insert(new vscode.Position(0, 0), 'unsaved ')));
    assert(meta.isDirty);
    await signal('dirty-meta');
    await wait('blocked-meta');
    assert(meta.isDirty && meta.getText().startsWith('unsaved '));
    await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
    await wait('directory-done');
    await eventually(() => doc.getText().includes('Recovered/Night.svg'), 'Directory change not visible in peer');
    const active = await vscode.window.showTextDocument(doc);
    assert(await active.edit(edit => edit.insert(new vscode.Position(0, 0), 'dirty')));
    await signal('dirty-undo');
    await wait('undo-stopped');
    assert(doc.isDirty);
    await vscode.window.showTextDocument(doc);
    await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
    await eventually(() => workspaceHistory('undo'), 'Peer could not undo the directory move');
    await signal('undone-dir');
    await wait('undone-file');
    await eventually(() => workspaceHistory('redo'), 'Peer could not redo the file move');
    await signal('redone-file');
    await wait('race-ready');
    await signal('race-go');
    const won = await workspaceHistory('redo');
    await signal(won ? 'peer-won' : 'peer-lost');
    await signal('peer-finished');
    await wait('redone-dir');
  } else {
    await wait('dirty');
    const original = await snapshot();
    await fs.rename(source, target);
    assert.equal(await sync(), false);
    await new Promise(resolve => setTimeout(resolve, 1400));
    assert.deepEqual(await snapshot(), original);
    await fs.access(source + '.meta');
    await signal('blocked');
    await wait('saved');
    const saved = await snapshot();
    assert.equal(await sync(), false);
    assert.deepEqual(await snapshot(), saved);
    await fs.access(source + '.meta');
    await signal('locked');
    await wait('released');
    await eventually(async () => (await fs.readFile(csv, 'utf8')).includes('2,"[""Archive/Night.svg""]"') &&
      await fs.stat(target + '.meta').catch(() => false), 'No retry after peer save and unlock');
    await eventually(async () => !(await fs.stat(source + '.meta').catch(() => false)), 'Duplicate sidecar');
    for (const dir of ['peer', 'editor']) {
      assert.deepEqual((await invoke(folder, at(dir, 'ConfigForge.cfs'), undefined, '--check-project')).diagnostics, []);
      for (const file of ['uses.csv', 'bundles.csv', 'gallery.csv']) {
        const text = await fs.readFile(at(dir, file), 'utf8');
        assert(text.includes('Archive/Night.svg') && !text.includes('Star.svg'));
      }
    }
    // File changes can be visible before validation and snapshot publication.
    await eventually(sync, 'First batch did not commit');
    await signal('completed');
    await wait('dirty-meta');
    const before = await snapshot();
    await fs.rename(at('peer', 'art', 'Archive'), at('editor', 'art', 'Recovered'));
    assert.equal(await sync(), false);
    await new Promise(resolve => setTimeout(resolve, 1200));
    assert.deepEqual(await snapshot(), before);
    await fs.access(at('peer', 'art', 'Archive.meta'));
    await signal('blocked-meta');
    await eventually(async () => (await fs.readFile(csv, 'utf8')).includes('Recovered/Night.svg') &&
      await fs.stat(at('editor', 'art', 'Recovered.meta')).catch(() => false), 'Missing retry after revert');
    assert.equal(await fs.readFile(at('editor', 'art', 'Recovered.meta'), 'utf8'), 'folder identity');
    const { reindex } = require('./navigation.cjs');
    for (const dir of ['editor', 'peer']) {
      const project = at(dir, 'ConfigForge.cfs');
      const index = await reindex({ uri: vscode.Uri.file(at(dir)) }, [project]);
      const cells = [...index.files.values()].flat().filter(c => c.value === 'Recovered/Night.svg' &&
        c.assetGroup?.key[1] === at('editor', 'art', 'Recovered', 'Night.svg'));
      for (const field of ['icons[1]', 'payload.icons[1]', 'payload.recipients[0].icon', 'payload.recipients[1].icon']) {
        assert(cells.some(c => c.field === field), dir + ' ' + field);
      }
      assert.deepEqual((await invoke(folder, project, undefined, '--check-project')).diagnostics, []);
    }
    await eventually(sync, 'Directory batch did not commit');
    const final = await snapshot();
    await signal('directory-done');
    await wait('dirty-undo');
    assert.equal(await workspaceHistory('undo'), false);
    assert.deepEqual(await snapshot(), final);
    await signal('undo-stopped');
    await wait('undone-dir');
    assert.deepEqual(await snapshot(), before);
    await fs.access(at('peer', 'art', 'Archive.meta'));
    await fs.access(target + '.meta');
    assert(await workspaceHistory('undo'));
    assert.deepEqual(await snapshot(), saved);
    await fs.access(source + '.meta');
    await signal('undone-file');
    await wait('redone-file');
    assert.deepEqual(await snapshot(), before);
    await fs.access(target + '.meta');
    // Both windows request the only remaining redo. Exactly one may commit.
    await signal('race-ready');
    await wait('race-go');
    const won = await workspaceHistory('redo');
    await wait('peer-finished');
    await fs.access(at(won ? 'peer-lost' : 'peer-won'));
    assert.deepEqual(await snapshot(), final);
    await fs.access(at('editor', 'art', 'Recovered.meta'));
    await signal('redone-dir');
  }
  console.log('CFS extension concurrent windows passed', role);
}

async function checkExplorer() {
  const fs = require('node:fs/promises');
  const path = require('node:path');
  const { reindex } = require('./navigation.cjs');
  const { config, invoke } = require('./project.cjs');
  const folder = vscode.workspace.workspaceFolders[0];
  const root = await fs.realpath(folder.uri.fsPath);
  const external = process.env.CFS_TEST_EXTERNAL;
  const resume = external === 'resume-linked';
  assert(process.env.AGENT_WORK && root === path.join(await fs.realpath(process.env.AGENT_WORK), resume ? 'peer' : 'editor'));
  const entry = path.join(root, 'ConfigForge.cfs');
  const file = name => path.join(root, 'art', name);
  const uri = name => vscode.Uri.file(file(name));
  const read = name => fs.readFile(path.join(root, name), 'utf8');
  const exists = name => fs.stat(file(name)).then(() => true, () => false);
  const settings = config(folder);
  const linked = ['linked', 'multi', 'seed-linked'].includes(external);
  const peer = path.join(path.dirname(root), 'peer');
  const destination = name => path.join(peer, 'art', name);
  const setting = external ? 'assets.externalSync' : 'assets.explorerSync';
  const sync = () => vscode.commands.executeCommand('configforge.syncExternalAssets');
  if (resume) {
    await eventually(async () => (await read('uses.csv')).includes('Archive/Night.svg') &&
      await exists('Archive/Night.svg.meta'), 'Missing shared snapshot after switching windows');
    assert(await sync());
    for (const name of ['gallery.csv', 'uses.csv', 'links.xlsx', 'bundles.csv', 'bundles.xlsx']) {
      assert.deepEqual(await fs.readFile(path.join(root, name)), await fs.readFile(path.join(root, '../editor', name)));
    }
    const old = path.join(root, '../editor/art/Star.svg');
    assert(await workspaceHistory('undo'));
    await fs.access(old + '.meta');
    assert((await read('uses.csv')).includes('Star.svg'));
    assert(await workspaceHistory('redo'));
    await fs.access(file('Archive/Night.svg.meta'));
    const next = path.join(root, '../editor/art/Recovered');
    await fs.mkdir(file('Archive/empty'));
    await fs.writeFile(file('Archive/extra.txt'), 'unreferenced');
    assert(await sync());
    if ((await fs.stat(file('Archive'))).dev === (await fs.stat(path.dirname(next))).dev) {
      await fs.rename(file('Archive'), next);
    } else {
      await fs.cp(file('Archive'), next, { recursive: true, force: false, errorOnExist: true });
      await fs.rm(file('Archive'), { recursive: true });
    }
    assert(await sync());
    await fs.writeFile(path.join(next, 'extra.txt'), 'later change');
    assert.equal(await workspaceHistory('undo'), false);
    assert.equal(await fs.readFile(path.join(next, 'extra.txt'), 'utf8'), 'later change');
    await fs.writeFile(path.join(next, 'extra.txt'), 'unreferenced');
    assert(await workspaceHistory('undo'));
    await fs.access(file('Archive/empty'));
    await fs.access(file('Archive.meta'));
    assert(await workspaceHistory('redo'));
    await fs.access(next + '.meta');
    assert.equal(await fs.readFile(path.join(next, 'extra.txt'), 'utf8'), 'unreferenced');
    assert((await read('uses.csv')).includes('Recovered/Night.svg'));
    assert(await workspaceHistory('undo'));
    await fs.rename(file('Archive/Night.svg'), file('Archive/New.svg'));
    assert(await sync());
    assert.equal(await workspaceHistory('redo'), false);
    assert((await read('uses.csv')).includes('Archive/New.svg'));
    console.log('CFS extension linked workspace resume passed');
    return;
  }
  if (external === 'resume-volume') {
    await eventually(async () => (await read('uses.csv')).includes('Volume/Night.svg') &&
      await exists('Volume/Night.svg.meta'), 'Missing offline cross-volume sync');
    assert.deepEqual((await invoke(folder, entry, undefined, '--check-project')).diagnostics, []);
    console.log('CFS extension offline cross-volume sync passed');
    return;
  }
  if (external === 'resume') {
    await eventually(async () => (await read('uses.csv')).includes('Night.svg') && await exists('Night.svg.meta'), 'Missing offline sync');
    assert.deepEqual((await invoke(folder, entry, undefined, '--check-project')).diagnostics, []);
    console.log('CFS extension offline sync passed');
    return;
  }
  if (external === 'multi') await settings.update('assets.explorerSync', 'always', vscode.ConfigurationTarget.Global);
  await settings.update(setting, 'always', vscode.ConfigurationTarget.Global);
  await eventually(() => config(folder).get(setting) === 'always', 'Missing Explorer setting');
  if (external === 'seed') {
    assert(await sync());
    return;
  }
  await fs.mkdir(file('Icons'));
  await fs.mkdir(file('Textures'));
  await fs.writeFile(file('Icons.meta'), 'identity');
  await fs.appendFile(entry, '\ncollection gallery {\n source csv("gallery.csv");\n id: uint32;\n icons: asset[] @asset_kind(Icon);\n primary unique index pk(id);\n}\n');
  await fs.writeFile(path.join(root, 'gallery.csv'), 'id,icons\n,\n1,"[""Moon.svg"",""Star.svg"",""Moon.svg""]"\n');
  const data = await invoke(folder, entry, undefined, '--index-data');
  const raw = data.views[0].rows.find(r => r.table === 'sheet_bundles').cells.find(c => c.field === 'payload').value;
  await addWorkbookList(root, entry, raw);
  if (linked) {
    await fs.mkdir(destination('Archive'), { recursive: true });
    await fs.writeFile(destination('Archive.meta'), 'folder identity');
    const schema = (await read('ConfigForge.cfs')).replace('root = "art" }',
      'root = "art" }, { name = other, root = "../peer/art" }').replace('[game]', '[game, other]');
    await fs.writeFile(entry, schema);
    await fs.writeFile(path.join(peer, 'ConfigForge.cfs'), schema.replace('root = "art"', 'root = "../editor/art"')
      .replace('root = "../peer/art"', 'root = "art"'));
    for (const name of await fs.readdir(root)) {
      if (/\.(csv|xlsx|yaml)$/.test(name)) await fs.copyFile(path.join(root, name), path.join(peer, name));
    }
    if (external !== 'multi') {
      await settings.update('assets.linkedWorkspaces', [root, peer], vscode.ConfigurationTarget.Global);
      await eventually(() => config(folder).get('assets.linkedWorkspaces').includes(peer), 'Missing linked workspace');
    } else assert.equal(vscode.workspace.workspaceFolders[1].uri.fsPath, peer);
  }
  // Link each native file edit to a harmless document so the commands
  // target that workspace undo group even without Explorer keyboard focus.
  const control = vscode.Uri.file(path.join(root, 'control.txt'));
  if (process.env.CFS_TEST_UNDO) {
    await fs.writeFile(control.fsPath, 'move');
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(control));
  }
  async function native(...moves) {
    if (external) {
      for (const [from, to] of moves) await fs.rename(file(from), file(to));
      return;
    }
    const edit = new vscode.WorkspaceEdit();
    if (process.env.CFS_TEST_UNDO) edit.insert(control, new vscode.Position(0, 0), 'test ');
    for (const [from, to] of moves) edit.renameFile(uri(from), uri(to));
    assert(await vscode.workspace.applyEdit(edit), JSON.stringify(moves));
  }
  let physical = file;
  async function checkRefs(star, moon) {
    await eventually(async () => (await read('uses.csv')).includes(',"42",' + star) &&
      (await read('gallery.csv')).includes('""' + moon + '"",""' + star + '"",""' + moon + '""') &&
      // When only the sidecar was moved, table replacement can finish
      // before the extension moves the asset. Wait for both physical files.
      await fs.stat(physical(star)).then(() => true, () => false) &&
      await fs.stat(physical(moon)).then(() => true, () => false) &&
      await fs.stat(physical(star) + '.meta').then(() => true, () => false) &&
      await fs.stat(physical(moon) + '.meta').then(() => true, () => false), 'Missing native sync: ' + star + ', ' + moon);
    // References are visible before verification and cursor publication.
    // The fixture stores every table at the root. Wait for transaction
    // cleanup before issuing a second native move or undo.
    if (process.env.CFS_TEST_UNDO) {
      await eventually(async () => !(await fs.readdir(root)).some(name =>
        name.includes('.configforge-') && name.endsWith('.bak')), 'Explorer transaction did not finish');
    }
    const index = await reindex(folder, [entry]);
    const cells = [...index.files.values()].flat();
    function bound(table, field, value) {
      assert(cells.some(c => c.table === table && c.field === field && c.value === value &&
        c.assetGroup?.key[1] === physical(value)), [table, field, value].join(' '));
    }
    for (const [table, first, second] of [['bundles', moon, star], ['sheet_bundles', star, moon]]) {
      bound(table, 'payload.recipients[0].icon', first);
      bound(table, 'payload.recipients[1].icon', second);
    }
    bound('uses', 'icon', star);
    for (const [i, name] of [moon, star, moon].entries()) {
      bound('gallery', 'icons[' + i + ']', name);
      bound('sheet_bundles', 'payload.icons[' + i + ']', name);
    }
    assert.deepEqual((await invoke(folder, entry, undefined, '--check-project')).diagnostics, []);
  }
  const inputs = ['gallery.csv', 'uses.csv', 'links.xlsx', 'bundles.csv', 'bundles.xlsx'];
  const snapshot = () => Promise.all(inputs.map(name => fs.readFile(path.join(root, name))));
  const states = [];
  async function capture(star, moon, metadata) {
    await checkRefs(star, moon);
    assert.equal(await read('art/' + metadata), 'identity');
    if (external) assert(await sync());
    states.push({ star, moon, metadata, bytes: await snapshot() });
  }
  await capture('Star.svg', 'Moon.svg', 'Icons.meta');
  if (linked) {
    if (external === 'seed-linked') return;
    const { exclusive } = require('./asset-workspaces.cjs');
    const lockState = { shared: true, file: path.join(path.dirname(root), 'test-lease') };
    const stale = { host: require('node:os').hostname(), pid: 2147483647 };
    await fs.writeFile(lockState.file + '.lock', JSON.stringify(stale));
    await exclusive(lockState, async () => {
      await lockState.assertLock();
      await assert.rejects(exclusive(lockState, () => assert.fail('Overlapping write')), { code: 'EBUSY' });
    });
    await exclusive(lockState, async () => {
      await fs.rename(lockState.file + '.lock', lockState.file + '.old');
      await fs.writeFile(lockState.file + '.lock', 'new owner');
      await assert.rejects(lockState.assertLock(), /lock changed/);
    });
    assert.equal(await fs.readFile(lockState.file + '.lock', 'utf8'), 'new owner');
    const { join } = require('./asset-windows.cjs');
    const a = await join(lockState.file, () => undefined, () => {});
    const b = await join(lockState.file, paths => paths.includes('dirty') ? 'dirty' : undefined, () => {});
    try {
      await a.check(['clean']);
      await assert.rejects(a.check(['dirty']), /another VS Code window/);
      await a.check(['clean']);
      const silent = path.join(lockState.file + '.windows', process.pid + '-deadbeef.window');
      await fs.writeFile(silent, JSON.stringify({ id: 'stale' }));
      await assert.rejects(a.check(['clean']), /did not respond/);
    } finally { await a.dispose(); await b.dispose(); }
    const versions = [await snapshot()];
    const peerBytes = () => Promise.all(inputs.map(name => fs.readFile(path.join(peer, name))));
    async function verify(star, moon) {
      await checkRefs(star, moon);
      assert(await sync());
      assert.deepEqual(await peerBytes(), await snapshot());
      versions.push(await snapshot());
      assert.deepEqual((await invoke(folder, path.join(peer, 'ConfigForge.cfs'), undefined, '--check-project')).diagnostics, []);
    }
    physical = name => name === 'Moon.svg' ? file(name) : destination(name);
    if (external === 'multi') {
      await fs.writeFile(control.fsPath, 'move');
      await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(control));
      const move = new vscode.WorkspaceEdit();
      move.insert(control, new vscode.Position(0, 0), 'linked ');
      move.renameFile(uri('Star.svg'), vscode.Uri.file(destination('Star.svg')));
      assert(await vscode.workspace.applyEdit(move));
    } else await fs.rename(file('Star.svg'), destination('Star.svg'));
    await eventually(() => fs.stat(destination('Star.svg.meta')).then(() => true, () => false), 'Missing unchanged path transfer');
    await verify('Star.svg', 'Moon.svg');
    if (external === 'multi') {
      const doc = await vscode.workspace.openTextDocument(control);
      await vscode.window.showTextDocument(doc, { preserveFocus: false });
      assert.equal(doc.getText(), 'linked move');
      await vscode.commands.executeCommand('undo');
      await eventually(async () => doc.getText() === 'move' && await exists('Star.svg'), 'Missing VS Code native undo event');
      await eventually(() => exists('Star.svg.meta'), 'Missing multi-root native undo');
      assert(await sync());
      await vscode.window.showTextDocument(doc, { preserveFocus: false });
      await vscode.commands.executeCommand('redo');
      await eventually(async () => doc.getText() === 'linked move' && !await exists('Star.svg'), 'Missing VS Code native redo event');
      await eventually(() => fs.stat(destination('Star.svg.meta')).then(() => true, () => false), 'Missing multi-root native redo');
      assert(await sync());
    }
    await fs.rename(destination('Star.svg'), destination('Archive/Nova.svg'));
    await verify('Archive/Nova.svg', 'Moon.svg');
    await fs.rename(destination('Archive/Nova.svg'), destination('Archive/Local.svg'));
    await verify('Archive/Local.svg', 'Moon.svg');
    await fs.rename(destination('Archive/Local.svg.meta'), file('Icons/Star.svg.meta'));
    physical = file;
    await verify('Icons/Star.svg', 'Moon.svg');
    await native(['Moon.svg', 'Icons/Moon.svg'], ['Moon.svg.meta', 'Icons/Moon.svg.meta']);
    await verify('Icons/Star.svg', 'Icons/Moon.svg');
    physical = destination;
    await fs.rename(file('Icons'), destination('Sprites'));
    await verify('Sprites/Star.svg', 'Sprites/Moon.svg');
    assert.equal(await fs.readFile(destination('Sprites.meta'), 'utf8'), 'identity');
    for (const action of ['undo', 'redo']) {
      for (let step = 1; step < versions.length; step++) {
        assert(await workspaceHistory(action), action + ' step ' + step);
        const expected = versions[action === 'undo' ? versions.length - step - 1 : step];
        assert.deepEqual(await snapshot(), expected);
        assert.deepEqual(await peerBytes(), expected);
      }
    }
    await fs.rename(destination('Sprites'), file('Icons'));
    assert(await sync());
    assert.deepEqual(await snapshot(), versions.at(-2));
    assert(await workspaceHistory('redo'));
    assert.deepEqual(await snapshot(), versions.at(-1));
    await fs.writeFile(file('Icons.meta'), 'conflict');
    assert.equal(await workspaceHistory('undo'), false);
    assert.equal(await read('art/Icons.meta'), 'conflict');
    assert.deepEqual(await snapshot(), versions.at(-1));
    await fs.unlink(file('Icons.meta'));
    assert(await workspaceHistory('undo'));
    assert(await workspaceHistory('redo'));
    assert(await workspaceHistory('recover'));
    assert(await workspaceHistory('clear'));
    assert.equal(await workspaceHistory('undo'), false);
    const second = path.join(peer, 'ConfigForge.cfs');
    await fs.writeFile(second, (await fs.readFile(second, 'utf8')).replace('asset_kind Icon {',
      'asset_kind Icon {\n    deny_path_prefixes = ["Rejected"];'));
    assert(await sync());
    const saved = await snapshot();
    await fs.rename(destination('Sprites/Star.svg'), file('Rejected.svg'));
    assert.equal(await sync(), false);
    assert.deepEqual(await snapshot(), saved);
    assert.deepEqual(await peerBytes(), saved);
    assert(await exists('Rejected.svg') && !await exists('Rejected.svg.meta'));
    await fs.access(destination('Sprites/Star.svg.meta'));
    console.log('CFS extension cross-workspace sync passed', external);
    return;
  }
  if (external === 'volume') {
    assert.notEqual((await fs.stat(file('Volume'))).dev, (await fs.stat(file('Star.svg'))).dev);
    async function transfer(from, to) {
      await fs.cp(file(from), file(to), { recursive: true, force: false, errorOnExist: true });
      await fs.rm(file(from), { recursive: true });
    }
    const initial = await snapshot();
    await fs.copyFile(file('Star.svg'), file('Volume/Existing.svg'));
    assert(await sync());
    await fs.rename(file('Star.svg'), path.join(root, 'parked.svg'));
    assert.equal(await sync(), false);
    assert.deepEqual(await snapshot(), initial);
    await fs.rename(path.join(root, 'parked.svg'), file('Star.svg'));
    await fs.writeFile(file('Volume/Nova.svg.meta'), 'occupied');
    await transfer('Star.svg', 'Volume/Nova.svg');
    assert.equal(await sync(), false);
    assert.equal(await read('art/Volume/Nova.svg.meta'), 'occupied');
    assert(await exists('Star.svg.meta'));
    assert.deepEqual(await snapshot(), initial);
    await fs.unlink(file('Volume/Nova.svg.meta'));
    assert(await sync());
    await capture('Volume/Nova.svg', 'Moon.svg', 'Icons.meta');
    await transfer('Volume/Nova.svg.meta', 'Icons/Star.svg.meta');
    await capture('Icons/Star.svg', 'Moon.svg', 'Icons.meta');
    await native(['Moon.svg', 'Icons/Moon.svg'], ['Moon.svg.meta', 'Icons/Moon.svg.meta']);
    await capture('Icons/Star.svg', 'Icons/Moon.svg', 'Icons.meta');
    await fs.mkdir(file('Icons/empty'));
    await fs.writeFile(file('Icons/notes.txt'), 'not referenced');
    assert(await sync());
    const original = await snapshot();
    await transfer('Icons', 'Volume/Sprites');
    await fs.rmdir(file('Volume/Sprites/empty'));
    assert.equal(await sync(), false);
    assert.deepEqual(await snapshot(), original);
    assert(await exists('Icons.meta'));
    await fs.mkdir(file('Volume/Sprites/empty'));
    await capture('Volume/Sprites/Star.svg', 'Volume/Sprites/Moon.svg', 'Volume/Sprites.meta');
    assert(await exists('Volume/Sprites/empty'));
    assert.equal(await read('art/Volume/Sprites/notes.txt'), 'not referenced');
    await transfer('Volume/Sprites', 'Icons');
    await transfer('Volume/Sprites.meta', 'Icons.meta');
    await capture('Icons/Star.svg', 'Icons/Moon.svg', 'Icons.meta');
    const before = await snapshot();
    await fs.copyFile(file('Icons/Star.svg'), file('Volume/Other.svg'));
    await transfer('Icons/Star.svg', 'Volume/Star.svg');
    assert.equal(await sync(), false);
    assert.deepEqual(await snapshot(), before);
    assert(await exists('Icons/Star.svg.meta'));
    await fs.unlink(file('Volume/Other.svg'));
    assert(await sync());
    await capture('Volume/Star.svg', 'Icons/Moon.svg', 'Icons.meta');
    await fs.writeFile(entry, (await read('ConfigForge.cfs')).replace('asset_kind Icon {',
      'asset_kind Icon {\n    deny_path_prefixes = ["Rejected"];'));
    assert(await sync());
    const saved = await snapshot();
    await transfer('Volume/Star.svg', 'Rejected.svg');
    assert.equal(await sync(), false);
    assert(await exists('Rejected.svg') && await exists('Volume/Star.svg.meta') && !await exists('Rejected.svg.meta'));
    assert.deepEqual(await snapshot(), saved);
    console.log('CFS extension cross-volume sync passed');
    return;
  }
  if (external) {
    await native(['Star.svg', 'star.svg']);
    await capture('star.svg', 'Moon.svg', 'Icons.meta');
    await native(['star.svg', 'Star.svg']);
    await capture('Star.svg', 'Moon.svg', 'Icons.meta');
  }
  await native(['Star.svg', 'Nova.svg']);
  await capture('Nova.svg', 'Moon.svg', 'Icons.meta');
  await native(['Nova.svg', 'Icons/Nova.svg'], ['Moon.svg', 'Icons/Moon.svg'], ['Moon.svg.meta', 'Icons/Moon.svg.meta']);
  await capture('Icons/Nova.svg', 'Icons/Moon.svg', 'Icons.meta');
  await native(['Icons', 'Textures/Items']);
  await capture('Textures/Items/Nova.svg', 'Textures/Items/Moon.svg', 'Textures/Items.meta');
  await native(['Textures/Items', 'Textures/Sprites']);
  await capture('Textures/Sprites/Nova.svg', 'Textures/Sprites/Moon.svg', 'Textures/Sprites.meta');
  await native(['Textures/Sprites/Nova.svg.meta', 'Star.svg.meta']);
  await capture('Star.svg', 'Textures/Sprites/Moon.svg', 'Textures/Sprites.meta');
  assert.equal(await exists('Textures/Sprites/Nova.svg'), false);
  if (process.env.CFS_TEST_UNDO) {
    async function restore(command, i) {
      const state = states[i];
      await vscode.commands.executeCommand(command);
      await checkRefs(state.star, state.moon);
      assert.deepEqual(await snapshot(), state.bytes);
      assert.equal(await read('art/' + state.metadata), 'identity');
    }
    for (let i = states.length - 2; i >= 0; --i) await restore('undo', i);
    for (let i = 1; i < states.length; ++i) await restore('redo', i);
    // A later edit must survive an undo, including when the native sidecar
    // has already moved. Reverse the native action and retry after resolving it.
    const csv = path.join(root, 'uses.csv');
    await fs.appendFile(csv, '\n');
    const modified = await snapshot();
    await vscode.commands.executeCommand('undo');
    await eventually(() => exists('Textures/Sprites/Nova.svg.meta'), 'Missing native sidecar undo');
    await vscode.commands.executeCommand('redo');
    await eventually(() => exists('Star.svg.meta'), 'Missing native sidecar redo');
    assert.deepEqual(await snapshot(), modified);
    assert(await exists('Star.svg'));
    await fs.writeFile(csv, states.at(-1).bytes[1]);
    await restore('undo', states.length - 2);
    await restore('redo', states.length - 1);
    console.log('CFS extension undo redo passed');
    return;
  }
  const saved = await snapshot();
  if (external) {
    // Identical bytes at a new path are insufficient proof of a move.
    const parked = path.join(root, 'parked.svg');
    await fs.rename(file('Star.svg'), parked);
    await fs.copyFile(parked, file('Copy.svg'));
    assert.equal(await sync(), false);
    assert(await exists('Star.svg.meta') && !await exists('Copy.svg.meta'));
    assert.deepEqual(await snapshot(), saved);
    await fs.rename(parked, file('Star.svg'));
    assert(await sync());
  }
  await fs.writeFile(file('Blocked.svg.meta'), 'existing');
  await native(['Star.svg', 'Blocked.svg']);
  if (external) assert.equal(await sync(), false);
  assert(await exists('Blocked.svg') && await exists('Star.svg.meta'));
  assert.equal(await read('art/Blocked.svg.meta'), 'existing');
  assert.deepEqual(await snapshot(), saved);
  await fs.rename(file('Blocked.svg'), file('Star.svg'));

  await fs.writeFile(entry, (await read('ConfigForge.cfs')).replace('asset_kind Icon {',
    'asset_kind Icon {\n    deny_path_prefixes = ["Rejected"];'));
  // A failed post-check must restore ConfigForge's edits without reversing
  // the user's own operation. A new inode confirms the rollback ran.
  const inode = () => fs.stat(path.join(root, 'uses.csv')).then(s => s.ino);
  if (external) assert(await sync());
  const original = await inode();
  await native(['Star.svg', 'Rejected.svg']);
  await eventually(async () => await inode() !== original && await exists('Star.svg.meta') &&
    !await exists('Rejected.svg.meta') && (await snapshot()).every((bytes, i) => bytes.equals(saved[i])), 'Missing rollback');
  assert(await exists('Rejected.svg'));
  assert.deepEqual(await snapshot(), saved);
  await fs.rename(file('Rejected.svg'), file('Star.svg'));
  await settings.update(setting, 'never', vscode.ConfigurationTarget.Global);
  await eventually(() => config(folder).get(setting) === 'never', 'Missing disabled setting');
  await native(['Star.svg', 'Disabled.svg']);
  if (external) assert.equal(await sync(), false);
  assert(await exists('Disabled.svg') && await exists('Star.svg.meta'));
  assert.deepEqual(await snapshot(), saved);
  console.log(external ? 'CFS extension external sync passed' : 'CFS extension Explorer sync passed');
}

exports.run = async () => {
  await check();
  if (process.env.CFS_TEST_WINDOW) await checkWindows(process.env.CFS_TEST_WINDOW);
  else if (process.env.CFS_TEST_EXPLORER || process.env.CFS_TEST_EXTERNAL) await checkExplorer();
  else if (process.env.CFS_TEST_RENAME) await checkRename();
  else if (process.env.CFS_TEST_NESTED_ERRORS) await checkNestedErrors();
  else if (process.env.CFS_TEST_ERRORS) await checkDataErrors();
  else if (process.env.CFS_TEST_DATA) await checkNavigation();
  else if (process.env.CFS_TEST_PROJECT) {
    await checkProjectData();
    await checkImports();
  }
  if (process.env.CFS_TEST_RECEIPT) {
    require('node:fs').writeFileSync(process.env.CFS_TEST_RECEIPT, 'CFS extension host test passed\n');
  }
};

// Also exercised by the persistent-profile desktop harness.
exports.checkExplorer = checkExplorer;
exports.checkWindows = checkWindows;
