// SPDX-License-Identifier: Apache-2.0
const vscode = require('vscode');
const { LanguageClient, TransportKind, ErrorAction, CloseAction } = require('vscode-languageclient/node');

let client;
let pending = Promise.resolve();

async function stop() {
  const previous = client;
  client = undefined;
  if (previous) await previous.dispose();
}

async function start() {
  await stop();
  const config = vscode.workspace.getConfiguration('configforge');
  if (!vscode.workspace.isTrusted || !config.get('languageServer.enabled', true)) return;
  const command = config.get('languageServer.path', 'config-forge');
  client = new LanguageClient('configforge', 'ConfigForge CFS', {
    command, args: ['lsp'], transport: TransportKind.stdio
  }, {
    documentSelector: [{ language: 'configforge-cfs', scheme: 'file' },
                       { language: 'configforge-cfs', scheme: 'untitled' }],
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
  context.subscriptions.push(
    vscode.workspace.onDidGrantWorkspaceTrust(restart),
    vscode.workspace.onDidChangeConfiguration(event => {
      if (event.affectsConfiguration('configforge.languageServer')) restart();
    })
  );
  return restart();
};
exports.deactivate = () => pending.then(stop);
