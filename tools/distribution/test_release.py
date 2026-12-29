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
            elif name.endswith(".zip"):
                with zipfile.ZipFile(self.root / name, "w") as archive:
                    page = "index.html" if name.endswith("-docs.zip") else name[:-4] + "/index.html"
                    archive.writestr(page, b"manual")
        self.vsix = self.root / f"configforge-cfs-{self.version}.vsix"
        with zipfile.ZipFile(self.vsix, "w") as z:
            z.writestr("extension/package.json", json.dumps(dict(version=self.version)))
        prefix = f"config-forge-{self.version}-examples"
        with zipfile.ZipFile(self.root / (prefix + ".zip"), "w") as z:
            z.write(self.vsix, prefix + "/configforge-cfs.vsix")

    def test_matrix(self):
        self.assertEqual(len(release.matrix("")["include"]), 4)
        self.assertEqual(len(release.matrix(self.version)["include"]), 5)
        with self.assertRaises(ValueError):
            release.matrix(self.version + ".1")

    def test_manifest(self):
        digest = release.verify(self.root, self.version, create=True)
        self.assertEqual(digest, release.verify(self.root, self.version))
        self.assertEqual(len((self.root / "SHA256SUMS").read_text().splitlines()), 9)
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
