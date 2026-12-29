// SPDX-License-Identifier: Apache-2.0
const { watch } = require('node:fs');
const fs = require('node:fs/promises');
const { randomUUID } = require('node:crypto');
const path = require('node:path');
const { contains } = require('./asset-paths.cjs');

async function read(file) {
  try { return JSON.parse(await fs.readFile(file, 'utf8')); }
  catch (error) { if (error.code !== 'ENOENT') throw error; }
}

async function write(file, data) {
  const tmp = file + '.' + randomUUID();
  await fs.writeFile(tmp, JSON.stringify(data), { flag: 'wx', mode: 0o600 });
  try { await fs.rename(tmp, file); }
  finally { await fs.rm(tmp, { force: true }); }
}

function alive(pid) {
  try { process.kill(pid, 0); return true; }
  catch (error) { return error.code !== 'ESRCH'; }
}

// The group lock serializes requests. Respond from live editor state, never
// accept a cached clean result or infer consent from a missed watch event.
async function join(file, conflict, refresh) {
  const dir = file + '.windows';
  await fs.mkdir(dir, { recursive: true, mode: 0o700 });
  const name = process.pid + '-' + randomUUID() + '.window';
  const marker = path.join(dir, name), query = path.join(dir, 'query');
  let closed = false, queue = Promise.resolve(), last;
  async function answer() {
    const request = await read(query);
    if (closed || !request || request.id === last || request.owner === name) return;
    last = request.id;
    await write(marker, { id: last, blocked: conflict(request.paths) });
  }
  const watcher = watch(dir, { persistent: false }, (_, changed) => {
    if (closed) return;
    if (changed === 'updated') refresh();
    if (!changed || changed === 'query') {
      queue = queue.then(answer).catch(e => console.warn('ConfigForge window check:', e.message));
    }
  });
  watcher.on('error', e => console.warn('ConfigForge window watcher:', e.message));
  try { await write(marker, {}); }
  catch (error) { watcher.close(); throw error; }

  async function peers() {
    const results = [];
    for (const entry of await fs.readdir(dir)) {
      const match = /^([1-9]\d*)-[a-f0-9-]+\.window$/.exec(entry);
      if (!match || entry === name) continue;
      const other = path.join(dir, entry);
      if (alive(Number(match[1]))) results.push(other);
      else await fs.rm(other, { force: true });
    }
    return results;
  }

  async function check(paths) {
    if (closed) throw Error('Workspace group changed.');
    const participants = await peers();
    let pending = participants;
    if (!pending.length) return;
    const id = randomUUID(), deadline = Date.now() + 2500;
    await write(query, { id, owner: name, paths });
    try {
      while (pending.length) {
        for (const peer of pending) {
          const response = await read(peer);
          if (!response) throw Error('A linked window closed or changed configuration. Retry the check.');
          if (response.id === id) {
            if (response.blocked) throw Error('Save or revert changes in another VS Code window: ' + response.blocked);
            pending = pending.filter(p => p !== peer);
          }
        }
        if (pending.length) {
          if (Date.now() > deadline) throw Error('Another VS Code window did not respond. Check that window and retry.');
          await new Promise(resolve => setTimeout(resolve, 25));
        }
      }
      if ((await peers()).some(other => !participants.includes(other))) {
        throw Error('A linked window opened during the check. Retry with all windows ready.');
      }
    } finally { await fs.rm(query, { force: true }); }
  }

  return {
    check,
    notify: () => write(path.join(dir, 'updated'), { id: randomUUID() }),
    async dispose() {
      closed = true;
      watcher.close();
      await queue;
      await fs.rm(marker, { force: true });
    }
  };
}

function dirty(documents, roots, paths, inputs) {
  for (const doc of documents) {
    if (doc.uri.scheme !== 'file' || !doc.isDirty) continue;
    const file = doc.uri.fsPath;
    if (roots.some(root => contains(root, file)) &&
        (inputs.test(file) || paths.some(p => contains(p, file)))) return file;
  }
}

async function workbookLocks(files) {
  for (const file of files) {
    if (!/\.xls[mx]$/i.test(file)) continue;
    for (const name of ['~$' + path.basename(file), '.~lock.' + path.basename(file) + '#']) {
      const lock = path.join(path.dirname(file), name);
      try { await fs.lstat(lock); }
      catch (error) { if (error.code === 'ENOENT') continue; throw error; }
      throw Error('Close the workbook and check its lock file: ' + lock);
    }
  }
}

module.exports = { join, dirty, workbookLocks };
