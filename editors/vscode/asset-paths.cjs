// SPDX-License-Identifier: Apache-2.0
const path = require('node:path');

function owner(roots, file) {
  return [roots].flat().find(root => contains(root, file));
}

function contains(parent, file) {
  const rel = path.relative(parent, file);
  return !path.isAbsolute(rel) && rel !== '..' && !rel.startsWith('..' + path.sep);
}

function bases(policy) {
  if (!policy.roots) throw Error('Update the ConfigForge CLI before moving assets.');
  return policy.roots.flatMap(({ root, mount }) =>
    (policy.baseDirs.length ? policy.baseDirs : ['']).map(base => ({
      root: path.join(root, base.replaceAll('\\', '/')), mount: mount?.replace(/\/+$/, '')
    })));
}

// Match the authored spelling to the physical source before deriving a new
// one. A target may have a different mount or omit a base directory.
function relocate(value, policy, asset, destination) {
  let prefix = '', suffix = '', raw = value;
  for (const template of policy.wrappers || []) {
    const [left, right] = template.split('{value}');
    if (right !== undefined && raw.startsWith(left) && raw.endsWith(right)) {
      prefix = left;
      suffix = right;
      raw = raw.slice(left.length, raw.length - right.length);
      break;
    }
  }
  raw = raw.replaceAll('\\', '/');
  if (policy.pathStyle === 'mounted_object' && policy.objectSeparator) {
    const i = raw.lastIndexOf(policy.objectSeparator);
    if (i > raw.lastIndexOf('/')) {
      suffix = raw.slice(i) + suffix;
      raw = raw.slice(0, i);
    }
  }
  const roots = bases(policy);
  const options = new Set();
  for (const source of roots) {
    if (!contains(source.root, asset)) continue;
    const rel = path.relative(source.root, asset).split(path.sep).join('/');
    const mounted = policy.pathStyle !== 'relative' && source.mount && raw.startsWith(source.mount + '/');
    const authored = mounted ? raw.slice(source.mount.length + 1) : raw;
    const ext = path.extname(asset);
    const omit = ext && authored === rel.slice(0, -ext.length);
    if (!omit && authored !== rel) continue;
    const targets = contains(source.root, destination) ? [source] : roots.filter(r => contains(r.root, destination));
    for (const target of targets) {
      if (mounted && !target.mount) continue;
      let next = path.relative(target.root, destination).split(path.sep).join('/');
      if (omit) next = next.slice(0, -ext.length);
      options.add(prefix + (mounted ? target.mount + '/' : '') + next + suffix);
    }
  }
  if (options.size !== 1) throw Error('No unique reference in the configured asset roots for ' + value);
  return [...options][0];
}

module.exports = { bases, contains, owner, relocate };
