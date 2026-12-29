// SPDX-License-Identifier: Apache-2.0
const vscode = require('vscode');
const { LanguageClient, TransportKind, ErrorAction, CloseAction } = require('vscode-languageclient/node');

let client;
let watcher;
let pending = Promise.resolve();

async function stop() {
  const previous = client;
  client = undefined;
  watcher?.dispose();
  watcher = undefined;
  if (previous) await previous.dispose();
}

async function start() {
  await stop();
  const config = vscode.workspace.getConfiguration('configforge');
  if (!vscode.workspace.isTrusted || !config.get('languageServer.enabled', true)) return;
  const command = config.get('languageServer.path', 'config-forge');
  const projects = (vscode.workspace.workspaceFolders || []).flatMap(folder => {
    const paths = vscode.workspace.getConfiguration('configforge', folder.uri)
      .get('languageServer.projects', []);
    const entries = paths.length ? paths : ['toml', 'yaml', 'yml', 'cfs'].map(ext => 'ConfigForge.' + ext);
    return entries.map(name => vscode.Uri.joinPath(folder.uri, name).toString());
  });
  watcher = vscode.workspace.createFileSystemWatcher('**/*.{toml,yaml,yml,cfs}');
  client = new LanguageClient('configforge', 'ConfigForge CFS', {
    command, args: ['lsp'], transport: TransportKind.stdio
  }, {
    initializationOptions: { projects },
    synchronize: { fileEvents: watcher },
    documentSelector: [{ language: 'configforge-cfs', scheme: 'file' },
                       { language: 'configforge-cfs', scheme: 'untitled' },
                       { scheme: 'file', pattern: '**/*.{toml,yaml,yml}' }],
    initializationFailedHandler: () => false,
    errorHandler: {
      error: () => ({ action: ErrorAction.Shutdown }),
      closed: () => ({ action: CloseAction.DoNotRestart })
    }
  });
  await client.start();
}

function restart() {
  pending = pending.then(start).catch(error => {
    console.warn('ConfigForge CFS language service unavailable. Check configforge.languageServer.path.', error);
  });
  return pending;
}

exports.activate = context => {
  // One local watcher feeds data navigation, diagnostics and external sync.
  // The language client owns its separate protocol watcher across restarts.
  const files = vscode.workspace.createFileSystemWatcher('**/*');
  context.subscriptions.push(files);
  const planDataRename = (index, selection) => require('./data-plan.cjs').planDataRename(index, selection,
    async (method, params) => {
      await pending;
      if (!client?.isRunning() || client.initializeResult?.capabilities.experimental?.configforgeDataRename !== 1) {
        throw Error('Data rename requires a matching ConfigForge language server.');
      }
      return client.sendRequest(method, params);
    });
  const navigation = require('./navigation.cjs').install(context, files, planDataRename);
  require('./validation.cjs').install(context, navigation, files);
  context.subscriptions.push(
    vscode.workspace.onDidGrantWorkspaceTrust(restart),
    vscode.workspace.onDidChangeWorkspaceFolders(restart),
    vscode.workspace.onDidChangeConfiguration(event => {
      if (event.affectsConfiguration('configforge.languageServer')) restart();
    })
  );
  return restart().then(() => ({ planDataRename }));
};
exports.deactivate = () => pending.then(stop);
