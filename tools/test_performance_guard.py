# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
import json
from pathlib import Path
import tempfile
import unittest

from performance_guard import cli_target, cli_series, compare_case, regression


class PerformanceTests(unittest.TestCase):
    def test_checkout_targets_do_not_alias(self):
        from unittest.mock import patch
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
        series = cli_series(rows, (None,))
        self.assertTrue(series["full/seconds"]["alert"])
        self.assertFalse(series["full/peak_rss_bytes"]["alert"])
        with self.assertRaises(ValueError):
            cli_series(rows[:-1], (None,))
        for bad in (dict(variant="candidate"), dict(artifacts_sha256="b" * 64),
                    dict(trace=dict(stages=[])), dict(seconds=float("nan"))):
            with self.assertRaises(ValueError):
                cli_series([dict(rows[0], **bad), *rows[1:]], (None,))
