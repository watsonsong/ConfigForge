// SPDX-License-Identifier: Apache-2.0
const { transact } = require('./asset-transaction.cjs');
const vscode = require('vscode');
const path = require('node:path');
const fs = require('node:fs/promises');
const { createHash } = require('node:crypto');
const { invoke, inputs, inside } = require('./project.cjs');
const { prepare, apply } = require('./rename-files.cjs');
const { owner } = require('./asset-paths.cjs');
const assets = require('./asset-rename.cjs');
const command = 'configforge.renameData';

function selected(index, doc, pos) {
  return (index?.files.get(doc.uri.toString()) || []).filter(c =>
    !c.anchor && !c.property && c.value && c.groups?.size && c.location.range.contains(pos));
}

function clean(folder) {
  if (!vscode.workspace.isTrusted || folder?.uri.scheme !== 'file') throw Error('Open a trusted local project.');
  if (vscode.workspace.textDocuments.some(d => d.uri.scheme === 'file' && d.isDirty &&
      inputs.test(d.fileName) && inside(folder.uri.fsPath, d.fileName))) throw Error('Save project inputs before renaming.');
}

async function fingerprint(root, index) {
  const hash = createHash('sha256');
  for (const file of [...index.inputs].sort()) {
    const actual = await fs.realpath(file);
    if (!owner(root, actual)) throw Error('External project input: ' + file);
    const stat = await fs.stat(actual);
    hash.update(JSON.stringify([actual, stat.size, stat.mtimeMs, stat.ctimeMs]));
  }
  return hash.digest('hex');
}

async function validate(folder, entry) {
  const report = await invoke(folder, entry, undefined, '--check-project');
  const issue = report.diagnostics.find(d => d.severity === 'error');
  if (issue) throw Error('Project validation failed. ' + issue.message);
}

function summary(plan, next, files, root) {
  const display = file => Array.isArray(root) ? file : path.relative(root, file);
  const lines = [plan.explorer ? plan.cells.length + ' reference edits' : plan.value + ' → ' + next, ''];
  for (const m of plan.moves || []) {
    const label = plan.explorer ? (m.native ? (plan.external ? 'Moved externally · ' : 'Moved by VS Code · ') : 'Move related file · ') : '';
    lines.push(label + display(m.from) + ' → ' + display(m.to));
    if (m.directory) lines.push('Entire directory, including all ' + m.count + ' files and empty subdirectories.');
  }
  if (plan.unchanged) lines.push(plan.unchanged + ' references keep their spelling and will be verified.');
  for (const f of files) {
    lines.push(display(f.file) + ' · ' + f.cells.length);
    for (const c of f.cells.slice(0, 8)) {
      const where = c.field ? [c.sheet, 'R' + c.row + 'C' + c.column, c.field].filter(Boolean).join(' · ')
        : 'line ' + (c.location.range.start.line + 1);
      lines.push('  ' + where + (c.replacement ? ' · ' + c.value + ' → ' + c.replacement : ''));
    }
    if (f.cells.length > 8) lines.push('  … +' + (f.cells.length - 8));
  }
  return lines.join('\n');
}

async function run(folder, index, plan, next, confirm, revision) {
  clean(folder);
  if (index.incomplete) throw Error('The project index is incomplete.');
  const root = await fs.realpath(folder.uri.fsPath);
  const before = revision ?? await fingerprint(root, index);
  await plan.validate(next);
  clean(folder);
  if (before !== await fingerprint(root, index)) throw Error('Project changed. Retry the rename.');
  await validate(folder, plan.entry);
  const files = await prepare(root, plan, next);
  if (!await confirm(summary(plan, next, files, root))) return false;
  clean(folder);
  if (before !== await fingerprint(root, index)) throw Error('Inputs changed during preview. Retry the rename.');
  await apply(files, () => validate(folder, plan.entry));
  return true;
}

async function runAsset(folder, index, asset, name, confirm, reindex, options = {}) {
  clean(folder);
  if (index.incomplete) throw Error('The project index is incomplete.');
  const plan = assets.planRename(index, asset, name, options);
  const root = await fs.realpath(folder.uri.fsPath);
  async function checkFiles() {
    clean(folder);
    if (vscode.workspace.textDocuments.some(doc => doc.isDirty &&
        plan.moves.some(m => m.directory ? inside(m.from, doc.fileName) || inside(m.to, doc.fileName)
          : m.from === doc.fileName || m.to === doc.fileName))) {
      throw Error('Save the asset and sidecars first.');
    }
    await assets.inspect(root, index, plan.moves);
  }
  await checkFiles();
  const before = await fingerprint(root, index);
  for (const entry of plan.entries) await validate(folder, entry);
  const files = await prepare(root, plan, name);
  if (!await confirm(summary(plan, path.relative(root, plan.destination), files, root))) return false;
  await checkFiles();
  if (before !== await fingerprint(root, index)) throw Error('Inputs changed during preview.');
  await transact({ files, moves: plan.moves, async verify() {
    for (const entry of plan.entries) await validate(folder, entry);
    assets.verify(plan, await reindex(folder, plan.entries));
  } });
  return true;
}

exports.runAsset = runAsset;
exports.run = run;
exports.install = (context, { data, folderOf, load, refresh, reset, scheme, reindex, cached, watcher, planDataRename }) => {
  let busy = false;
  const external = require('./explorer-sync.cjs').install(context, {
    clean, validate, fingerprint, summary, reindex, reset, cached, watcher,
    busy: () => busy, lock: value => { busy = value; }
  });
  async function changeAsset(uri, operation) {
    if (busy) return;
    busy = true;
    let folder;
    try {
      const editor = vscode.window.activeTextEditor;
      const directory = operation === 'directory';
      if (directory && !uri) {
        const chosen = await vscode.window.showOpenDialog({
          title: 'ConfigForge · Select the asset directory to rename',
          canSelectFolders: true, canSelectFiles: false, canSelectMany: false
        });
        uri = chosen?.[0];
        if (!uri) return;
      }
      const file = uri || editor?.document.uri;
      if (!file) throw Error('Select an asset or a bound reference.');
      folder = folderOf(file);
      clean(folder);
      const index = await refresh(folder);
      if (!index || index.incomplete) throw Error('A complete project index is required.');
      const selection = editor && file.toString() === editor.document.uri.toString()
        ? selected(index, editor.document, editor.selection.active) : [];
      if (directory && (file.scheme !== 'file' || !(await fs.lstat(file.fsPath)).isDirectory())) {
        throw Error('Select a local asset directory in Explorer.');
      }
      const asset = directory ? file.fsPath : assets.source(index, file.fsPath, selection);
      const options = { directory };
      let name = path.basename(asset);
      if (operation === 'move') {
        const chosen = await vscode.window.showOpenDialog({
          title: 'ConfigForge · Move asset and required sidecars',
          defaultUri: vscode.Uri.file(path.dirname(asset)), canSelectFolders: true,
          canSelectFiles: false, canSelectMany: false, openLabel: 'Select destination'
        });
        if (!chosen?.length) return;
        if (chosen[0].scheme !== 'file') throw Error('Select a local folder.');
        options.folder = await fs.realpath(chosen[0].fsPath);
      } else {
        name = await vscode.window.showInputBox({
          title: directory ? 'ConfigForge · Rename asset directory' : 'ConfigForge · Rename asset and required sidecars',
          value: name, valueSelection: [0, directory ? name.length : path.parse(asset).name.length],
          prompt: directory ? 'New directory name' : 'New asset filename including the existing extension',
          validateInput: value => {
            try { assets.newName(asset, value, directory); } catch (e) { return e.message; }
          }
        });
        if (!name) return;
      }
      const fresh = await refresh(folder);
      if (!fresh) throw Error('Project changed. Retry the operation.');
      const done = await runAsset(folder, fresh, asset, name, async detail => {
        const choice = await vscode.window.showWarningMessage(
          'Apply these filesystem changes and save references directly to disk? Close Excel first.',
          { modal: true, detail: detail + '\n\nEditor Undo does not apply. Keep a backup.' }, 'Apply changes');
        return choice === 'Apply changes';
      }, reindex, options);
      if (done) external.native([{ oldUri: vscode.Uri.file(asset) }]);
      if (done) vscode.window.showInformationMessage('ConfigForge updated the asset paths and verified the references.');
    } catch (e) {
      vscode.window.showErrorMessage('ConfigForge asset operation stopped. ' + e.message);
    } finally {
      busy = false;
      if (folder) reset([folder.uri.fsPath]);
    }
  }
  context.subscriptions.push(
    vscode.commands.registerCommand('configforge.renameAsset', uri => changeAsset(uri, 'rename')),
    vscode.commands.registerCommand('configforge.moveAsset', uri => changeAsset(uri, 'move')),
    vscode.commands.registerCommand('configforge.renameAssetDirectory', uri => changeAsset(uri, 'directory')),
    vscode.commands.registerCommand(command, async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor || busy) return;
      const doc = editor.document, pos = editor.selection.active, version = doc.version;
      const folder = folderOf(doc.uri);
      busy = true;
      try {
        clean(folder);
        const index = await refresh(folder);
        if (!index || version !== doc.version) throw Error('Refresh the project and retry.');
        if (index.incomplete) throw Error('The project index is incomplete. Check the matching ConfigForge CLI.');
        const revision = await fingerprint(await fs.realpath(folder.uri.fsPath), index);
        const plan = await planDataRename(index, selected(index, doc, pos));
        const next = await vscode.window.showInputBox({
          title: 'ConfigForge · Rename ' + plan.kind + ' · ' + plan.cells.length + ' locations',
          value: plan.value, prompt: plan.kind === 'asset' ? 'Existing replacement reference (asset files stay in place)' :
            'New value including the definition and all indexed references',
          validateInput: async value => {
            try { await plan.validate(value); } catch (e) { return e.message; }
          }
        });
        if (!next) return;
        if (version !== doc.version || index !== await load(folder)) {
          throw Error('Project changed. Retry the rename.');
        }
        const done = await run(folder, index, plan, next, async detail => {
          const choice = await vscode.window.showWarningMessage(
            'Save the following changes directly to disk? Close any affected workbooks in Excel first.',
            { modal: true, detail: detail + '\n\nThis command validates the project and rolls back on failure. Editor Undo does not apply.' },
            'Apply rename');
          return choice === 'Apply rename';
        }, revision);
        if (done) vscode.window.showInformationMessage('ConfigForge renamed ' + plan.cells.length + ' locations and validated the project.');
      } catch (e) {
        vscode.window.showErrorMessage('ConfigForge rename stopped. ' + e.message);
      } finally {
        busy = false;
        if (folder) reset([folder.uri.fsPath]);
      }
    }),
    vscode.languages.registerRenameProvider(data, {
      async prepareRename(doc, pos, token) {
        const version = doc.version;
        const folder = folderOf(doc.uri);
        clean(folder);
        const index = await load(folder);
        if (!index || index.incomplete) return;
        const selection = selected(index, doc, pos);
        if (!selection.length) return;
        const plan = await planDataRename(index, selection);
        if (token.isCancellationRequested || version !== doc.version || index !== await load(folder)) return;
        if (plan.cells.some(c => c.location.uri.scheme === scheme)) {
          throw Error('Excel is involved. Run ConfigForge: Rename Data Value for a combined preview.');
        }
        return { range: selection[0].location.range, placeholder: plan.value };
      },
      async provideRenameEdits(doc, pos, next, token) {
        const version = doc.version;
        const folder = folderOf(doc.uri);
        clean(folder);
        const index = await refresh(folder);
        if (!index || index.incomplete || token.isCancellationRequested) return;
        const selection = selected(index, doc, pos);
        const plan = await planDataRename(index, selection);
        await plan.validate(next);
        if (token.isCancellationRequested || version !== doc.version || index !== await load(folder)) return;
        if (plan.cells.some(c => c.location.uri.scheme === scheme)) {
          throw Error('Excel is involved. Run ConfigForge: Rename Data Value for a combined preview.');
        }
        const root = await fs.realpath(folder.uri.fsPath);
        await validate(folder, plan.entry);
        const files = await prepare(root, plan, next);
        clean(folder);
        if (token.isCancellationRequested || version !== doc.version || index !== await load(folder)) return;
        const edit = new vscode.WorkspaceEdit();
        for (const file of files) for (const patch of file.patches) {
          edit.replace(vscode.Uri.file(file.file), patch.range, patch.insert, {
            label: 'Rename ' + plan.value + ' to ' + next, needsConfirmation: true
          });
        }
        return edit;
      }
    }));
};
