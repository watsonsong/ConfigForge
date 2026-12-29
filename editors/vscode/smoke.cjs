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
  await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
}

exports.run = async () => {
  await check();
  if (process.env.CFS_TEST_RECEIPT) {
    require('node:fs').writeFileSync(process.env.CFS_TEST_RECEIPT, 'CFS extension host test passed\n');
  }
};
