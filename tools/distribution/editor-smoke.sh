#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Exercise the compiled extension from the VSIX, with an isolated profile and CLI.
set -euo pipefail
: "${AGENT_WORK:?run with tools/agent_work.py}"
export CFS_TEST_PROJECT="$AGENT_WORK/editor"
export CFS_TEST_RECEIPT="$AGENT_WORK/passed"
export PATH="$(dirname "$1"):$PATH"
cp -R tests/fixtures/editor_project "$CFS_TEST_PROJECT"
unzip -q "$2" -d "$AGENT_WORK/vsix"
set --
if [[ -z "${CODE_BIN:-}" ]]; then
  curl --fail --location --retry 3 --max-time 180 \
    https://update.code.visualstudio.com/latest/linux-x64/stable -o "$AGENT_WORK/code.tar.gz"
  tar -xzf "$AGENT_WORK/code.tar.gz" -C "$AGENT_WORK"
  CODE_BIN="$AGENT_WORK/VSCode-linux-x64/code"
  # The portable archive has no root-owned SUID helper. Limit this flag to
  # the disposable hosted VM, never to user-supplied VS Code installations.
  if [[ "${RUNNER_ENVIRONMENT:-}" == github-hosted && "${RUNNER_OS:-}" == Linux ]]; then
    set -- --no-sandbox
  fi
  # Keep Chrome and Electron socket paths short on hosted Linux runners.
  export TMPDIR="${RUNNER_TEMP:-/tmp}"
fi
"$CODE_BIN" "$@" --disable-extensions --disable-gpu --disable-updates --disable-workspace-trust \
  --user-data-dir="$AGENT_WORK/p" --extensions-dir="$AGENT_WORK/extensions" \
  --extensionDevelopmentPath="$AGENT_WORK/vsix/extension" \
  --extensionTestsPath="$PWD/editors/vscode/smoke.cjs" "$CFS_TEST_PROJECT"
grep -Fx 'CFS extension host test passed' "$CFS_TEST_RECEIPT"
