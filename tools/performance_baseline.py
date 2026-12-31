# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Build a platform-local reference from independent paired GameConfig runs."""
import argparse
import json
import math
from performance_summary import read_record
from pathlib import Path
import re
from statistics import median

from performance_guard import cli_series, p90

PHASES = ("new", "rebuild", "updated")


def summarize(rounds, runner):
    """Keep the companion binary fixed within a calibration, not across releases."""
    if len(rounds) < 2 or not all(rounds) or not runner.strip():
        raise ValueError("need a runner identifier and at least two runs")
    hashes = {}
    outputs = {}
    events = []
    batches = []
    machine = rounds[0][0]["machine"]
    if not all(machine.get(k) for k in ("system", "release", "arch", "cores", "memory", "timer", "fixture_sha256")):
        raise ValueError("incomplete platform identity")
    source = rounds[0][0]["input_sha256"]
    for rows in rounds:
        for row in rows:
            if row["machine"] != machine or row["input_sha256"] != source:
                raise ValueError("cannot mix platforms, fixtures or input sets")
            hashes.setdefault(row["variant"], row["binary_sha256"])
            digest = row["artifacts_sha256"]
            if outputs.setdefault(row["phase"], digest) != digest:
                raise ValueError("inconsistent artifacts between runs")
        series = cli_series(rows, PHASES, hashes, game=True)
        batches.append(dict(
            alerts=sorted(key for key, v in series.items() if v["alert"]),
            p90_ms={name: [series[f"{name}/p90/seconds"][v] * 1000 for v in ("before", "after")]
                    for name in PHASES},
            median_ms={name: [series[f"{name}/seconds"][v] * 1000 for v in ("before", "after")]
                       for name in PHASES},
        ))
        events.extend(row for row in rows if row["sample"])
    if outputs["new"] != outputs["rebuild"] or outputs["updated"] == outputs["new"]:
        raise ValueError("invalid edit sequence")
    if any(not re.fullmatch("[0-9a-f]{64}", d)
           for d in (*hashes.values(), *outputs.values(), source, machine["fixture_sha256"])):
        raise ValueError("invalid digest")
    if hashes["baseline"] == hashes["candidate"]:
        raise ValueError("expected distinct binaries")

    def stats(phase, variant):
        group = [row for row in events if row["phase"] == phase and row["variant"] == variant]
        wall = [row["seconds"] * 1000 for row in group]
        return dict(samples=len(group), median_ms=median(wall), p90_ms=p90(wall),
                    median_peak_bytes=median(row["peak_rss_bytes"] for row in group))

    metrics = {name: stats(name, "candidate") for name in PHASES}
    before = {name: stats(name, "baseline") for name in PHASES}
    # Keep historical reference ratios separate from the same-run comparison.
    faster = {name: all(metrics[name][key] < before[name][key] for key in ("median_ms", "p90_ms"))
              for name in PHASES}
    return dict(version=1, runner=runner, machine=machine, input_sha256=source, jobs=4,
                binaries=hashes, artifacts=outputs, metrics=metrics, batches=batches,
                baseline_metrics=before, faster_on_both=faster)


def validate_batch(batch):
    if not isinstance(batch, dict) or set(batch) != {"alerts", "median_ms", "p90_ms"}:
        raise ValueError("invalid paired run")
    names = {f"{phase}/{metric}" for phase in PHASES
             for metric in ("seconds", "p90/seconds", "peak_rss_bytes")}
    alerts = batch["alerts"]
    if (not isinstance(alerts, list) or any(not isinstance(a, str) or a not in names for a in alerts)
            or len(set(alerts)) != len(alerts)):
        raise ValueError("invalid run alerts")
    for key in ("median_ms", "p90_ms"):
        series = batch[key]
        if not isinstance(series, dict) or set(series) != set(PHASES):
            raise ValueError("invalid paired phases")
        for pair in series.values():
            if (not isinstance(pair, list) or len(pair) != 2
                    or any(type(v) not in (int, float) or not 0 < v < math.inf for v in pair)):
                raise ValueError("invalid paired timings")
    for phase in PHASES:
        if any(a > b for a, b in zip(batch["median_ms"][phase], batch["p90_ms"][phase])):
            raise ValueError("paired median exceeds p90")
        # Paired win counts and per-run RSS are not stored. Only test necessary time bounds.
        for suffix, key, limit in (("seconds", "median_ms", 1.10), ("p90/seconds", "p90_ms", 1.25)):
            before, after = batch[key][phase]
            if f"{phase}/{suffix}" in alerts and after < limit * before:
                raise ValueError("timing alert contradicts paired measurements")


def validate_reference(report):
    if not isinstance(report, dict):
        raise ValueError("expected a platform report")
    machine = report.get("machine")
    batches = report.get("batches")
    if (type(report.get("version")) is not int or report["version"] != 1
            or type(report.get("jobs")) is not int or report["jobs"] != 4
            or not isinstance(report.get("runner"), str) or not report["runner"].strip()
            or not isinstance(machine, dict) or type(machine.get("cores")) is not int or machine["cores"] < 1
            or any(not isinstance(machine.get(k), str) or not machine[k].strip()
                   for k in ("system", "arch", "release", "timer", "memory"))
            or not isinstance(batches, list) or len(batches) < 2):
        raise ValueError("invalid reference environment or run count")
    for key, names in (("binaries", {"baseline", "candidate"}), ("artifacts", set(PHASES))):
        hashes = report.get(key)
        if not isinstance(hashes, dict) or set(hashes) != names:
            raise ValueError("invalid digest set")
        for digest in (*hashes.values(), report.get("input_sha256"), machine.get("fixture_sha256")):
            if not isinstance(digest, str) or not re.fullmatch("[a-f0-9]{64}", digest):
                raise ValueError("invalid reference digest")
    for name in ("metrics", "baseline_metrics"):
        series = report.get(name)
        if not isinstance(series, dict) or set(series) != set(PHASES):
            raise ValueError("invalid reference phases")
        for row in series.values():
            if (not isinstance(row, dict) or type(row.get("samples")) is not int
                    or row["samples"] != len(batches)*10
                    or any(type(row.get(k)) not in (int, float) or not 0 < row[k] < math.inf
                           for k in ("median_ms", "p90_ms", "median_peak_bytes"))
                    or row["p90_ms"] < row["median_ms"]):
                raise ValueError("invalid reference measurements")

    for batch in batches:
        validate_batch(batch)
    faster = report.get("faster_on_both")
    if not isinstance(faster, dict) or set(faster) != set(PHASES):
        raise ValueError("invalid speed comparison")
    for phase in PHASES:
        if faster[phase] is not all(report["metrics"][phase][key] < report["baseline_metrics"][phase][key]
                                    for key in ("median_ms", "p90_ms")):
            raise ValueError("inconsistent speed comparison")


def compare(current, reference):
    validate_reference(current)
    if "platforms" in reference:
        if not isinstance(reference["platforms"], dict) or "metrics" in reference:
            raise ValueError("ambiguous platform archive")
        reference = reference["platforms"].get(current["runner"])
        if reference is None:
            raise ValueError("no reference for runner")
    validate_reference(reference)
    for key in ("version", "runner", "machine", "input_sha256", "jobs", "artifacts"):
        if current[key] != reference[key]:
            raise ValueError(f"incompatible reference: {key}")
    return {phase: {key: current["metrics"][phase][key] / reference["metrics"][phase][key]
                    for key in ("median_ms", "p90_ms", "median_peak_bytes")}
            for phase in PHASES}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runner", required=True, help="stable name for this host or VM and storage")
    parser.add_argument("--reference", type=Path, help="compare only a matching platform and project")
    parser.add_argument("logs", type=Path, nargs="+")
    args = parser.parse_args()
    batches = [[read_record(line) for line in path.read_text(encoding="utf-8").splitlines()]
               for path in args.logs]
    if not all(batches) or any(batch in batches[:i] for i, batch in enumerate(batches)):
        parser.error("expected independent nonempty logs")
    result = summarize(batches, args.runner)
    validate_reference(result)
    if args.reference:
        result["ratios"] = compare(result, read_record(args.reference.read_text(encoding="utf-8")))
    print(json.dumps(result, indent=2, allow_nan=False))
