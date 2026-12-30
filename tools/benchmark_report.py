# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Reduce verified benchmark.py JSONL files to the public documentation sample set."""
import argparse
import json
import math
from pathlib import Path
import re

from benchmark import CASES, trace_us, unique_object, validate_trace

WORKLOADS = ("heavy", "multi", "text", "million", "large", "ten-million")
STAGES = ("prepare_export_branches", "validate_data", "generate_data_artifacts", "finish_artifacts")


def collect(directory, revision, cpu, rustc):
    if not all(isinstance(s, str) and s.strip() for s in (revision, cpu, rustc)):
        raise ValueError("missing benchmark metadata")
    report = dict(revision=revision, cpu=cpu, rustc=rustc, samples={})
    for case in WORKLOADS:
        with (directory / f"{case}.jsonl").open() as stream:
            records = [json.loads(line, object_pairs_hook=unique_object) for line in stream]
        if any(not isinstance(r, dict) or any(type(r.get(k)) is not int for k in ("jobs", "sample"))
               for r in records):
            raise ValueError(f"{case}: malformed sample")
        expected = [(jobs, sample) for jobs in (1, 4) for sample in range(6)]
        if sorted((r["jobs"], r["sample"]) for r in records) != expected:
            raise ValueError(f"{case}: expected samples 0..5 for jobs 1 and 4")
        data = report["samples"][case] = {}
        for record in sorted(records, key=lambda r: r["sample"]):
            counts = set("tables rows width jobs sample iteration input_bytes artifacts artifact_bytes "
                         "peak_rss_bytes stderr_bytes report_bytes".split())
            fields = counts | set("case binary_sha256 artifacts_sha256 platform seconds trace "
                                  "input_blocks output_blocks".split())
            if case == "heavy":
                fields.add("heavy_rules")
            if (set(record) != fields or record["case"] != case
                    or any(type(record[k]) is not int or record[k] < 0 for k in counts)
                    or not isinstance(record["platform"], str) or not record["platform"].strip()
                    or type(record["seconds"]) not in (float, int)
                    or any(v is not None and (type(v) is not int or v < 0)
                           for v in (record["input_blocks"], record["output_blocks"]))
                    or not record["input_bytes"] or not record["artifact_bytes"]
                    or record["artifacts"] != (3 * record["tables"] + 2 if case == "multi" else record["tables"])
                    or record["iteration"] != 0
                    or (record["tables"], record["rows"], record["width"]) != CASES[case]
                    or (case == "heavy" and record["heavy_rules"] != "all")):
                raise ValueError(f"{case}: unexpected workload or measurement mode")
            for field in ("binary_sha256", "artifacts_sha256"):
                if not isinstance(record[field], str) or not re.fullmatch("[a-f0-9]{64}", record[field]):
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
            stages = {}
            for stage in validate_trace(record["trace"])["stages"]:
                if stage.get("status") != "succeeded":
                    raise ValueError(f"{case}: unsuccessful stage")
                if stage["name"] in STAGES:
                    stages[stage["name"]] = trace_us(stage) / 1000
            if not set(STAGES) <= stages.keys():
                raise ValueError(f"{case}: missing successful stages")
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
