# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
import json
from pathlib import Path
import tempfile
import unittest

from unittest.mock import patch

from performance_guard import cli_target, cli_series, compare, compare_case, regression
from performance_summary import previous, write_summary


class PerformanceTests(unittest.TestCase):
    def test_checkout_targets_do_not_alias(self):
        with patch.dict("os.environ", {"CARGO_TARGET_DIR": "/tmp/target"}):
            self.assertNotEqual(cli_target(Path("base")), cli_target(Path("candidate")))
            self.assertEqual(cli_target(Path("base")), cli_target(Path("base/.")))

    def test_significance_and_direction_must_agree(self):
        slow = dict(ratio=1.2, lower=0.05)
        self.assertTrue(regression([slow, slow]))
        for other in (dict(ratio=1.05, lower=0.03), dict(ratio=1.4, lower=-0.02)):
            self.assertFalse(regression([slow, other]))

    def test_inverse_interval_and_sample_validation(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for label, total in (("reference", 24), ("new", 20)):
                (root / label).mkdir()
                data = dict(sampling_mode="Flat", times=[total] * 30, iters=[2] * 30)
                path = root / label / "sample.json"
                path.write_text(json.dumps(data))
            (root / "change").mkdir()
            interval = dict(confidence_level=0.95, lower_bound=-0.25, upper_bound=-0.1)
            (root / "change/estimates.json").write_text(json.dumps(
                dict(mean=dict(confidence_interval=interval))))
            item = compare_case(root, True)
            self.assertAlmostEqual(item["ratio"], 1.2)
            self.assertAlmostEqual(item["lower"], 1 / 0.9 - 1)
            self.assertAlmostEqual(item["upper"], 1 / 0.75 - 1)
            data["iters"].pop()
            path.write_text(json.dumps(data))
            with self.assertRaises(ValueError):
                compare_case(root, False)

    def test_cli_warmup_integrity_and_alert(self):
        pair = ("baseline", "candidate")
        rows = [dict(case="deep", sample=i, variant=v, input_bytes=999, artifacts=3,
                     artifact_bytes=200, artifacts_sha256="a" * 64, peak_rss_bytes=200,
                     seconds=2 if (v == "candidate") == bool(i) else 1,
                     trace=dict(stages=[dict(status="succeeded")]))
                for i in range(6) for v in (pair if i % 2 == 0 else pair[::-1])]
        hashes = dict(baseline="old", candidate="new")
        for r in rows:
            r.update(binary_sha256=hashes[r["variant"]], jobs=4)
        for change in (dict(binary_sha256="new"), dict(jobs=3)):
            with self.assertRaises(ValueError):
                cli_series([dict(rows[0], **change), *rows[1:]], (None,), hashes)
        rows[-1]["seconds"] = 8
        series = cli_series(rows, (None,), hashes)
        self.assertTrue(series["full/seconds"]["noisy"])
        self.assertTrue(series["full/seconds"]["alert"])
        self.assertFalse(series["full/peak_rss_bytes"]["alert"])
        with self.assertRaises(ValueError):
            cli_series(rows[:-1], (None,))
        for bad in (dict(variant="candidate"), dict(artifacts_sha256="b" * 64),
                    dict(trace=dict(stages=[])), dict(seconds=float("nan"))):
            with self.assertRaises(ValueError):
                cli_series([dict(rows[0], **bad), *rows[1:]], (None,))

    def test_only_repeated_alerts_are_confirmed(self):
        slow = [dict(ratio=1.3, lower=0.1)] * 2
        flat = [dict(ratio=1, lower=-0.1)] * 2
        cli = {"catalog": {"updated/seconds": {"alert": True}}}
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp)
            binary = {"cli": dest / "exe"}
            binary["cli"].write_bytes(b"binary")
            first = {"encoding/json": slow, "encoding/bin": slow, "parsing/mixed": flat}
            retry = {"encoding/json": slow, "encoding/bin": flat}
            with patch("performance_guard.cpu", side_effect=[first, retry]) as cpu_run, \
                    patch("performance_guard.cli", side_effect=[cli, cli]) as cli_run:
                report = compare(binary, binary, dest, [])
            self.assertEqual(cpu_run.call_args.args[-1], set(retry))
            self.assertEqual(cli_run.call_args.args[-1], {"catalog"})
            self.assertEqual(report["cpu_regressions"], ["encoding/json"])
            self.assertEqual(report["unconfirmed"], ["encoding/bin"])
            self.assertEqual(report["cli_warnings"], ["catalog/updated/seconds"])
            self.assertEqual(report["cpu"], first)

    def test_history_filters_and_summary(self):
        pair = [dict(before_ns=10, after_ns=9, ratio=0.9)] * 2
        env = dict(system="Linux", arch="arm64", cores=4, rustc="rustc", fixture_sha256="h")
        hashes = dict(baseline="before", candidate="after")
        report = dict(environment=env, cli_sha256=hashes, cpu={"encoding/json": pair},
                      cli={}, recheck=dict(cpu={"encoding/json": pair}, cli={}),
                      cpu_regressions=[], cli_warnings=[], unconfirmed=[])
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            dest = root / "current"
            for name, data in [("current", report), ("good", report),
                               ("wrong", dict(report, environment=dict(env, cores=1))),
                               ("changed", dict(report, cli_sha256=dict(hashes, baseline="x")))]:
                (root / name).mkdir()
                (root / name / "report.json").write_text(json.dumps(data))
            self.assertEqual(previous(report, dest, root), [{"encoding/json": 0.9}])
            write_summary(report, dest, root)
            summary = (dest / "summary.md").read_text()
            self.assertIn("Recheck encoding/json", summary)
            self.assertIn("-10.0% | -10.0%", summary)
