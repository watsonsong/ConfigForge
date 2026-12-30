# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
import csv
import json
from pathlib import Path
import tempfile
import unittest

from benchmark import validate_trace, BATCH, BUILD_STAGES, CASES, data_digest, generate
from benchmark_report import WORKLOADS, collect


class HeavyInputTest(unittest.TestCase):
    def test_interleaving_preserves_id_set_and_foreign_keys(self):
        for rows in (1, 6, 7):
            with self.subTest(rows=rows), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                generate(root, "heavy", 2, rows, 3, interleave=True)
                source, target = sorted((root / "data").glob("*.csv"))
                self.assertEqual(source.read_bytes(), target.read_bytes())
                ids = [int(line.split(",")[0]) for line in source.read_text().splitlines()[2:]]
                self.assertEqual(sorted(ids), list(range(1, rows + 1)))
                if rows > 1:
                    self.assertEqual(ids[:2], [1, rows])


class SingleTableInputTest(unittest.TestCase):
    def test_complex_inputs_change_per_row_and_wide_headers_are_complete(self):
        for case in ("lists-single", "nested-single", "wide-large"):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                tables, _, width = CASES[case]
                generate(root, case, tables, 3, width, output_format="mixed")
                source, = (root / "data").glob("*.csv")
                with source.open(newline="") as stream:
                    header, titles, *rows = csv.reader(stream)
                self.assertEqual(header, titles)
                self.assertEqual([int(row[0]) for row in rows], [1, 2, 3])
                if case == "wide-large":
                    self.assertEqual(len(set(header)), 500)
                    self.assertTrue(all(len(row) == 500 for row in rows))
                elif case == "lists-single":
                    for index, (_, values, items) in enumerate(rows):
                        self.assertEqual(json.loads(values)[0], index)
                        self.assertEqual(json.loads(items)[0]["id"], index)
                else:
                    for index, (_, stats) in enumerate(rows):
                        self.assertTrue(json.loads(stats)["attr0"].endswith(f"-{index}"))


class DataDigestTest(unittest.TestCase):
    def test_mixed_digest_checks_payloads_paths_and_missing_files(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for path in ["json/items.json", "bin/items.bin", "messagepack/items.msgpack"]:
                file = root / "out" / path
                file.parent.mkdir(parents=True)
                file.write_bytes(b"content")
            original = data_digest(root, 1, "mixed")
            file.write_bytes(b"other")
            self.assertNotEqual(data_digest(root, 1, "mixed"), original)
            file.write_bytes(b"content")
            moved = file.rename(file.with_name("renamed.msgpack"))
            self.assertNotEqual(data_digest(root, 1, "mixed"), original)
            moved.unlink()
            with self.assertRaises(SystemExit):
                data_digest(root, 1, "mixed")


class BenchmarkReportTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.directory = Path(temp.name)
        for case in WORKLOADS:
            tables, rows, width = CASES[case]
            self.records = [
                dict(case=case, tables=tables, rows=rows, width=width, jobs=jobs, sample=i,
                     input_blocks=0, output_blocks=0, stderr_bytes=0, report_bytes=0,
                     iteration=0, binary_sha256="a"*64, artifacts_sha256="b"*64,
                     input_bytes=100, artifacts=3*tables+2 if case == "multi" else tables, artifact_bytes=300, platform="test",
                     seconds=6-i, peak_rss_bytes=jobs*100+i,
                     trace=dict(target="bench", jobs=jobs, serial=jobs == 1, total_duration_us=180000,
                                stages=[dict(name=name, started_at_us=j*6000, status="succeeded", duration_us=i*1000)
                                        for j, name in enumerate(BUILD_STAGES)]))
                for i in reversed(range(6)) for jobs in (4, 1)
            ]
            for r in self.records:
                self.time_stages(r["trace"]["stages"])
            if case == "heavy":
                for record in self.records:
                    record["heavy_rules"] = "all"
            self.file = self.directory / f"{case}.jsonl"
            self.save()

    @staticmethod
    def time_stages(stages):
        for j, stage in enumerate(stages):
            stage["started_at_us"] = j * 6000
        for i, a, b in ((7, 8, 12), (16, 13, 16), (-1, 13, len(stages)-1)):
            stages[i].update(started_at_us=a*6000, duration_us=(b-a)*6000)

    def save(self):
        self.file.write_text("\n".join(map(json.dumps, self.records)))

    def collect(self):
        return collect(self.directory, "rev", "cpu", "rustc")

    def test_consistently_empty_or_wrong_outputs(self):
        for field in ("artifacts", "artifact_bytes", "input_bytes"):
            self.file.write_text("\n".join(json.dumps(dict(r, **{field: 0})) for r in self.records))
            with self.assertRaises(ValueError):
                self.collect()
        self.save()
        self.file.write_text(self.file.read_text().replace('{"case"', '{"case":"bad","case"', 1))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.collect()

    def test_public_micro_cases(self):
        from docs.collect_benchmarks import criterion, CRITERION_CASES
        sample = Path(__file__).parent / "docs/benchmark.json"
        cases = json.loads(sample.read_bytes())["criterion"]
        self.assertEqual(cases.keys(), CRITERION_CASES)
        for key, data in cases.items():
            path = self.directory / key / "new/sample.json"
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps(data))
        self.assertEqual(criterion(self.directory), cases)
        path.write_text(json.dumps(dict(data, sampling_mode="Unknown")))
        with self.assertRaises(ValueError):
            criterion(self.directory)
        path.write_text(json.dumps(data))
        path = self.directory / "rules/combined"
        with self.assertRaises(ValueError):
            criterion(self.directory / "rules")
        path.rename(self.directory / "rules/unknown")
        with self.assertRaises(ValueError):
            criterion(self.directory)
        (self.directory / "rules/unknown/new/sample.json").unlink()
        with self.assertRaises(ValueError):
            criterion(self.directory)

    def test_public_workbook(self):
        from docs.collect_benchmarks import excel
        rows = [dict(self.records[0], case="xlsx", output_format="mixed", tables=1,
                     width=10, artifacts=3, sample=i, phase=phase, variant=variant, iteration=int(phase == "rebuild"))
                for i in range(6) for phase in ("new", "rebuild") for variant in ("baseline", "candidate")]
        for r in rows:
            r.pop("platform")
            r.pop("heavy_rules", None)
            if r["phase"] == "rebuild":
                stages = r["trace"]["stages"]
                r["trace"] = dict(r["trace"], stages=[s for s in stages if s["name"] not in BUILD_STAGES[17:24]])
        self.records = rows
        self.save()
        self.assertEqual(len(excel(self.file, "xlsx")["samples"]), 24)
        for change in (dict(iteration=1), dict(iteration=False), dict(unexpected=True),
                       dict(artifacts=3.0), dict(input_blocks=-1), dict(stderr_bytes=True),
                       dict(seconds=float("nan")), dict(peak_rss_bytes=True),
                       dict(trace=dict(rows[0]["trace"], total_duration_us=1))):
            rows[0] = dict(rows[0], **change)
            self.save()
            with self.assertRaises(ValueError):
                excel(self.file, "xlsx")
            rows[0] = dict(rows[1], variant="baseline")

    def test_stage_intervals(self):
        trace = self.records[0]["trace"]
        stages = trace["stages"]
        stages[1]["started_at_us"] = 1
        validate_trace(trace, 4, published=True)
        with self.assertRaises(ValueError):
            validate_trace(dict(trace, jobs=1, serial=True), 1, published=True)
        stages[BUILD_STAGES.index("publication_sync")]["started_at_us"] = 0
        with self.assertRaises(ValueError):
            validate_trace(trace, 4, published=True)

    def test_publication_batches(self):
        stages = self.records[0]["trace"]["stages"]
        index = BUILD_STAGES.index(BATCH[0])
        stages[index:index] = [dict(stage) for stage in stages[index:index+3]]
        self.time_stages(stages)
        self.save()
        self.collect()

    def test_rules_are_explicit_and_heavy_only(self):
        path = self.directory / "heavy.jsonl"
        records = list(map(json.loads, path.read_text().splitlines()))
        for value in (None, "partial", ""):
            records[0]["heavy_rules"] = value
            path.write_text("\n".join(map(json.dumps, records)))
            with self.assertRaises(ValueError):
                self.collect()
        del records[0]["heavy_rules"]
        path.write_text("\n".join(map(json.dumps, records)))
        with self.assertRaises(ValueError):
            self.collect()

    def test_preserves_warmup_and_sample_order_by_job(self):
        samples = self.collect()["samples"]["ten-million"]
        self.assertEqual(samples["4"]["peak_rss_bytes"], list(range(400, 406)))
        self.assertEqual(samples["1"]["validate_data_ms"], list(range(6)))

    def test_rejects_mixed_or_incomplete_series(self):
        trace = self.records[0]["trace"]
        stages = trace["stages"]
        bad = [dict(trace, **change) for change in (
            dict(target="old"), dict(serial=True), dict(jobs=1), dict(total_duration_us=1),
            dict(extra=True), dict(stages=stages[:-1]), dict(stages=stages + stages[:1]),
            dict(stages=stages + [stages[BUILD_STAGES.index(BATCH[0])]]))]
        for field in (dict(started_at_us=False), dict(name="old"), dict(status="failed"),
                      dict(status="ok"), dict(detail=1), dict(duration_ms=2)):
            bad.append(dict(trace, stages=[dict(stages[0], **field), *stages[1:]]))
        for changes in ([dict(trace=t) for t in bad] + [dict(interleave_ids=0),
                        dict(unexpected=False), dict(iteration=False), dict(sample=0), dict(heavy_rules="all"), dict(artifacts_sha256="c"*64), dict(binary_sha256="d"*64),
                        dict(output_format="bin"), dict(interleave_ids=True), dict(rss_interval_ms=10), dict(rows=20), dict(peak_rss_bytes=0)]):
            with self.subTest(changes=changes):
                original = self.records[0]
                self.records[0] = dict(original, **changes)
                self.save()
                with self.assertRaises(ValueError):
                    self.collect()
                self.records[0] = original


if __name__ == "__main__":
    unittest.main()
