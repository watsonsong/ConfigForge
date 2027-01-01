# SPDX-License-Identifier: Apache-2.0
"""Local release rehearsal. No credentials or network access."""
import io
import json
import os
from pathlib import Path
import shutil
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import release
import ci_downloads
from cases.consumer import check_runtime
import runtime_bundle


class ExampleManifest(unittest.TestCase):
    def test_packaged_runner_requires_manifest_even_with_bundle_script(self):
        import subprocess
        import sys
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "case_bundle.py").touch()
            cases = root / "cases"
            cases.mkdir()
            for name in ("run.py", "consumer.py", "readers.json", "scenarios.json"):
                shutil.copyfile(Path(__file__).parent / "cases" / name, cases / name)
            proc = subprocess.run([sys.executable, cases / "run.py", "review", "--cli", sys.executable],
                                  capture_output=True, text=True)
            self.assertEqual(proc.returncode, 2)
            self.assertIn("examples.json", proc.stderr)

    def test_format_order(self):
        from cases.consumer import MODULES, runtime_manifest
        expected = runtime_manifest("1")
        for lang, mapping in MODULES.items():
            with patch.dict(mapping, dict(reversed(list(mapping.items()))), clear=True):
                self.assertEqual(runtime_manifest("1"), expected)

    def test_manifest(self):
        import case_bundle as bundle
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for full in (False, True):
                bundle.write_manifest(root, "1", full)
                path = root / "examples.json"
                data = json.loads(path.read_text())
                for reader in data["readers"]:
                    (root / reader).parent.mkdir(exist_ok=True)
                    (root / reader).touch()
                self.assertEqual(bundle.read_manifest(root, "1", full), data)
                (root / reader).unlink()
                with self.assertRaises(ValueError):
                    bundle.read_manifest(root, "1", full)
                (root / reader).touch()
                for fields in (dict(package="wrong"), dict(readers=[]), dict(readers=data["readers"]*2),
                               dict(version="0"), dict(projects=[]), dict(extra=True)):
                    path.write_text(json.dumps(dict(data, **fields)))
                    with self.assertRaises(ValueError):
                        bundle.read_manifest(root, "1", full)


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.version = json.loads(Path("editors/vscode/package.json").read_text())["version"]
        self.tag = "v" + self.version
        for name in release.inventory(self.version):
            if name.endswith(".tar.gz"):
                with tarfile.open(self.root / name, "w:gz") as archive:
                    page = tarfile.TarInfo(name.removesuffix(".tar.gz") + "/index.html")
                    page.size = 6
                    archive.addfile(page, io.BytesIO(b"manual"))
                    binary = tarfile.TarInfo(name.removesuffix(".tar.gz") + "/config-forge")
                    binary.size = 3
                    archive.addfile(binary, io.BytesIO(b"cli"))
            elif name.endswith("-runtime.zip"):
                self.runtime = runtime_bundle.build(self.root, self.version)
            elif name.endswith(".zip"):
                with zipfile.ZipFile(self.root / name, "w") as archive:
                    page = "index.html" if name.endswith("-docs.zip") else name[:-4] + "/index.html"
                    archive.writestr(page, b"manual")
                    if name.endswith("-windows-x64.zip"):
                        archive.writestr(name[:-4] + "/config-forge.exe", b"cli")
        self.vsix = self.root / f"configforge-cfs-{self.version}.vsix"
        with zipfile.ZipFile(self.vsix, "w") as z:
            z.writestr("extension/package.json", json.dumps(dict(version=self.version)))
        prefix = f"config-forge-{self.version}-examples"
        with zipfile.ZipFile(self.root / (prefix + ".zip"), "w") as z:
            z.write(self.vsix, prefix + "/configforge-cfs.vsix")

    def test_flat_binary_rejected(self):
        path = self.root / f"config-forge-{self.version}-windows-x64.zip"
        with zipfile.ZipFile(path, "w") as archive:
            archive.writestr(path.stem + "/index.html", b"manual")
            archive.writestr("config-forge.exe", b"cli")
        with self.assertRaisesRegex(ValueError, "executable layout"):
            release.verify(self.root, self.version, create=True)

    def test_nested_binary_rejected(self):
        path = self.root / f"config-forge-{self.version}-macos-arm64.tar.gz"
        with tarfile.open(path, "w:gz") as archive:
            archive.addfile(tarfile.TarInfo("nested/bin/config-forge"))
        with self.assertRaisesRegex(ValueError, "executable layout"):
            release.verify(self.root, self.version, create=True)

    def test_matrix(self):
        self.assertEqual(len(release.matrix("")["include"]), 4)
        self.assertEqual(len(release.matrix(self.version)["include"]), 5)
        with self.assertRaises(ValueError):
            release.matrix(self.version + ".1")

    def test_download_summary_requires_matching_complete_run(self):
        sha = "a" * 40
        names = [r["suffix"] for r in release.matrix("")["include"]] + ["examples", "runtime", "docs", "skill", "vsix"]
        items = [dict(name="config-forge-dev-" + sha[:12] + "-" + k, expired=False, size_in_bytes=10) for k in names]
        self.assertIn("Ready /", ci_downloads.summary(sha, "success", items))
        zed = "configforge-zed-dev-" + sha[:12] + ".zip"
        items.append(dict(name=zed, expired=False, size_in_bytes=100))
        self.assertIn(zed + "` | Available", ci_downloads.summary(sha, "success", items))
        self.assertIn("Incomplete /", ci_downloads.summary(sha, "failure", items))
        items[0]["id"] = 456
        self.assertIn("runs/123/artifacts/456", ci_downloads.summary(sha, "success", items, "runs/123"))
        items[0]["expired"] = True
        self.assertNotIn("artifacts/456", ci_downloads.summary(sha, "success", items, "runs/123"))
        self.assertIn("Missing /", ci_downloads.summary(sha, "success", items))
        self.assertIn("Incomplete /", ci_downloads.summary("b" * 40, "success", items))

    def test_shared_consumer_contract(self):
        from cases.consumer import read_manifest, verify_runtime, runtime_manifest
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with self.assertRaises(FileNotFoundError):
                read_manifest(root)
            path = root / "runtime.json"
            data = runtime_manifest("1")
            path.write_text(json.dumps(data))
            verify_runtime(root, "1")
            path.write_text('{"version":"0",' + json.dumps(data)[1:])
            with self.assertRaisesRegex(ValueError, "Duplicate"):
                verify_runtime(root, "1")
            for language in ("python", "go", "gdscript", "cpp", "csharp"):
                data = runtime_manifest("1")
                data["languages"][language]["json"] = "wrong"
                path.write_text(json.dumps(data))
                with self.assertRaises(ValueError):
                    verify_runtime(root, "1")

    def test_external_reader_preflight(self):
        runtime_bundle.verify(self.runtime, self.version, self.root)
        folder = self.root / self.runtime.stem
        for language in ("cpp", "csharp"):
            sources = check_runtime(folder, language, self.version)
            with self.assertRaisesRegex(ValueError, "differs from CLI"):
                check_runtime(folder, language, "old")
            shutil.rmtree(sources / "binary_reader")
            with self.assertRaisesRegex(ValueError, "binary_reader"):
                check_runtime(folder, language, self.version)
        with self.assertRaisesRegex(ValueError, "runtime.json"):
            check_runtime(self.root, "cpp", self.version)
        (folder / "runtime.json").write_text('{"package":"examples"}', encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "Runtime ZIP"):
            check_runtime(folder, "cpp", self.version)

    def test_manifest(self):
        digest = release.verify(self.root, self.version, create=True)
        self.assertEqual(digest, release.verify(self.root, self.version))
        self.assertEqual(len((self.root / "SHA256SUMS").read_text().splitlines()), 10)
        (self.root / "SHA256SUMS").write_bytes(b"wrong")
        with self.assertRaisesRegex(ValueError, "Checksum"):
            release.verify(self.root, self.version)

    def test_unexpected_and_missing(self):
        extra = self.root / "old.zip"
        extra.touch()
        with self.assertRaisesRegex(ValueError, "old.zip"):
            release.verify(self.root, self.version, create=True)
        extra.unlink()
        self.vsix.unlink()
        with self.assertRaisesRegex(ValueError, "vsix"):
            release.verify(self.root, self.version, create=True)

    def test_runtime_sources(self):
        with zipfile.ZipFile(self.runtime) as archive:
            prefix = self.runtime.stem + "/"
            manifest = json.loads(archive.read(prefix + "runtime.json"))
            self.assertEqual(manifest["version"], self.version)
            self.assertEqual(manifest["runtimeReaderContract"], "1.0")
            self.assertEqual(set(manifest["languages"]), {"cpp", "rust", "java", "typescript", "csharp", "gdscript", "go", "python"})
            for path in archive.namelist():
                self.assertFalse(set(Path(path).parts) & {"node_modules", "dist", "target", "build"})
            for source in ("SnapshotBatch", "SnapshotStore"):
                self.assertIn(prefix + f"runtime/java/snapshots/src/configforge/runtime/snapshots/{source}.java",
                              archive.namelist())
            for language, formats in manifest["languages"].items():
                if language == "python":
                    self.assertEqual(formats, dict.fromkeys(("json", "bin", "messagepack"), "config_forge_runtime.py"))
                    self.assertIn(prefix + "runtime/python/config_forge_runtime.py", archive.namelist())
                    continue
                if language == "go":
                    self.assertEqual(set(formats), {"json", "messagepack", "bin"})
                    for file in ["go.mod", *formats.values()]:
                        self.assertIn(prefix + "runtime/go/" + file, archive.namelist())
                    continue
                if language == "gdscript":
                    self.assertEqual(formats, {"json": "loader.gd", "bin": "loader.gd"})
                    for script in ("integer.gd", "loader.gd"):
                        self.assertIn(prefix + "runtime/gdscript/" + script, archive.namelist())
                    continue
                self.assertEqual(set(formats), {"bin", "json", "messagepack"})
                for module in formats.values():
                    folder = f"{prefix}runtime/{language}/{module}/"
                    self.assertTrue(any(name.startswith(folder) for name in archive.namelist()), folder)

    def test_wrong_runtime_version(self):
        stale = runtime_bundle.contents("old")["runtime.json"]
        with zipfile.ZipFile(self.runtime, "w") as archive:
            for name, data in runtime_bundle.contents(self.version).items():
                archive.writestr(self.runtime.stem + "/" + name, stale if name == "runtime.json" else data)
        with self.assertRaisesRegex(ValueError, "runtime.json"):
            release.verify(self.root, self.version, create=True)

    def test_unexpected_runtime_file(self):
        with zipfile.ZipFile(self.runtime, "a") as archive:
            archive.writestr("target/stale", b"")
        with self.assertRaisesRegex(ValueError, "runtime archive inventory"):
            release.verify(self.root, self.version, create=True)

    def test_stale_manual(self):
        with zipfile.ZipFile(self.root / f"config-forge-{self.version}-docs.zip", "w") as z:
            z.writestr("index.html", b"old")
        with self.assertRaisesRegex(ValueError, "Different user manual"):
            release.verify(self.root, self.version, create=True)

    def test_mismatched_extension(self):
        with zipfile.ZipFile(self.vsix, "w") as z:
            z.writestr("extension/package.json", '{"version":"wrong"}')
        with self.assertRaisesRegex(ValueError, "VSIX version"):
            release.verify(self.root, self.version, create=True)

    @patch.dict(os.environ, GITHUB_REPOSITORY="test/project")
    @patch("release.subprocess.check_output", return_value="commit")
    def test_draft_promotion(self, _git):
        release.verify(self.root, self.version, create=True)
        draft = {}

        def fake(*args):
            if args[:2] == ("api", "--paginate"):
                return self.tag if draft else ""
            if args[0] == "api":
                return "commit"
            if args[:2] == ("release", "create"):
                self.assertIn("--draft", args)
                self.assertFalse(draft)
                draft.update(isDraft=True, body=args[args.index("--notes") + 1],
                             assets=[dict(name=p.name) for p in self.root.iterdir()])
            elif args[:2] == ("release", "view"):
                return json.dumps(draft)
            elif args[:2] == ("release", "download"):
                shutil.copytree(self.root, args[-1], dirs_exist_ok=True)
            elif args[:2] == ("release", "edit"):
                self.assertIn("--draft=false", args)
                draft.update(isDraft=False)
            else:
                self.fail(args)

        with patch("release.gh", side_effect=fake):
            release.release(self.root, self.tag, "draft")
            self.assertTrue(draft["isDraft"])
            asset = draft["assets"].pop()
            with self.assertRaisesRegex(ValueError, "Incomplete"):
                release.release(self.root, self.tag, "publish")
            self.assertTrue(draft["isDraft"])
            draft["assets"].append(asset)
            release.release(self.root, self.tag, "publish")
            self.assertFalse(draft["isDraft"])
            with self.assertRaisesRegex(ValueError, "published"):
                release.release(self.root, self.tag, "publish")
