// SPDX-License-Identifier: Apache-2.0
const fs = require('node:fs/promises');
const { apply } = require('./rename-files.cjs');
const { moveAndCheck } = require('./asset-rename.cjs');

// Keep the table backups and inverse moves alive through verification and
// publication. Only the caller can reverse a move already made by Explorer.
async function transact({ files, moves, guard, verify, publish }) {
  let verified;
  const pending = moves.filter(move => !move.native);
  async function confirm() {
    await guard?.();
    for (const file of files) {
      if (!(await fs.readFile(file.file)).equals(file.after)) throw Error('Concurrent edit: ' + file.file);
    }
  }
  await apply(files, () => moveAndCheck(pending, async () => {
    verified = await verify();
    if (publish) await publish(verified, confirm);
  }), guard);
  return verified;
}

module.exports = { transact };
