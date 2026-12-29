// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs/promises');
const path = require('node:path');

exports.install = async (folders, project, host = {}) => {
  const noop = () => {};
  let api, changed, edit;
  const watcher = { onDidChange: fn => { changed = fn; }, onDidCreate: noop, onDidDelete: noop };
  const vscode = {
    EventEmitter: class { fire() {} },
    workspace: { isTrusted: true, textDocuments: [], workspaceFolders: folders,
      getWorkspaceFolder: () => folders[0], createFileSystemWatcher: () => watcher,
      onDidChangeWorkspaceFolders: noop, onDidChangeConfiguration: noop,
      onDidChangeTextDocument: fn => { edit = fn; }, onDidCloseTextDocument: noop, registerTextDocumentContentProvider: noop },
    commands: { registerCommand: noop },
    languages: { registerDefinitionProvider: noop, registerReferenceProvider: noop, registerCompletionItemProvider: noop }
  };
  Object.assign(vscode, host);
  const mocks = { vscode,
    './project.cjs': { ...project, projects: f => project.projects(f), invoke: (...args) => project.invoke(...args) },
    './cell-help.cjs': { install: noop },
    './data-rename.cjs': { install: (_, methods) => { api = methods; } } };
  const source = await fs.readFile(path.join(__dirname, 'navigation.cjs'), 'utf8');
  const provider = {};
  require('node:vm').compileFunction(source, ['exports', 'require'])(provider, name => mocks[name] || require(name));
  provider.install({ subscriptions: [] }, watcher);
  return { api, changed, edit };
};
