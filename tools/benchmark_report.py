# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Reduce verified benchmark.py JSONL files to the public documentation sample set."""
import argparse
import json
import math
from pathlib import Path
import re

from benchmark import CASES, trace_us

WORKLOADS = ("heavy", "multi", "text", "million", "large", "ten-million")
STAGES = ("prepare_export_branches", "validate_data", "generate_data_artifacts", "finish_artifacts")


def collect(directory, revision, cpu, rustc):
    report = dict(revision=revision, cpu=cpu, rustc=rustc, samples={})
    for case in WORKLOADS:
        with (directory / f"{case}.jsonl").open() as stream:
            records = [json.loads(line) for line in stream]
        expected = [(jobs, sample) for jobs in (1, 4) for sample in range(6)]
        if sorted((r["jobs"], r["sample"]) for r in records) != expected:
            raise ValueError(f"{case}: expected samples 0..5 for jobs 1 and 4")
        data = report["samples"][case] = {}
        for record in sorted(records, key=lambda r: r["sample"]):
            if (record["case"] != case or record["iteration"] != 0
                    or (record["tables"], record["rows"], record["width"]) != CASES[case]
                    or (record.get("heavy_rules") != "all" if case == "heavy" else "heavy_rules" in record) or record.get("interleave_ids")
                    or any(k in record for k in ("variant", "output_format", "phase", "dry_run", "rss_interval_ms"))):
                raise ValueError(f"{case}: unexpected workload or measurement mode")
            for field in ("binary_sha256", "artifacts_sha256"):
                if not re.fullmatch("[a-f0-9]{64}", record[field]):
                    raise ValueError(f"{case}: invalid {field}")
            for field in ("binary_sha256", "platform", "tables", "rows", "width", "input_bytes",
                          "artifacts", "artifact_bytes", "artifacts_sha256"):
                target = report if field in ("binary_sha256", "platform") else data
                if target.setdefault(field, record[field]) != record[field]:
                    raise ValueError(f"{case}: inconsistent {field}")

            series = data.setdefault(str(record["jobs"]), {})
            for field in ("seconds", "peak_rss_bytes"):
                if not math.isfinite(record[field]) or record[field] <= 0:
                    raise ValueError(f"{case}: invalid {field}")
                series.setdefault(field, []).append(record[field])
            stages = {s["name"]: trace_us(s) / 1000 for s in record["trace"]["stages"]
                      if s["status"] == "succeeded"}
            for name in STAGES:
                series.setdefault(name + "_ms", []).append(stages[name])
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--cpu", required=True)
    parser.add_argument("--rustc", required=True)
    args = parser.parse_args()
    print(json.dumps(collect(args.directory, args.revision, args.cpu, args.rustc), indent=2))
