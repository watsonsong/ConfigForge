// SPDX-License-Identifier: Apache-2.0
const vscode = require('vscode');
const path = require('node:path');
const fs = require('node:fs/promises');
const { execFile } = require('node:child_process');
const { promisify } = require('node:util');
const { cells, replacement } = require('./records.cjs');
const run = promisify(execFile);
const command = 'configforge.validateProject';
const source = 'ConfigForge Data';
const config = folder => vscode.workspace.getConfiguration('configforge', folder.uri);
const inputs = /\.(toml|ya?ml|cfs|csv|xlsx|xlsm)$/i;
const inside = (root, file) => {
  const relative = path.relative(root, file);
  return !path.isAbsolute(relative) && relative !== '..' && !relative.startsWith('..' + path.sep);
};

async function projects(folder) {
  const paths = config(folder).get('languageServer.projects', []);
  const names = paths.length ? paths : ['toml', 'yaml', 'yml', 'cfs'].map(ext => 'ConfigForge.' + ext);
  const entries = [];
  const root = await fs.realpath(folder.uri.fsPath);
  for (const name of names) {
    const file = path.resolve(folder.uri.fsPath, name);
    if (!inside(folder.uri.fsPath, file) || !/\.(toml|ya?ml|cfs)$/i.test(file)) continue;
    const real = await fs.realpath(file).catch(() => null);
    if (real && inside(root, real)) entries.push(file);
  }
  return [...new Set(entries)];
}

async function check(folder, entry, signal) {
  const exe = config(folder).get('languageServer.path', 'config-forge');
  let stdout;
  try {
    ({ stdout } = await run(exe, ['lsp', '--check-project', entry], {
      cwd: folder.uri.fsPath, signal, timeout: 120000, maxBuffer: 32 * 1024 * 1024, windowsHide: true
    }));
  } catch (error) {
    if (error.code !== 1 || !error.stdout) throw error;
    stdout = error.stdout;
  }
  const result = JSON.parse(stdout);
  if (result.schema_version !== 1 || !Array.isArray(result.diagnostics)) throw Error('Unexpected check result');
  return result.diagnostics;
}

function position(text) {
  const starts = [0];
  for (const match of text.matchAll(/\r\n?|\n/g)) starts.push(match.index + match[0].length);
  return offset => {
    let lo = 0, hi = starts.length;
    while (lo + 1 < hi) {
      const mid = (lo + hi) >> 1;
      if (starts[mid] <= offset) lo = mid; else hi = mid;
    }
    return new vscode.Position(lo, offset - starts[lo]);
  };
}

async function collect(folder, entry, issues, groups) {
  const root = await fs.realpath(folder.uri.fsPath);
  const files = new Map();
  for (const issue of issues) {
    const file = issue.location.source_path || entry;
    if (!files.has(file)) files.set(file, []);
    files.get(file).push(issue);
  }
  for (const [file, messages] of files) {
    const real = await fs.realpath(file).catch(() => null);
    const local = real && inside(root, real);
    const csv = local && /\.csv$/i.test(file);
    const workbook = /\.xls[xm]$/i.test(file);
    const editable = local && !workbook && inputs.test(file);
    const uri = vscode.Uri.file(editable ? file : entry);
    const text = editable ? (await fs.readFile(file, 'utf8')).replace(/^\uFEFF/, '') : '';
    const at = position(text);
    const key = loc => loc.source_row_number + ',' + loc.source_column_number;
    const table = csv && cells(text, new Set(messages.map(d => key(d.location))));
    const group = groups.get(uri.toString()) || { uri, items: [] };
    groups.set(uri.toString(), group);
    for (const issue of messages) {
      const loc = issue.location, ctx = issue.context || {};
      let range = new vscode.Range(0, 0, 0, 0), patch;
      const before = ctx.asset_input ?? issue.current_value;
      const cell = csv && table.get(key(loc));
      if (cell) {
        range = new vscode.Range(at(cell.start), at(cell.end));
        patch = replacement(cell, before, ctx.replacement);
      } else if (editable && ctx.literal_range) {
        const { start, end } = JSON.parse(ctx.literal_range);
        range = new vscode.Range(start.line, start.character, end.line, end.character);
        if (ctx.replacement && /^[\p{L}\p{N}_./-]+$/u.test(ctx.replacement)) patch = ctx.replacement;
      } else if (editable && !csv && loc.source_row_number) {
        const line = loc.source_row_number - 1, col = Math.max(0, (loc.source_column_number || 1) - 1);
        range = new vscode.Range(line, col, line, col + 1);
      }
      const coordinates = [issue.target, loc.table, loc.field, loc.source_sheet,
        loc.source_row_number && 'row ' + loc.source_row_number,
        loc.source_column_number && 'column ' + loc.source_column_number].filter(Boolean).join(' · ');
      const message = [!editable && file, coordinates, issue.message, issue.hint].filter(Boolean).join('\n');
      const diagnostic = new vscode.Diagnostic(range, message, issue.severity === 'error'
        ? vscode.DiagnosticSeverity.Error : vscode.DiagnosticSeverity.Warning);
      diagnostic.source = source;
      diagnostic.code = issue.code;
      let reveal = workbook && local ? file : ctx.asset_file;
      if (reveal && !await fs.stat(reveal).catch(() => null)) reveal = path.dirname(reveal);
      group.items.push({ diagnostic, patch, text, before, after: ctx.replacement,
        reveal: reveal && inside(root, reveal) ? reveal : undefined });
    }
  }
}

exports.install = context => {
  const collection = vscode.languages.createDiagnosticCollection('configforge-data');
  const runs = new Map(), groups = new Map();
  function invalidate(folder) {
    if (!folder) return;
    const key = folder.uri.toString();
    const state = runs.get(key);
    if (!state) return;
    runs.delete(key);
    clearTimeout(state.timer);
    state.controller.abort();
    for (const [id, group] of state.output) {
      if (groups.get(id) !== group) continue;
      groups.delete(id);
      collection.delete(group.uri);
    }
  }
  function reset() {
    for (const { folder } of runs.values()) invalidate(folder);
  }
  async function validate(folder, token) {
    if (!vscode.workspace.isTrusted || folder.uri.scheme !== 'file') return 0;
    invalidate(folder);
    const key = folder.uri.toString();
    const controller = new AbortController(), output = new Map();
    const state = { folder, controller, output };
    runs.set(key, state);
    const cancel = token?.onCancellationRequested(() => {
      if (runs.get(key) === state) invalidate(folder);
    });
    try {
      if (vscode.workspace.textDocuments.some(doc => doc.isDirty && inputs.test(doc.fileName)
        && inside(folder.uri.fsPath, doc.fileName))) {
        if (token) vscode.window.showWarningMessage('Save ConfigForge schemas and data before validation.');
        return;
      }
      const entries = await projects(folder);
      for (const entry of entries) {
        if (controller.signal.aborted) return;
        const issues = await check(folder, entry, controller.signal);
        await collect(folder, entry, issues, output);
      }
      if (controller.signal.aborted) return;
      for (const [id, group] of output) {
        groups.set(id, group);
        collection.set(group.uri, group.items.map(i => i.diagnostic));
      }
      return entries.length;
    } catch (error) {
      if (!controller.signal.aborted) vscode.window.showErrorMessage('ConfigForge validation failed. ' + error.message);
    } finally {
      cancel?.dispose();
    }
  }
  const watcher = vscode.workspace.createFileSystemWatcher('**/*.{csv,xlsx,xlsm,toml,yaml,yml,cfs}');
  function externalChange(uri) {
    const folder = vscode.workspace.getWorkspaceFolder(uri);
    if (!folder || runs.get(folder.uri.toString())?.timer) return;
    invalidate(folder);
  }
  function externalWrite(uri) {
    // Open documents already report edits. A delayed create event can arrive
    // after a save and invalidate a newer check of the same text.
    if (!vscode.workspace.textDocuments.some(d => d.uri.toString() === uri.toString())) externalChange(uri);
  }
  context.subscriptions.push(collection, { dispose: reset }, watcher,
    watcher.onDidCreate(externalWrite), watcher.onDidDelete(externalChange), watcher.onDidChange(externalWrite),
    vscode.commands.registerCommand(command, () => vscode.window.withProgress({
      location: vscode.ProgressLocation.Notification, title: 'Checking ConfigForge project data', cancellable: true
    }, async (_, token) => {
      let count = 0, skipped = false;
      for (const folder of vscode.workspace.workspaceFolders || []) {
        if (token.isCancellationRequested) return;
        const checked = await validate(folder, token);
        if (checked === undefined) skipped = true;
        else count += checked;
      }
      if (token.isCancellationRequested) return;
      if (groups.size) await vscode.commands.executeCommand('workbench.actions.view.problems');
      else if (!skipped && !count) vscode.window.showWarningMessage('No ConfigForge project found. Check configforge.languageServer.projects.');
      else if (!skipped) vscode.window.showInformationMessage('ConfigForge validation passed.');
    })),
    vscode.workspace.onDidChangeTextDocument(e => {
      if (e.contentChanges.length && inputs.test(e.document.fileName)) invalidate(vscode.workspace.getWorkspaceFolder(e.document.uri));
    }),
    vscode.workspace.onDidChangeWorkspaceFolders(reset),
    vscode.workspace.onDidChangeConfiguration(e => { if (e.affectsConfiguration('configforge')) reset(); }),
    vscode.workspace.onDidSaveTextDocument(doc => {
      const folder = vscode.workspace.getWorkspaceFolder(doc.uri);
      if (!folder || !inputs.test(doc.fileName)) return;
      invalidate(folder);
      if (vscode.workspace.isTrusted && config(folder).get('validation.onSave', false)) {
        const timer = setTimeout(() => validate(folder), 500);
        runs.set(folder.uri.toString(), { folder, timer, controller: new AbortController(), output: new Map() });
      }
    }),
    vscode.languages.registerCodeActionsProvider({ scheme: 'file', pattern: '**/*.{csv,toml,yml,yaml,cfs}' }, {
      provideCodeActions(doc, range) {
        if (!vscode.workspace.isTrusted || doc.isDirty) return [];
        const actions = [];
        let diagnostic;
        for (const item of groups.get(doc.uri.toString())?.items || []) {
          const d = item.diagnostic;
          if (!range.intersection(d.range)) continue;
          diagnostic = d;
          const add = title => {
            const action = new vscode.CodeAction(title, vscode.CodeActionKind.QuickFix);
            action.diagnostics = [d];
            actions.push(action);
            return action;
          };
          if (item.patch && doc.getText() === item.text &&
              (/\.csv$/i.test(doc.fileName) || doc.getText(d.range) === item.before)) {
            const fix = add('Replace ' + item.before + ' with ' + item.after);
            fix.edit = new vscode.WorkspaceEdit();
            fix.edit.replace(doc.uri, d.range, item.patch);
          }
          if (item.reveal) {
            const file = item.reveal;
            const uri = vscode.Uri.file(file);
            add('Reveal ' + path.basename(uri.fsPath)).command = { title: 'Reveal', command: 'revealFileInOS', arguments: [uri] };
          }
        }
        if (diagnostic) {
          const recheck = new vscode.CodeAction('Recheck ConfigForge data', vscode.CodeActionKind.QuickFix);
          recheck.command = { title: recheck.title, command };
          recheck.diagnostics = [diagnostic];
          actions.push(recheck);
        }
        return actions;
      }
    }, { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] }));
};
