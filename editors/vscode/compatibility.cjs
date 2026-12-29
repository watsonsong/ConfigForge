// SPDX-License-Identifier: Apache-2.0
// Public contracts retained since 0.1.0. Keep additions possible and review
// changes to existing command IDs, settings and trust boundaries explicitly.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

function check(root) {
  const manifest = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
  const readme = fs.readFileSync(path.join(root, root === __dirname ? 'README.md' : 'readme.md'), 'utf8');
  const { commands, configuration } = manifest.contributes;
  assert.equal(manifest.capabilities.untrustedWorkspaces.supported, 'limited');
  assert.equal(new Set(commands.map(c => c.command)).size, commands.length);
  for (const name of [
    'validateProject', 'openSheet', 'copyCellValue', 'refreshData', 'assetReferences',
    'renameData', 'renameAsset', 'moveAsset', 'renameAssetDirectory', 'undoWorkspaceAssets',
    'redoWorkspaceAssets', 'recoverWorkspaceAssets', 'clearWorkspaceAssets', 'syncExternalAssets'
  ]) {
    const id = 'configforge.' + name;
    assert.equal(commands.find(c => c.command === id)?.enablement, 'isWorkspaceTrusted', id);
  }
  for (const { title } of commands) assert(readme.includes(title), 'Undocumented command ' + title);
  const settings = configuration.properties;
  function setting(name, type, value, scope, extra = {}) {
    const id = 'configforge.' + name;
    assert(settings[id], 'Missing setting ' + id);
    for (const [key, expected] of Object.entries({ type, default: value, scope, ...extra })) {
      assert.deepEqual(settings[id][key], expected, id + '.' + key);
    }
  }
  setting('validation.onSave', 'boolean', false, 'resource');
  setting('languageServer.enabled', 'boolean', true);
  setting('languageServer.path', 'string', 'config-forge', 'machine');
  setting('languageServer.projects', 'array', [], 'resource', { items: { type: 'string' } });
  for (const mode of ['externalSync', 'explorerSync']) {
    setting('assets.' + mode, 'string', 'prompt', 'machine', { enum: ['prompt', 'always', 'never'] });
  }
  setting('assets.linkedWorkspaces', 'array', [], 'machine', { items: { type: 'string' }, uniqueItems: true });
  setting('assets.workspaceHistory', 'boolean', true, 'machine');
  for (const [suffix, value, maximum] of [['MaxSteps', 24, 128], ['MaxMiB', 64, 256], ['RetentionDays', 30, 365]]) {
    setting('assets.workspaceHistory' + suffix, 'integer', value, 'machine', { minimum: 1, maximum });
  }
  for (const id of Object.keys(settings)) assert(readme.includes('`' + id + '`') || readme.includes('"' + id + '"'), 'Undocumented setting ' + id);
  return manifest;
}

if (require.main === module) check(__dirname);
module.exports = { check };
