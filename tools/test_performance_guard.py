# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
import json
from pathlib import Path
import tempfile
import unittest

from unittest.mock import patch

from benchmark import read_trace, stage_samples, trace_us
from performance_guard import publication_stats, cli_target, cli_series, compare, compare_case, failed, regression
from performance_summary import previous, write_summary


class PerformanceTests(unittest.TestCase):
    def test_microsecond_trace_boundaries(self):
        stage = dict(name="publication_hints", started_at_us=300,
                     duration_us=125)
        trace = dict(total_duration_us=1200, stages=[stage])
        samples = [(299999, 99), (300000, 10), (424999, 12), (425000, 50)]
        self.assertEqual(stage_samples(trace, samples, 1200000),
                         [dict(stage="publication_hints", count=2, max_rss_bytes=12)])
        stats = publication_stats([dict(variant="a", sample=1, trace=trace)], "a")
        self.assertEqual(stats["stages_us"]["publication_hints"]["median"], 125)
        self.assertNotIn("publication_journal", stats["stages_us"])
        for invalid in (dict(duration_ms=7), {}, *[dict(duration_us=v) for v in (-1, True, 1.5, None)]):
            with self.assertRaisesRegex(ValueError, "duration_us"):
                trace_us(invalid)
        self.assertEqual(trace_us(dict(duration_us=0)), 0)
        for record, key in ((trace, "total_duration_us"), (stage, "started_at_us")):
            value = record.pop(key)
            with self.assertRaisesRegex(ValueError, key):
                stage_samples(trace, samples, 1200000)
            record[key] = value

    def test_trace_without_rss_still_requires_microseconds(self):
        from unittest.mock import Mock
        path = Mock()
        path.read_bytes.return_value = b'{"target":"bench","jobs":1,"serial":true,"total_duration_us":1000,"stages":[{"started_at_us":0,"duration_ms":1}]}'
        with self.assertRaisesRegex(ValueError, "duration_us"):
            read_trace(path)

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
            estimates = root / "change/estimates.json"
            for invalid in (dict(lower_bound=False, upper_bound=1), dict(lower_bound=-1),
                            dict(upper_bound=float("inf")), dict(confidence_level=0.90)):
                estimates.write_text(json.dumps(dict(mean=dict(confidence_interval=dict(interval, **invalid)))))
                with self.assertRaises(ValueError):
                    compare_case(root, False)
            estimates.write_text(json.dumps(dict(mean=dict(confidence_interval=interval))))
            for bad in (dict(iters=[1.5]*30), dict(times=[True]*30), dict(sampling_mode="Linear"),
                        dict(extra=True)):
                path.write_text(json.dumps(dict(data, **bad)))
                with self.assertRaises(ValueError):
                    compare_case(root, False)
            path.write_text('{"iters": [],' + json.dumps(data)[1:])
            with self.assertRaises(ValueError):
                compare_case(root, False)
            data["iters"].pop()
            path.write_text(json.dumps(data))
            with self.assertRaises(ValueError):
                compare_case(root, False)

    def test_cli_warmup_integrity_and_alert(self):
        pair = ("baseline", "candidate")
        rows = [dict(case="deep", iteration=0, sample=i, variant=v, input_bytes=999, artifacts=3,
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

    def test_cross_second_docs_publication_excludes_warmup_and_parent(self):
        pair = ("baseline", "candidate")
        rows = [dict(case="docs", phase="rebuild", iteration=1, sample=i, variant=v, cross_second=True,
                     document_rewrites=2 if v == "baseline" else 0,
                     input_bytes=344, artifacts=4, artifact_bytes=90,
                     artifacts_sha256="a" * 64, peak_rss_bytes=200, seconds=1,
                     trace=dict(stages=[dict(name=name, duration_us=t * 1000, status="succeeded")
                                        for name,t in (("publication_journal", 2),
                                                       ("publication_write", 3),
                                                       ("publication_sync", 5),
                                                       ("publication_prepare", 7 if i else 100),
                                                       ("publication_cleanup", 4),
                                                       ("finish_artifacts", 30))]))
                for i in range(6) for v in (pair if i % 2 == 0 else pair[::-1])]
        stats = cli_series(rows, ("rebuild",))["rebuild/seconds"]["publication"]
        self.assertEqual(stats["baseline"]["document_rewrites"], 10)
        self.assertEqual(stats["candidate"]["journals"], 5)
        self.assertEqual(stats["baseline"]["max_prepare_ms"], 15)
        self.assertEqual(stats["candidate"]["cleanup_ms"], 4)
        for change in (dict(document_rewrites=1), dict(cross_second=False)):
            with self.assertRaises(ValueError):
                cli_series([rows[0], dict(rows[1], **change), *rows[2:]], ("rebuild",))

    def test_game_gate_checks_paired_tails_and_publication(self):
        stages = [dict(name="finish_artifacts", duration_us=2000, status="succeeded")]
        pair = ("baseline", "candidate")
        rows = [dict(case="game-config", phase="rebuild", iteration=1, sample=i, variant=v,
                     machine=dict(system="macOS", release="1", arch="arm64", timer="clock", cores=4,
                                  memory="peak_rss", fixture_sha256="c"*64),
                     input_sha256="d"*64, artifacts_sha256="a"*64, input_bytes=1,
                     artifact_bytes=8, artifacts=1, cross_second=True, document_rewrites=0,
                     seconds=1 if v == "baseline" else (1.5 if i >= 9 else 1.05),
                     peak_rss_bytes=100 if v == "baseline" else 120,
                     trace=dict(stages=stages))
                for i in range(11) for v in (pair if i % 2 == 0 else pair[::-1])]
        def run():
            return cli_series(rows, ("rebuild",), game=True)

        for key, value in (("iteration", 99), ("iteration", True), ("machine", None),
                           ("document_rewrites", False), ("sample", False)):
            original = rows[0][key]
            rows[0][key] = value
            with self.assertRaises(ValueError):
                run()
            rows[0][key] = original
        series = run()
        self.assertFalse(series["rebuild/seconds"]["alert"])
        self.assertTrue(series["rebuild/peak_rss_bytes"]["alert"])
        self.assertTrue(series["rebuild/p90/seconds"]["alert"])
        self.assertEqual(series["rebuild/p90/seconds"]["after"], 1.5)
        rows[-1]["seconds"] = 1
        self.assertFalse(run()["rebuild/p90/seconds"]["alert"])
        rows[-1]["input_sha256"] = "different"
        with self.assertRaisesRegex(ValueError, "inputs"):
            run()
        rows[-1]["input_sha256"] = "d"*64
        rows[-1]["trace"] = dict(stages=stages + [dict(name="publication_journal")])
        with self.assertRaisesRegex(ValueError, "transaction"):
            run()

    def test_game_gate_only_blocks_confirmed_game_metrics(self):
        report = dict(cpu_regressions=[], cli_warnings=["publication/new/seconds"],
                      unconfirmed=["game/rebuild/seconds"])
        self.assertFalse(failed(report, True, True))
        report["cli_warnings"].append("game/updated/p90/seconds")
        self.assertFalse(failed(report, True, False))
        self.assertTrue(failed(report, False, True))
        report.update(cpu_regressions=["encoding/resolve"], cli_warnings=[])
        self.assertTrue(failed(report, True, False))
        self.assertFalse(failed(report, False, True))

    def test_tail_spike_rechecks_without_forcing_a_warning(self):
        noisy = {"game": {"new/seconds": {"alert": False, "noisy": True}}}
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp)
            binary = {"cli": dest / "exe"}
            binary["cli"].write_bytes(b"bin")
            with patch("performance_guard.cpu", return_value={}), \
                    patch("performance_guard.cli", return_value=noisy) as run:
                report = compare(binary, binary, dest, [], dest / "fixture")
            self.assertEqual(run.call_args.args[-1], {"game"})
            self.assertEqual(run.call_args.kwargs["game_config"], dest / "fixture")
            self.assertEqual(report["noisy_projects"], ["game"])
            self.assertFalse(report["cli_warnings"])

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
        env = dict(system="Linux", arch="arm64", cores=4, rustc="rustc", fixture_sha256="f"*64)
        hashes = dict(baseline="a"*64, candidate="b"*64)
        report = dict(environment=env, cli_sha256=hashes, cpu={"encoding/json": pair},
                      cli={}, recheck=dict(cpu={"encoding/json": pair}, cli={}),
                      cpu_regressions=[], cli_warnings=[], unconfirmed=[])
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            dest = root / "current"
            for name, data in [("current", report), ("good", report),
                               ("wrong", dict(report, environment=dict(env, cores=1))),
                               ("changed", dict(report, cli_sha256=dict(hashes, baseline="c"*64)))]:
                (root / name).mkdir()
                (root / name / "report.json").write_text(json.dumps(data))
            self.assertEqual(previous(report, dest, root), [{"encoding/json": 0.9}])
            write_summary(report, dest, root)
            summary = (dest / "summary.md").read_text()
            self.assertIn("Recheck encoding/json", summary)
            self.assertIn("-10.0% | -10.0%", summary)

    def test_corrupt_history(self):
        from performance_summary import read_record, validate_report
        from performance_guard import game_identity
        for raw in ('{"x":1,"x":2}', '{"x":1e400}', '{"y":[NaN]}'):
            with self.assertRaises(ValueError):
                read_record(raw)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "game.jsonl"
            path.write_text("\n".join(json.dumps(dict(input_sha256=c*64)) for c in "ab"))
            with self.assertRaises(ValueError):
                game_identity(path)
        report = dict(environment=dict(system="Linux", arch="x", rustc="r", cores=1,
                                       fixture_sha256="f"*64),
                      cli_sha256=dict(baseline="1"*64, candidate="2"*64), cpu={}, cli={})
        for invalid in (True, 0, -1, "10", 2):
            report["cpu"]["test"] = [dict(before_ns=1, after_ns=1, ratio=invalid)] * 2
            with self.assertRaises(ValueError):
                validate_report(report)

    def test_windows_collects_the_kernel_peak_after_wait(self):
        from benchmark import wait_metrics
        from unittest.mock import Mock
        child = Mock()
        child._handle = 2345
        with patch("benchmark.sys.platform", "win32"), patch("benchmark.windows_peak", return_value=8192) as peak:
            self.assertEqual(wait_metrics(child, 0, []), (8192, None, None))
            child.wait.assert_called_once_with()
            peak.assert_called_once_with(2345)
            with self.assertRaisesRegex(ValueError, "working set"):
                wait_metrics(child, 1, [])

    def test_trend_uses_independent_older_runs_across_baselines(self):
        import os
        from performance_summary import trend

        def report(i, value, arch="arm64"):
            return dict(environment=dict(arch=arch, system="Linux", cores=4, rustc="rustc",
                                         fixture_sha256="f"*64, game_sha256="a"*64),
                        cli_sha256=dict(baseline=f"{i:064x}", candidate="b"*64),
                        cpu={}, cli={"game": {"updated/seconds": dict(
                            before=1, after=value, ratio=value, noisy=False)}})

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            key = "game/updated/seconds"
            current = report(10, 1.2)
            for i, value in enumerate([10, 1, 1, 1, 1, 1, 1.3, 0.3]):
                path = root / str(i) / "report.json"
                path.parent.mkdir()
                path.write_text(json.dumps(report(i, value, "x64" if i == 7 else "arm64")))
                os.utime(path, (1000 + i, 1000 + i))
                if i < 3:
                    self.assertFalse(trend(current, root, root))
            change = trend(current, root, root)[key]
            self.assertEqual(change["samples"], 5)
            self.assertEqual(change["reference"], 1000)
            self.assertEqual(change["previous"], 1300)
            self.assertTrue(change["sustained"])
            self.assertFalse(trend(report(11, 1.01), root, root)[key]["sustained"])
            self.assertFalse(trend(current, root / "6", root)[key]["sustained"])
