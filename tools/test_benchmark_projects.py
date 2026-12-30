# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
import csv
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
import xml.etree.ElementTree as ET
from zipfile import ZipFile

from benchmark import generate
from benchmark_projects import document_snapshot, input_digest, copy_inputs, make_targets, make_two_sheets, make_workbook, project_snapshot


class ProjectBenchmarkTests(unittest.TestCase):
    def test_generated_sheet_has_exact_headers_and_numbered_cells(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            make_workbook(root, 3)
            with ZipFile(root / "data/items.xlsx") as archive:
                for part in archive.namelist():
                    ET.fromstring(archive.read(part))
                sheet = ET.fromstring(archive.read("xl/worksheets/sheet1.xml"))
            header, *rows = sheet.findall(".//{*}row")
            self.assertEqual([c.text for c in header.findall(".//{*}t")],
                             ["id"] + [f"value{i}" for i in range(1, 10)])
            self.assertEqual(len(rows), 3)
            for n, row in enumerate(rows, 1):
                self.assertEqual([int(c.text) for c in row.findall(".//{*}v")], list(range(n, n + 10)))

    def test_paired_targets_share_the_input_and_vary_only_projection(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = []
            for mode in ("same", "split"):
                root = Path(tmp) / mode
                root.mkdir()
                make_targets(root, 2, mode, False)
                config = (root / "ConfigForge.toml").read_text()
                self.assertEqual(config.count("[[targets]]"), 2)
                for name in ("server", "client"):
                    self.assertIn(f'output = "Out/{name}"', config)
                    tag = "common" if mode == "same" else name
                    self.assertIn(f'tags = ["{tag}"]', config)
                self.assertEqual('export_when = {any = ["server"]}' in config, mode == "split")
                data.append((root / "data/items.csv").read_bytes())
            self.assertEqual(*data)

    def test_mixed_sheet_and_two_table_inputs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            make_workbook(root, 2, True)
            with ZipFile(root / "data/items.xlsx") as archive:
                for part in archive.namelist():
                    ET.fromstring(archive.read(part))
                sheet = ET.fromstring(archive.read("xl/worksheets/sheet1.xml"))
                strings = ET.fromstring(archive.read("xl/sharedStrings.xml"))
            row = sheet.findall(".//{*}row")[1]
            self.assertEqual(len(strings), 1024)
            self.assertEqual([cell.get("t") for cell in row][1:6], ["s", "b", "n", "inlineStr", "str"])
            self.assertEqual(row[6].find("{*}f").text, "A2+1")
            self.assertEqual(row[6].find("{*}v").text, "2")
            pair = root / "pair"
            pair.mkdir()
            make_targets(pair, 3, "same", True)
            self.assertEqual((pair / "ConfigForge.toml").read_text().count("[[tables]]"), 2)
            self.assertEqual((pair / "data/items.csv").read_bytes(), (pair / "data/other.csv").read_bytes())

    def test_shared_workbook_and_linked_struct_fixtures(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            make_two_sheets(root, 4)
            with ZipFile(root / "data/items.xlsx") as archive:
                self.assertIsNone(archive.testzip())
                book = ET.fromstring(archive.read("xl/workbook.xml"))
                self.assertEqual([n.get("name") for n in book.findall(".//{*}sheet")], ["Items", "Other"])
                self.assertEqual(archive.read("xl/worksheets/sheet1.xml"), archive.read("xl/worksheets/sheet2.xml"))
            linked = root / "linked"
            linked.mkdir()
            make_targets(linked, 4, "split", True, True)
            config = (linked / "ConfigForge.toml").read_text()
            self.assertEqual(config.count("[[tables]]"), 3)
            self.assertIn('foreign_key = {target_table = "catalog"}', config)
            self.assertEqual((linked / "data/catalog.csv").read_text().splitlines()[2:], list("01234"))

    def test_secondary_index_values_are_unique(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            make_targets(root, 3, "split", True, True, True, True)
            self.assertIn('name = "by_label"', (root / "ConfigForge.toml").read_text())
            self.assertEqual((root / "data/catalog.csv").read_text().splitlines()[2:],
                             [f"{i},original{i}" for i in range(4)])

    def test_catalog_update_has_separate_key_and_label(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            make_targets(root, 4, "split", True, True, True)
            self.assertEqual((root / "data/catalog.csv").read_text().splitlines()[2:], [f"{i},original" for i in range(5)])
            self.assertIn('name = "label"', (root / "ConfigForge.toml").read_text())

    def test_deep_rows_include_lists_and_changing_nested_fields(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            generate(root, "deep", 1, 2, 13)
            with (root / "data/items.csv").open(newline="") as stream:
                _, _, *rows = csv.reader(stream)
            self.assertEqual(len(rows), 2)
            for key, value in rows:
                stats = json.loads(value)
                self.assertEqual(stats["base"]["id"], int(key))
                self.assertEqual(len(stats["extras"]), 3)
                self.assertEqual(stats["weights"], [1, 2, 3, 4])

    def test_input_identity_and_raw_doc_rewrites(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ("server", "client"):
                folder = root / "Out/Docs" / name
                folder.mkdir(parents=True)
                (folder / "index.html").write_text("first")
            docs = document_snapshot(root)
            digest = input_digest(root)
            (root / "Out/Docs/client/index.html").write_text("other")
            self.assertNotEqual(digest, input_digest(root))
            self.assertNotEqual(document_snapshot(root), docs)
            self.assertEqual(document_snapshot(root)["Docs/server/index.html"],
                             docs["Docs/server/index.html"])

    def test_digest_has_platform_independent_path_order(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            digest = hashlib.sha256()
            for name in ("Z/x", "a/x"):
                file = root / name
                file.parent.mkdir()
                file.write_bytes(b"x")
                digest.update(name.encode() + b"\0" + hashlib.sha256(b"x").digest())
            self.assertEqual(input_digest(root), digest.hexdigest())

    def test_only_copy_inputs_and_only_ignore_document_generation_time(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "ConfigForge.toml").touch()
            for name in ["Meta", "Data", ".configforge", "Out/Docs/client"]:
                (root / name).mkdir(parents=True)
            dest = root / "isolated"
            dest.mkdir()
            copy_inputs(root, dest)
            self.assertEqual({p.name for p in dest.iterdir()}, {"Meta", "Data", "ConfigForge.toml"})
            doc = root / "Out/Docs/client/index.html"
            content = '>Generated</span>: <span class="meta-value">2026-12-30T01:02:03Z</span>'
            doc.write_text(content)
            original = project_snapshot(root)["Docs/client/index.html"][0]
            doc.write_text(content.replace("03Z", "04Z"))
            self.assertEqual(project_snapshot(root)["Docs/client/index.html"][0], original)
            doc.write_text(content + "different")
            self.assertNotEqual(project_snapshot(root)["Docs/client/index.html"][0], original)
            doc.write_text(content + content)
            with self.assertRaises(SystemExit):
                project_snapshot(root)
