// SPDX-License-Identifier: Apache-2.0
const vscode = require('vscode');
const path = require('node:path');
const fs = require('node:fs/promises');
const { createHash } = require('node:crypto');
const { invoke, inputs, inside } = require('./project.cjs');
const { expand, resolve, prepare, apply } = require('./rename-files.cjs');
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
    if (!inside(root, actual)) throw Error('External project input: ' + file);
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
  const lines = [plan.value + ' → ' + next, ''];
  for (const m of plan.moves || []) lines.push(path.relative(root, m.from) + ' → ' + path.relative(root, m.to));
  for (const f of files) {
    lines.push(path.relative(root, f.file) + ' · ' + f.cells.length);
    for (const c of f.cells.slice(0, 8)) {
      const where = c.field ? [c.sheet, 'R' + c.row + 'C' + c.column, c.field].filter(Boolean).join(' · ')
        : 'line ' + (c.location.range.start.line + 1);
      lines.push('  ' + where);
    }
    if (f.cells.length > 8) lines.push('  … +' + (f.cells.length - 8));
  }
  return lines.join('\n');
}

async function run(folder, index, selection, next, confirm) {
  clean(folder);
  if (index.incomplete) throw Error('The project index is incomplete.');
  const plan = resolve(expand(index, selection), next);
  const root = await fs.realpath(folder.uri.fsPath);
  const before = await fingerprint(root, index);
  await validate(folder, plan.entry);
  const files = await prepare(root, plan, next);
  if (!await confirm(summary(plan, next, files, root))) return false;
  clean(folder);
  if (before !== await fingerprint(root, index)) throw Error('Inputs changed during preview. Retry the rename.');
  await apply(files, () => validate(folder, plan.entry));
  return true;
}

async function runAsset(folder, index, asset, name, confirm, reindex) {
  clean(folder);
  if (index.incomplete) throw Error('The project index is incomplete.');
  const plan = assets.planRename(index, asset, name);
  const root = await fs.realpath(folder.uri.fsPath);
  async function checkFiles() {
    clean(folder);
    if (vscode.workspace.textDocuments.some(doc => doc.isDirty &&
        plan.moves.some(m => m.from === doc.fileName || m.to === doc.fileName))) {
      throw Error('Save the asset and sidecars first.');
    }
    await assets.inspect(root, index, plan.moves);
  }
  await checkFiles();
  const before = await fingerprint(root, index);
  for (const entry of plan.entries) await validate(folder, entry);
  const files = await prepare(root, plan, name);
  if (!await confirm(summary(plan, name, files, root))) return false;
  await checkFiles();
  if (before !== await fingerprint(root, index)) throw Error('Inputs changed during preview.');
  await apply(files, () => assets.moveAndCheck(plan.moves, async () => {
    for (const entry of plan.entries) await validate(folder, entry);
    assets.verify(plan, await reindex(folder, plan.entries));
  }));
  return true;
}

exports.runAsset = runAsset;
exports.run = run;
exports.install = (context, { data, folderOf, load, refresh, reset, scheme, reindex }) => {
  let busy = false;
  context.subscriptions.push(
    vscode.commands.registerCommand('configforge.renameAsset', async uri => {
      const editor = vscode.window.activeTextEditor;
      const file = uri || editor?.document.uri;
      if (busy || !file) return;
      const folder = folderOf(file);
      busy = true;
      try {
        clean(folder);
        const index = await refresh(folder);
        if (!index || index.incomplete) throw Error('A complete project index is required.');
        const selection = editor && file.toString() === editor.document.uri.toString()
          ? selected(index, editor.document, editor.selection.active) : [];
        const asset = assets.source(index, file.fsPath, selection);
        const name = await vscode.window.showInputBox({
          title: 'ConfigForge · Rename asset and required sidecars',
          value: path.basename(asset), valueSelection: [0, path.parse(asset).name.length],
          prompt: 'New asset filename including the existing extension',
          validateInput: value => {
            try { assets.newName(asset, value); } catch (e) { return e.message; }
          }
        });
        if (!name) return;
        const fresh = await refresh(folder);
        if (!fresh) throw Error('Project changed. Retry the rename.');
        const done = await runAsset(folder, fresh, asset, name, async detail => {
          const choice = await vscode.window.showWarningMessage(
            'Rename these files and save references directly to disk? Close Excel first.',
            { modal: true, detail: detail + '\n\nEditor Undo does not apply. Keep a backup.' }, 'Rename files');
          return choice === 'Rename files';
        }, reindex);
        if (done) vscode.window.showInformationMessage('ConfigForge renamed the asset and verified the updated references.');
      } catch (e) {
        vscode.window.showErrorMessage('ConfigForge asset rename stopped. ' + e.message);
      } finally {
        busy = false;
        reset();
      }
    }),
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
        const selection = expand(index, selected(index, doc, pos));
        const plan = resolve(selection);
        const next = await vscode.window.showInputBox({
          title: 'ConfigForge · Rename ' + plan.kind + ' · ' + plan.cells.length + ' locations',
          value: plan.value, prompt: plan.kind === 'asset' ? 'Existing replacement reference (asset files stay in place)' :
            'New value including the definition and all indexed references',
          validateInput: value => {
            try { resolve(selection, value); } catch (e) { return e.message; }
          }
        });
        if (!next) return;
        if (version !== doc.version || index !== await load(folder) ||
            revision !== await fingerprint(await fs.realpath(folder.uri.fsPath), index)) {
          throw Error('Project changed. Retry the rename.');
        }
        const done = await run(folder, index, selection, next, async detail => {
          const choice = await vscode.window.showWarningMessage(
            'Save the following changes directly to disk? Close any affected workbooks in Excel first.',
            { modal: true, detail: detail + '\n\nThis command validates the project and rolls back on failure. Editor Undo does not apply.' },
            'Apply rename');
          return choice === 'Apply rename';
        });
        if (done) vscode.window.showInformationMessage('ConfigForge renamed ' + plan.cells.length + ' locations and validated the project.');
      } catch (e) {
        vscode.window.showErrorMessage('ConfigForge rename stopped. ' + e.message);
      } finally {
        busy = false;
        reset();
      }
    }),
    vscode.languages.registerRenameProvider(data, {
      async prepareRename(doc, pos) {
        const folder = folderOf(doc.uri);
        clean(folder);
        const index = await load(folder);
        if (!index || index.incomplete) return;
        const selection = selected(index, doc, pos);
        if (!selection.length) return;
        const plan = resolve(expand(index, selection));
        if (plan.cells.some(c => c.location.uri.scheme === scheme)) {
          throw Error('Excel is involved. Run ConfigForge: Rename Data Value for a combined preview.');
        }
        return { range: selection[0].location.range, placeholder: plan.value };
      },
      async provideRenameEdits(doc, pos, next, token) {
        const folder = folderOf(doc.uri);
        clean(folder);
        const index = await refresh(folder);
        if (!index || index.incomplete || token.isCancellationRequested) return;
        const selection = selected(index, doc, pos);
        const plan = resolve(expand(index, selection), next);
        if (plan.cells.some(c => c.location.uri.scheme === scheme)) {
          throw Error('Excel is involved. Run ConfigForge: Rename Data Value for a combined preview.');
        }
        const root = await fs.realpath(folder.uri.fsPath);
        await validate(folder, plan.entry);
        const files = await prepare(root, plan, next);
        clean(folder);
        if (token.isCancellationRequested || index !== await load(folder)) return;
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
