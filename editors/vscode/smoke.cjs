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
  const actions = await vscode.commands.executeCommand('vscode.executeCodeActionProvider',
    doc.uri, range, 'quickfix');
  assert(actions.some(action => action.title.includes('Stte') && action.title.includes('State')));
  await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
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

exports.run = async () => {
  await check();
  if (process.env.CFS_TEST_PROJECT) await checkImports();
  if (process.env.CFS_TEST_RECEIPT) {
    require('node:fs').writeFileSync(process.env.CFS_TEST_RECEIPT, 'CFS extension host test passed\n');
  }
};
