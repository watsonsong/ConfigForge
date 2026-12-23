# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Exercise the real CLI only in disposable repository copies."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


class AgentWorkTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.pool = self.root / ".agent-work"
        self.tool = self.root / "tools" / "agent_work.py"
        self.tool.parent.mkdir()
        shutil.copyfile(Path(__file__).with_name(self.tool.name), self.tool)

    def cli(self, *args, code=0):
        proc = subprocess.run([sys.executable, str(self.tool), *args],
                              capture_output=True, text=True, cwd=self.root)
        self.assertEqual(proc.returncode, code, proc.stderr)
        return proc.stdout

    def test_exit_and_isolation(self):
        self.cli("run", "--isolated", "--", sys.executable, "-c",
                 "import os,sys,tempfile; e=os.environ; "
                 "assert tempfile.gettempdir()==e['AGENT_WORK']; "
                 "assert e['CARGO_TARGET_DIR']==e['TMPDIR']+'/target'; "
                 "sys.exit(17)", code=17)
        self.assertFalse(list(self.pool.iterdir()))

    def test_retention_and_scope(self):
        self.cli("run", "--keep", sys.executable, "-c", "pass")
        job, = self.pool.iterdir()
        stranger = self.pool / ("a" * 32)
        stranger.mkdir()
        link = job / "external"
        link.symlink_to(self.tool)
        self.assertIn("recent", self.cli("sweep", "--apply"))
        for item in [*job.iterdir(), job]:
            os.utime(item, (1, 1), follow_symlinks=False)
        self.assertIn("eligible", self.cli())
        self.assertTrue(job.exists())
        self.assertIn("removed", self.cli("sweep", "--apply"))
        self.assertFalse(job.exists())
        self.assertTrue(stranger.exists())
        self.assertTrue(self.tool.exists())

    def test_concurrent_sweep(self):
        self.cli("run", sys.executable, "-c", """
import os, pathlib, subprocess, sys
job = pathlib.Path(os.environ['AGENT_WORK'])
for item in [*job.iterdir(), job]:
    os.utime(item, (1, 1))
assert b'busy' in subprocess.check_output(
    [sys.executable, 'tools/agent_work.py', 'sweep', '--apply'])
""")

    def test_shared_cache(self):
        base = self.root / "target/debug"
        cache = base / "incremental"
        cache.mkdir(parents=True)
        (base / ".fingerprint").mkdir()
        report = base / "report"
        report.touch()
        self.cli("incremental")
        self.cli("incremental", "--apply", code=2)
        self.assertTrue(cache.exists())
        self.cli("incremental", "--offline", "--apply")
        self.assertFalse(cache.exists())
        self.assertTrue(report.exists())
        cache.symlink_to(self.tool.parent)
        self.cli("incremental", "--offline", "--apply")
        self.assertTrue(self.tool.exists())

    def test_refuse_pool_link(self):
        self.pool.symlink_to(self.tool.parent)
        self.cli("sweep", "--apply", code=1)
        self.cli("run", "false", code=1)


if __name__ == "__main__":
    unittest.main()
