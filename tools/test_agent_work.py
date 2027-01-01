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
        shutil.copyfile(Path(__file__).with_name("agent_cache.py"), self.tool.with_name("agent_cache.py"))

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


    @unittest.skipUnless(os.name == "posix" and shutil.which("lsof"), "Unix job cleanup")
    def test_retained_cross_repo_cache(self):
        setup = """
from pathlib import Path
import os, sys
job = Path(os.environ["AGENT_WORK"])
profile = job / "paired/server/target/debug"
folder = profile / "deps"
folder.mkdir(parents=True)
(profile / "build").mkdir()
(profile / ".cargo-lock").touch()
(profile.parent / "CACHEDIR.TAG").write_text("Signature: 8a477f597d28d172789f06886806bc55")
artifact = folder / "libdemo-0123456789abcdef.rlib"
artifact.write_bytes(b"!<arch>\\n")
dep = folder / "demo-0123456789abcdef.d"
dep.write_text(str(artifact) + ": src/lib.rs")
(folder / "note.md").write_text("evidence")
(folder / "manual.rlib").touch()
(job / "report.json").write_text("{}")
(job / "paired/server/Cargo.toml").touch()
sys.exit(17)
"""
        self.cli("run", "--verify", "--", sys.executable, "-c", setup, code=17)
        job, = self.pool.iterdir()
        deps = job / "paired/server/target/debug/deps"
        self.assertFalse(list(deps.glob("libdemo*.rlib")))
        self.assertTrue((deps / "manual.rlib").exists())
        self.assertTrue((deps / "note.md").exists())
        self.assertTrue((job / "report.json").exists())
        self.assertTrue((job / "paired/server/Cargo.toml").exists())
        self.cli("run", "--keep-builds", "--", sys.executable, "-c", setup, code=17)
        old, = self.pool.glob("*/paired/server/target/debug/deps/libdemo*.rlib")
        self.cli("caches", "--apply", code=2)
        self.cli("caches", "--offline", "--apply")
        self.assertTrue(old.exists())
        os.utime(old, (1, 1))
        self.cli("caches")
        self.assertTrue(old.exists())
        with old.open("rb"):
            self.cli("caches", "--offline", "--apply")
        self.assertTrue(old.exists())
        import fcntl
        with (old.parent.parent / ".cargo-lock").open() as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            self.cli("caches", "--offline", "--apply")
        self.assertTrue(old.exists())
        self.cli("caches", "--offline", "--apply")
        self.assertFalse(old.exists())

    @unittest.skipUnless(os.name == "posix" and shutil.which("lsof") and shutil.which("cargo"),
                         "requires Cargo and lsof")
    def test_verify_real_cargo_preserves_checkout_and_report(self):
        self.cli("run", "--verify", "--", sys.executable, "-c", """
import os, subprocess
from pathlib import Path
root = Path(os.environ['AGENT_WORK']) / 'repo'
(root / 'src').mkdir(parents=True)
(root / 'Cargo.toml').write_text('[workspace]\\n[package]\\nname="demo"\\nversion="0.1.0"\\n')
(root / 'src/main.rs').write_text('fn main() {}')
subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
subprocess.run(['cargo', 'build', '--offline', '--target-dir', 'target'], cwd=root, check=True)
assert (root / 'target/debug/demo').is_file()
(root / 'target/debug/results.json').write_text('{}')
""")
        job, = self.pool.iterdir()
        repo = job / "repo"
        self.assertTrue((repo / ".git").is_dir() and (repo / "src/main.rs").is_file())
        self.assertTrue((repo / "target/debug/results.json").is_file())
        self.assertFalse((repo / "target/debug/demo").exists())


if __name__ == "__main__":
    unittest.main()
