// SPDX-License-Identifier: Apache-2.0
const vscode = require('vscode');
const path = require('node:path');
const fs = require('node:fs/promises');
const { insertElement, trailingComma } = require('./elements.cjs');
const { suggestions } = require('./bindings.cjs');
const { cells, replacement } = require('./records.cjs');
const { config, inputs, inside, projects, invoke, position } = require('./project.cjs');
const command = 'configforge.validateProject';
const source = 'ConfigForge Data';

async function collect(folder, entry, issues, groups, index) {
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
    const indexed = new Map();
    const address = (target, table, sheet, row, column) =>
      JSON.stringify([target, table, sheet || '', row, column]);
    if (index && local && (csv || workbook)) {
      const sources = csv ? [uri] : [...index.sheets.values()].filter(s => s.file === file).map(s => s.uri);
      for (const src of sources) for (const c of index.files.get(src.toString()) || []) {
        if (c.entry !== entry) continue;
        const id = address(c.target, c.table, c.sheet, c.row, c.column);
        if (!indexed.has(id)) indexed.set(id, { values: new Map(), properties: new Map() });
        const slot = indexed.get(id);
        if (!c.nested) slot.anchor = c;
        else if (c.property) {
          if (!c.definition && !c.slot) slot.properties.set(JSON.stringify([c.field, c.value]), c);
        } else slot.values.set(c.field, c);
      }
    }
    for (const issue of messages) {
      const loc = issue.location, ctx = issue.context || {};
      let range = new vscode.Range(0, 0, 0, 0), patch;
      const slot = indexed.get(address(issue.target, loc.table, loc.source_sheet, loc.source_row_number, loc.source_column_number));
      const fieldPath = ctx.element_path ?? loc.field;
      const bound = slot?.values.get(fieldPath) ?? slot?.properties.get(JSON.stringify([fieldPath, issue.current_value])) ?? slot?.anchor;
      const sheet = workbook && bound && index.sheets.get(bound.location.uri.toString());
      const dest = sheet ? sheet.uri : uri;
      const group = groups.get(dest.toString()) || { uri: dest, items: [] };
      groups.set(dest.toString(), group);
      const before = bound && (issue.code === 'CF_DATA_INVALID_FOREIGN_KEY' ||
        (issue.code === 'CF_VALIDATION_FOREIGN_KEY' && bound.foreign?.[0]?.keys.length > 1))
        ? bound.value : ctx.asset_input ?? issue.current_value ?? bound?.value;
      const cell = csv && table.get(key(loc));
      const comma = bound?.anchor && issue.code === 'CF_DATA_INVALID_TYPE' && trailingComma(bound);
      if (comma) {
        const locate = sheet ? position(sheet.text) : at;
        range = new vscode.Range(locate(comma.at), locate(comma.at + 1));
        if (group.items.some(i => i.comma && i.bound.target === bound.target && i.diagnostic.range.isEqual(range))) continue;
      } else if (sheet || bound?.nested) {
        range = bound.location.range;
      } else if (cell) {
        range = new vscode.Range(at(cell.start), at(cell.end));
      } else if (editable && ctx.literal_range) {
        const { start, end } = JSON.parse(ctx.literal_range);
        range = new vscode.Range(start.line, start.character, end.line, end.character);
        if (ctx.replacement && /^[\p{L}\p{N}_./-]+$/u.test(ctx.replacement)) patch = ctx.replacement;
      } else if (editable && !csv && loc.source_row_number) {
        const line = loc.source_row_number - 1, col = Math.max(0, (loc.source_column_number || 1) - 1);
        range = new vscode.Range(line, col, line, col + 1);
      }
      const coordinates = [issue.target, loc.table, fieldPath, loc.source_sheet,
        loc.source_row_number && 'row ' + loc.source_row_number,
        loc.source_column_number && 'column ' + loc.source_column_number].filter(Boolean).join(' · ');
      const message = [!editable && file, coordinates, issue.message, issue.hint].filter(Boolean).join('\n');
      const diagnostic = new vscode.Diagnostic(range, message, issue.severity === 'error'
        ? vscode.DiagnosticSeverity.Error : vscode.DiagnosticSeverity.Warning);
      diagnostic.source = source;
      diagnostic.code = issue.code;
      let reveal = workbook && local ? file : ctx.asset_file;
      if (reveal && !await fs.stat(reveal).catch(() => null)) reveal = path.dirname(reveal);
      group.items.push({ diagnostic, patch, comma, text: sheet ? sheet.text : text, cell, bound, sheet, before, after: ctx.replacement,
        reveal: reveal && inside(root, reveal) ? reveal : undefined });
    }
  }
}

exports.install = (context, navigation) => {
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
    const state = { folder, controller, output, started: Date.now() };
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
      let index;
      for (const entry of entries) {
        if (controller.signal.aborted) return;
        const { diagnostics: issues } = await invoke(folder, entry, controller.signal, '--check-project');
        if (controller.signal.aborted) return;
        if (issues.some(d => /\.(csv|xls[xm])$/i.test(d.location.source_path))) {
          index ??= await navigation.refresh(folder);
        }
        await collect(folder, entry, issues, output, index);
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
  async function externalWrite(uri) {
    if (vscode.workspace.textDocuments.some(d => d.uri.toString() === uri.toString())) return;
    const folder = vscode.workspace.getWorkspaceFolder(uri);
    const key = folder?.uri.toString();
    const state = runs.get(key);
    if (!state || state.timer) return;
    // A delayed create or save event can predate the current snapshot, even
    // when the affected document was closed at the time of validation.
    const stat = await fs.stat(uri.fsPath).catch(() => null);
    if (runs.get(key) === state && (!stat || stat.mtimeMs >= state.started)) invalidate(folder);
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
      if (e.document.uri.scheme === 'file' && e.contentChanges.length && inputs.test(e.document.fileName)) invalidate(vscode.workspace.getWorkspaceFolder(e.document.uri));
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
    vscode.commands.registerCommand('configforge.copySheetFix', async (id, line, column, value) => {
      if (!vscode.workspace.isTrusted) return;
      const group = groups.get(id);
      const doc = vscode.workspace.textDocuments.find(d => d.uri.toString() === id);
      const item = doc && group?.items.find(i => i.sheet && i.text === doc.getText() &&
        i.diagnostic.range.start.line === line && i.diagnostic.range.start.character === column &&
        (i.comma ? i.comma.fixed === value : suggestions(i.bound, i.diagnostic.code, i.after).includes(value)));
      if (item) {
        const snippet = item.bound.nested ? insertElement(item.bound, value) : value;
        if (snippet) await vscode.env.clipboard.writeText(snippet);
      }
    }),
    vscode.languages.registerCodeActionsProvider([{ scheme: navigation.scheme },
      { scheme: 'file', pattern: '**/*.{csv,CSV,toml,yml,yaml,cfs}' }], {
      provideCodeActions(doc, range) {
        if (!vscode.workspace.isTrusted || doc.isDirty) return [];
        const actions = [];
        const text = doc.getText();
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
          if (item.comma && text === item.text) {
            if (item.sheet) {
              const copy = add('Copy corrected JSON for ' + item.sheet.sheet + ' R' + item.bound.row + 'C' + item.bound.column);
              copy.command = { title: copy.title, command: 'configforge.copySheetFix',
                arguments: [doc.uri.toString(), d.range.start.line, d.range.start.character, item.comma.fixed] };
            } else {
              const fix = add('Remove trailing JSON comma');
              fix.edit = new vscode.WorkspaceEdit();
              fix.edit.delete(doc.uri, d.range);
            }
          } else if ((item.cell || item.sheet) && text === item.text && !item.bound?.anchor &&
              (!(item.sheet || item.bound?.nested) || item.bound.value === item.before)) {
            for (const value of suggestions(item.bound, d.code, item.after)) {
              if (item.sheet) {
                if (item.bound.nested && !insertElement(item.bound, value)) continue;
                const suffix = item.bound.nested ? ' · ' + item.bound.field : '';
                const copy = add('Copy ' + value + ' for ' + item.sheet.sheet + ' R' + item.bound.row + 'C' + item.bound.column + suffix);
                copy.command = { title: copy.title, command: 'configforge.copySheetFix',
                  arguments: [doc.uri.toString(), d.range.start.line, d.range.start.character, value] };
              } else {
                const patch = item.bound?.nested ? insertElement(item.bound, value)
                  : replacement(item.cell, item.before, value);
                if (!patch) continue;
                const fix = add('Replace ' + item.before + ' with ' + value);
                fix.edit = new vscode.WorkspaceEdit();
                if (item.bound?.container && /[",]/.test(patch)) {
                  fix.edit.insert(doc.uri, item.bound.container.start, '"');
                  fix.edit.insert(doc.uri, item.bound.container.end, '"');
                  fix.edit.replace(doc.uri, d.range, patch.replaceAll('"', '""'));
                } else fix.edit.replace(doc.uri, d.range, patch);
              }
            }
          } else if (item.patch && text === item.text && doc.getText(d.range) === item.before) {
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
