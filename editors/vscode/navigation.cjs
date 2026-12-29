// SPDX-License-Identifier: Apache-2.0
const vscode = require('vscode');
const fs = require('node:fs/promises');
const { projects, inside, invoke, position, config } = require('./project.cjs');
const { cells, replacement } = require('./records.cjs');
const { elements, insertElement } = require('./elements.cjs');
const { bases } = require('./asset-paths.cjs');
const { bind, sheetText } = require('./bindings.cjs');
const scheme = 'configforge-sheet';
const csv = { scheme: 'file', pattern: '**/*.{csv,CSV}' };
const data = [csv, { scheme }];
const sheetUri = (file, sheet) => vscode.Uri.file(file).with({ scheme, query: sheet });
const fromRange = ({ start, end }) => new vscode.Range(start.line, start.character, end.line, end.character);

async function prepare(snapshot, root, index, diskOnly = false, previous) {
  // Bindings and live CSV offsets belong to this revision only.
  const project = structuredClone(snapshot);
  if (!project.schemaFiles || !project.literals) index.incomplete = true;
  const files = new Map();
  const local = new Map();
  async function allowed(file) {
    if (!local.has(file)) {
      const real = await fs.realpath(file).catch(() => null);
      local.set(file, real && inside(root, real));
    }
    return local.get(file);
  }
  for (const d of [...project.declarations, ...(project.literals || []), ...(project.properties || [])]) {
    if (await allowed(d.file)) index.add(d, vscode.Uri.file(d.file), fromRange(d.range));
  }
  for (const file of project.schemaFiles || []) index.inputs.add(file);
  for (const policy of Object.values(project.policies || {})) {
    for (const { root } of policy.roots || []) index.assetRoots.add(root);
    if (policy.roots) for (const base of bases(policy)) index.assetRoots.add(base.root);
  }
  const assets = new Map();
  for (const view of project.views) {
    for (const row of view.rows) for (const c of row.cells) {
      const uri = c.sheet ? sheetUri(c.file, c.sheet) : vscode.Uri.file(c.file);
      if (!files.has(uri.toString())) files.set(uri.toString(), { uri, entries: [] });
      files.get(uri.toString()).entries.push(c);
      c.table = row.table;
      c.entry = project.entry;
      c.target = view.name;
    }
  }
  for (const [id, { uri, entries }] of files) {
    const file = entries[0].file;
    index.inputs.add(file);
    if (!await allowed(file)) { index.incomplete = true; continue; }
    let text;
    if (uri.scheme === scheme) {
      text = sheetText(entries);
      index.sheets.set(id, { uri, text, file, sheet: entries[0].sheet });
    } else {
      if (!/\.csv$/i.test(file)) continue;
      const doc = diskOnly ? undefined : vscode.workspace.textDocuments.find(d => d.uri.toString() === id);
      text = doc?.getText() ?? (await fs.readFile(file, 'utf8')).replace(/^\uFEFF/, '');
      const key = c => c.row + ',' + c.column;
      const wanted = new Set(entries.map(key));
      const spans = cells(text, wanted);
      if (doc?.isDirty) {
        const saved = (await fs.readFile(file, 'utf8')).replace(/^\uFEFF/, '');
        const original = cells(saved, wanted);
        // Reordered headers and shifted records need a new on-disk source plan.
        let first = Infinity;
        for (const c of entries) first = Math.min(first, c.row);
        const start = (value, map) => {
          let offset = value.length;
          for (const c of entries) if (c.row === first) offset = Math.min(offset, map.get(key(c))?.start ?? offset);
          return value.slice(0, offset);
        };
        if (start(saved, original) !== start(text, spans) || original.size !== spans.size) continue;
      }
      for (const c of entries) {
        const span = spans.get(key(c));
        if (span) Object.assign(c, span);
      }
    }
    const at = position(text);
    for (const c of entries) {
      if (c.start === undefined) continue;
      const parts = elements(c, c.table, project.shapes);
      for (const part of parts) {
        index.add(part, uri, new vscode.Range(at(part.start), at(part.end)));
        if (part.nested && !c.sheet && !c.quoted) part.container = new vscode.Range(at(c.start), at(c.end));
      }
      if (!c.location) {
        // Keep a separate physical anchor for whole-cell diagnostics.
        index.add({ ...c, kind: null, type: null, anchor: true }, uri, new vscode.Range(at(c.start), at(c.end)));
        c.parts = parts;
      }
    }
  }
  for (const view of project.views) {
    for (const row of view.rows) {
      row.cells = row.cells.flatMap(c => c.parts ?? (c.location ? [c] : []));
      for (const c of row.cells) {
        const catalog = c.kind && view.assets[c.kind];
        if (previous && catalog && !c.property) {
          const old = previous.get(require('./external-assets.cjs').binding(c));
          if (old) {
            if (Object.hasOwn(catalog, c.value) && catalog[c.value] !== old) c.currentAsset = catalog[c.value];
            Object.defineProperty(catalog, c.value, { value: old, configurable: true, enumerable: true });
          }
        }
        if (!catalog || !Object.hasOwn(catalog, c.value)) continue;
        const file = catalog[c.value];
        if (!assets.has(file) && await allowed(file)) {
          const asset = {};
          index.add(asset, vscode.Uri.file(file), new vscode.Range(0, 0, 0, 0));
          assets.set(file, asset);
        }
      }
    }
    bind(project, view, file => assets.get(file));
  }
}

function makeIndex() {
  return {
    inputs: new Set(), assetRoots: new Set(), sheets: new Map(), files: new Map(),
    add(cell, uri, range) {
      cell.location = new vscode.Location(uri, range);
      const id = uri.toString();
      if (!this.files.has(id)) this.files.set(id, []);
      this.files.get(id).push(cell);
    }
  };
}

async function reindex(folder, entries, previous) {
  const root = await fs.realpath(folder.uri.fsPath);
  const index = makeIndex();
  for (const entry of entries) {
    const project = await invoke(folder, entry, undefined, '--index-data');
    await prepare({ ...project, entry }, root, index, true, previous);
  }
  return index;
}

exports.reindex = reindex;
exports.prepare = prepare;
exports.makeIndex = makeIndex;

function locations(selected, references, includeDeclaration) {
  const found = new Map();
  for (const cell of selected) for (const group of cell.groups || []) {
    const sets = references ? [group.uses] : [];
    if (includeDeclaration || !references) sets.push(group.definitions);
    for (const set of sets) for (const item of set) {
      if (!item.location) continue;
      const { uri, range } = item.location;
      found.set(JSON.stringify([uri.toString(), range]), item.location);
    }
  }
  return [...found.values()];
}

function choices(selected) {
  const values = new Map();
  for (const cell of selected) for (const options of cell.choices || []) {
    for (const value of options()) if (value && !values.has(value)) values.set(value, cell);
  }
  return values;
}

exports.install = context => {
  const changed = new vscode.EventEmitter();
  const tokens = new vscode.EventEmitter();
  const cache = new Map();
  function reset() {
    for (const { controller } of cache.values()) controller.abort();
    cache.clear();
    tokens.fire();
    for (const doc of vscode.workspace.textDocuments) if (doc.uri.scheme === scheme) changed.fire(doc.uri);
  }
  async function read(folder, signal) {
    const root = await fs.realpath(folder.uri.fsPath);
    const snapshots = [];
    let incomplete = false;
    for (const entry of await projects(folder)) {
      if (signal.aborted) break;
      try {
        const project = await invoke(folder, entry, signal, '--index-data');
        snapshots.push({ ...project, entry });
      } catch (error) {
        incomplete = true;
        if (!signal.aborted) console.warn('ConfigForge data index', entry, error.message);
      }
    }
    return { root, snapshots, incomplete };
  }
  function load(folder) {
    if (!folder || folder.uri.scheme !== 'file' || !vscode.workspace.isTrusted ||
        !config(folder).get('languageServer.enabled', true)) return;
    const key = folder.uri.toString();
    if (!cache.has(key)) {
      const controller = new AbortController();
      cache.set(key, { controller, saved: read(folder, controller.signal), revision: 0 });
    }
    const state = cache.get(key);
    const revision = state.revision;
    state.task ??= (async () => {
      const { root, snapshots, incomplete } = await state.saved;
      const index = makeIndex();
      index.incomplete = incomplete;
      for (const snapshot of snapshots) {
        if (state.controller.signal.aborted || revision !== state.revision) return;
        await prepare(snapshot, root, index);
      }
      if (!state.controller.signal.aborted && revision === state.revision) return index;
    })();
    return state.task;
  }
  function edited(doc) {
    if (doc.uri.scheme !== 'file' || !/\.csv$/i.test(doc.fileName)) return;
    const state = cache.get(folderOf(doc.uri)?.uri.toString());
    if (state) {
      state.revision++;
      state.task = undefined;
    }
  }
  const folderOf = uri => vscode.workspace.getWorkspaceFolder(uri.scheme === scheme
    ? uri.with({ scheme: 'file', query: '' }) : uri);
  async function select(doc, pos, token) {
    const version = doc.version;
    const index = await load(folderOf(doc.uri));
    if (token?.isCancellationRequested || version !== doc.version || !index) return [];
    return (index.files.get(doc.uri.toString()) || []).filter(c => c.location.range.contains(pos));
  }
  const cached = folder => cache.get(folder.uri.toString())?.task;
  require('./data-rename.cjs').install(context, { data, folderOf, load, refresh, reset, scheme, reindex, cached });
  require('./cell-help.cjs').install(context, data, select, async doc => {
    const index = await load(folderOf(doc.uri));
    return index?.files.get(doc.uri.toString()) || [];
  }, tokens.event);
  const watcher = vscode.workspace.createFileSystemWatcher('**/*.{csv,CSV,xlsx,xlsm,toml,yaml,yml,cfs}');
  context.subscriptions.push(changed, tokens, watcher, { dispose: () => { for (const state of cache.values()) state.controller.abort(); } },
    watcher.onDidCreate(reset), watcher.onDidDelete(reset), watcher.onDidChange(reset),
    vscode.workspace.onDidChangeWorkspaceFolders(reset),
    vscode.workspace.onDidChangeConfiguration(e => { if (e.affectsConfiguration('configforge')) reset(); }),
    vscode.workspace.onDidChangeTextDocument(e => {
      if (e.contentChanges.length) edited(e.document);
    }),
    vscode.workspace.onDidCloseTextDocument(edited),
    vscode.commands.registerCommand('configforge.refreshData', reset),
    vscode.workspace.registerTextDocumentContentProvider(scheme, {
      onDidChange: changed.event,
      async provideTextDocumentContent(uri) {
        return (await load(folderOf(uri)))?.sheets.get(uri.toString())?.text ?? '';
      }
    }),
    vscode.commands.registerCommand('configforge.openSheet', async uri => {
      const sheets = [];
      for (const folder of vscode.workspace.workspaceFolders || []) {
        const index = await load(folder);
        for (const item of index?.sheets.values() || []) {
          if (uri?.fsPath && item.file !== uri.fsPath) continue;
          sheets.push({ label: item.sheet, description: vscode.workspace.asRelativePath(item.file), uri: item.uri });
        }
      }
      if (!sheets.length) return vscode.window.showWarningMessage('No indexed Excel sheets. Check the project entry and validate saved data.');
      const pick = sheets.length === 1 ? sheets[0] : await vscode.window.showQuickPick(sheets);
      if (pick) await vscode.window.showTextDocument(pick.uri);
    }),
    vscode.commands.registerCommand('configforge.assetReferences', async uri => {
      uri = uri || vscode.window.activeTextEditor?.document.uri;
      if (!uri) return;
      const index = await load(folderOf(uri));
      const selected = (index?.files.get(uri.toString()) || []).filter(c => !c.field && !c.type);
      const refs = locations(selected, true, false);
      if (!refs.length) return vscode.window.showInformationMessage('No indexed ConfigForge asset references.');
      await vscode.window.showTextDocument(refs[0].uri, { selection: refs[0].range });
      await vscode.commands.executeCommand('editor.action.showReferences', refs[0].uri, refs[0].range.start, refs);
    }),
    vscode.commands.registerCommand('configforge.copyCellValue', async () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor) return;
      const values = choices(await select(editor.document, editor.selection.active));
      if (!values.size) return vscode.window.showInformationMessage('No ConfigForge completions for this cell.');
      const value = await vscode.window.showQuickPick([...values.keys()], { placeHolder: 'Copy a ConfigForge value' });
      if (value) {
        const cell = values.get(value);
        const insert = cell.nested ? insertElement(cell, value) : value;
        if (insert) await vscode.env.clipboard.writeText(insert);
      }
    }),
    vscode.languages.registerDefinitionProvider(data, {
      async provideDefinition(doc, pos, token) {
        return locations(await select(doc, pos, token), false, true);
      }
    }),
    vscode.languages.registerReferenceProvider([...data, { scheme: 'file', pattern: '**/*.{toml,yaml,yml,cfs}' }], {
      async provideReferences(doc, pos, ctx, token) {
        if (doc.isDirty && doc.uri.scheme === 'file' && !/\.csv$/i.test(doc.fileName)) return [];
        return locations(await select(doc, pos, token), true, ctx.includeDeclaration);
      }
    }),
    vscode.languages.registerCompletionItemProvider(data, {
      async provideCompletionItems(doc, pos, token) {
        const items = [];
        for (const [value, cell] of choices(await select(doc, pos, token))) {
          const range = cell.location.range;
          if (!range.isSingleLine) continue;
          const insert = cell.nested ? insertElement(cell, value)
            : doc.uri.scheme === scheme ? value : replacement(cell, cell.value, value);
          if (!insert) continue;
          const kind = cell.property ? 'Property' : cell.kind ? 'File' : cell.type ? 'EnumMember' : 'Reference';
          const item = new vscode.CompletionItem(value, vscode.CompletionItemKind[kind]);
          item.detail = 'ConfigForge · ' + (cell.type || cell.kind || cell.owner || cell.field);
          item.range = range;
          item.insertText = insert;
          if (cell.container && /[",]/.test(insert)) {
            item.additionalTextEdits = [vscode.TextEdit.insert(cell.container.start, '"'),
              vscode.TextEdit.insert(cell.container.end, '"')];
            item.insertText = insert.replaceAll('"', '""');
          }
          item.filterText = cell.nested ? value : insert;
          items.push(item);
        }
        return items;
      }
    }, ',', '"', '/', '[', ':', '{'));
  // Explicit validation may follow an external edit before its watcher event.
  // Refresh just this root so candidate values match the new diagnostics.
  async function refresh(folder) {
    const key = folder.uri.toString();
    cache.get(key)?.controller.abort();
    cache.delete(key);
    const index = await load(folder);
    if (index) {
      tokens.fire();
      for (const doc of vscode.workspace.textDocuments) {
        if (doc.uri.scheme === scheme && folderOf(doc.uri)?.uri.toString() === key) changed.fire(doc.uri);
      }
    }
    return index;
  }
  return { refresh, scheme };
};
