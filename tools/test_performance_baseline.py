# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
import unittest

from performance_baseline import PHASES, compare, summarize


def batch():
    machine = dict(system="Linux", release="6", arch="aarch64", cores=4,
                   memory="peak_rss", timer="monotonic", fixture_sha256="0"*64)
    rows = []
    for sample in range(11):
        variants = ("baseline", "candidate")
        for variant in (variants[::-1] if sample % 2 else variants):
            for phase in PHASES:
                names = ["finish_artifacts"]
                if phase != "rebuild":
                    names.append("publication_journal")
                stages = [dict(name=name, status="succeeded", duration_us=1) for name in names]
                rows.append(dict(case="game-config", sample=sample, iteration=PHASES.index(phase), phase=phase, variant=variant,
                                 trace=dict(stages=stages), machine=machine, jobs=4, input_bytes=100,
                                 input_sha256="1"*64, binary_sha256=variant[0]*64, artifacts=91,
                                 artifact_bytes=32, artifacts_sha256=("d" if phase == "updated" else "e")*64,
                                 document_rewrites=0, cross_second=True,
                                 seconds=sample/1000 if sample else 99, peak_rss_bytes=1024))
    return rows


class PlatformBaseline(unittest.TestCase):
    def test_warmup_and_archive_lookup(self):
        ref = summarize([batch(), batch()], "vm")
        self.assertEqual(ref["metrics"]["updated"],
                         dict(samples=20, median_ms=5.5, p90_ms=9, median_peak_bytes=1024))
        self.assertEqual(ref["batches"][0]["median_ms"]["updated"], [5.5, 5.5])
        self.assertEqual(ref["batches"][1]["alerts"], [])
        current = dict(ref, binaries={"baseline": "a"*64, "candidate": "f"*64})
        self.assertEqual(compare(current, {"platforms": {"vm": ref}})["new"]["median_ms"], 1)
        for bad in (dict(ref, runner="other"), dict(ref, input_sha256="a"*64),
                    dict(ref, machine=dict(ref["machine"], arch="x86_64")), {"platforms": {}}):
            with self.assertRaises(ValueError):
                compare(current, bad)

    def test_corrupt_pairs(self):
        report = summarize([batch(), batch()], "vm")
        first, last = report["batches"]
        for invalid in (None, dict(first, alerts=["new/old"]),
                        dict(first, alerts=["new/seconds"]), dict(first, alerts=["updated/p90/seconds"]), dict(first, median_ms={}),
                        *(dict(first, p90_ms=dict(first["p90_ms"], new=pair))
                          for pair in ([True, 1], [1], [1e-12, 1], [float("inf"), 1]))):
            with self.assertRaises(ValueError):
                compare(report, dict(report, batches=[invalid, last]))
        speed = report["faster_on_both"]
        with self.assertRaises(ValueError):
            compare(report, dict(report, faster_on_both=dict(speed, new=not speed["new"])))

    def test_corrupt_reference(self):
        from copy import deepcopy
        current = summarize([batch(), batch()], "vm")
        for key, value in (("median_ms", True), ("median_ms", -5), ("median_ms", float("nan")),
                           ("p90_ms", 0), ("median_peak_bytes", float("inf")), ("samples", 19)):
            bad = deepcopy(current)
            bad["metrics"]["updated"][key] = value
            for reference in (bad, {"platforms": {"vm": bad}}):
                with self.assertRaises(ValueError):
                    compare(current, reference)
        with self.assertRaises(ValueError):
            compare(current, dict(current, platforms={"vm": current}))

    def test_joint_speed_requires_a_lower_median_and_tail(self):
        rounds = [batch(), batch()]
        for rows in rounds:
            for row in rows:
                if row["variant"] == "candidate":
                    if row["phase"] == "new":
                        row["seconds"] /= 2
                    if row["phase"] == "updated":
                        row["seconds"] *= 2 if row["sample"] >= 9 else 0.5
        report = summarize(rounds, "vm")
        self.assertEqual(report["faster_on_both"], dict(new=True, rebuild=False, updated=False))
        self.assertEqual(report["baseline_metrics"]["new"]["samples"], 20)
        self.assertEqual(report["batches"][1]["p90_ms"]["updated"], [9, 18])

    def test_reject_partial_and_inconsistent_runs(self):
        for rounds in ([batch()], [[], batch()], [batch(), batch()[1:]]):
            with self.assertRaises(ValueError):
                summarize(rounds, "vm")
        for field in ("binary_sha256", "input_sha256", "artifacts_sha256"):
            second = batch()
            second[-1][field] = "a"*64
            with self.assertRaises(ValueError):
                summarize([batch(), second], "vm")
        second = batch()
        second[0]["machine"]["fixture_sha256"] = "f"*64
        with self.assertRaises(ValueError):
            summarize([batch(), second], "vm")
