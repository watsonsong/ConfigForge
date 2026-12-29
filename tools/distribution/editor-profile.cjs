// SPDX-License-Identifier: Apache-2.0
// Installed ONLY into the disposable profile by editor-profile.py. Normal
// desktop launches use persistent SecretStorage, unlike --extensionTestsPath.
const vscode = require('vscode');
const path = require('node:path');
const fs = require('node:fs/promises');
const assert = require('node:assert/strict');

exports.activate = async context => {
  const root = await fs.realpath(process.env.AGENT_WORK);
  const at = (...parts) => path.join(root, ...parts);
  const phase = process.env.CFS_PROFILE_PHASE;
  const folder = vscode.workspace.workspaceFolders?.[0];
  if (!folder || !['seed', 'dual', 'restart'].includes(phase)) return;
  const role = path.basename(folder.uri.fsPath);
  assert(['editor', 'peer'].includes(role));
  assert.equal(await fs.realpath(folder.uri.fsPath), at(role));
  assert.equal(await fs.realpath(path.dirname(context.globalStorageUri.fsPath)), at('user', 'User', 'globalStorage'));
  const receipt = at(phase + '-' + role);
  const finish = () => vscode.commands.executeCommand('workbench.action.quit');
  try {
    const extension = vscode.extensions.getExtension('configforge.configforge-cfs');
    assert.equal(await fs.realpath(extension.extensionPath), at('extensions', 'configforge.configforge-cfs'));
    await extension.activate();
    const smoke = require(process.env.CFS_PROFILE_SMOKE);
    if (phase === 'seed') {
      process.env.CFS_TEST_EXTERNAL = 'seed-linked';
      await smoke.checkExplorer();
    } else if (phase === 'dual') {
      if (role === 'editor') {
        await vscode.commands.executeCommand('vscode.openFolder', vscode.Uri.file(at('peer')), { forceNewWindow: true });
      }
      await smoke.checkWindows(role);
    } else {
      // No synthetic move after restart. The previous directory operation
      // and the table payload must be readable using the original key.
      const names = ['gallery.csv','uses.csv','links.xlsx','bundles.csv','bundles.xlsx'];
      const snapshot = () => Promise.all(['editor','peer'].flatMap(dir =>
        names.map(name => fs.readFile(at(dir, name)))));
      const before = await snapshot();
      assert(await vscode.commands.executeCommand('configforge.recoverWorkspaceAssets'));
      assert(await vscode.commands.executeCommand('configforge.undoWorkspaceAssets'));
      await fs.access(at('peer','art','Archive','Night.svg.meta'));
      await fs.access(at('peer','art','Archive.meta'));
      assert((await fs.readFile(at('editor','uses.csv'), 'utf8')).includes('Archive/Night.svg'));
      assert(await vscode.commands.executeCommand('configforge.redoWorkspaceAssets'));
      assert.deepEqual(await snapshot(), before);
      await fs.access(at('editor','art','Recovered','Night.svg.meta'));
      await fs.access(at('editor','art','Recovered.meta'));
    }
    await fs.writeFile(receipt, String(process.pid), { flag: 'wx' });
    if (phase === 'dual') {
      if (role === 'peer') return;
      for (let i = 0; i < 100; i++) {
        if (await fs.stat(at('dual-peer')).catch(() => false)) break;
        await new Promise(resolve => setTimeout(resolve, 100));
      }
      await fs.access(at('dual-peer'));
    }
  } catch (error) {
    await fs.writeFile(receipt + '.error', error.stack || String(error));
  }
  await finish();
};
