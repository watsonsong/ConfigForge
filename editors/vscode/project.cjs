// SPDX-License-Identifier: Apache-2.0
const vscode = require('vscode');
const path = require('node:path');
const fs = require('node:fs/promises');
const { execFile } = require('node:child_process');
const { promisify } = require('node:util');
const run = promisify(execFile);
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

async function invoke(folder, entry, signal, mode) {
  const exe = config(folder).get('languageServer.path', 'config-forge');
  let stdout;
  try {
    ({ stdout } = await run(exe, ['lsp', mode, entry], {
      cwd: folder.uri.fsPath, signal, timeout: 120000, maxBuffer: 32 * 1024 * 1024, windowsHide: true
    }));
  } catch (error) {
    if (mode !== '--check-project' || error.code !== 1 || !error.stdout) throw error;
    stdout = error.stdout;
  }
  const result = JSON.parse(stdout);
  if (result.schema_version !== 1) throw Error('Unexpected check result');
  return result;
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

module.exports = { config, inputs, inside, projects, invoke, position };
