"""Refresh public samples from the existing CLI and Criterion runners, without timing a docs build."""
import argparse
import json
import math
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


sys.path.insert(0, str(ROOT / "tools"))
from benchmark import unique_object, validate_trace


def excel(path, case):
    runs = [json.loads(line, object_pairs_hook=unique_object) for line in path.read_text(encoding="utf-8").splitlines()]
    fields = ("case", "jobs", "binary_sha256", "rows", "width", "input_bytes", "artifact_bytes", "artifacts_sha256")
    columns = set(fields) | set("sample variant phase iteration tables artifacts output_format "
                                "peak_rss_bytes seconds input_blocks output_blocks stderr_bytes "
                                "report_bytes trace".split())
    if not runs or any(not isinstance(r, dict) or set(r) != columns for r in runs):
        raise ValueError("empty or invalid export series")
    meta = {k: runs[0][k] for k in fields}
    expected = {(i, v, p) for i in range(6) for v in ("baseline", "candidate") for p in ("new", "rebuild")}
    if meta["case"] != case or meta["width"] != 10 or len(runs) != len(expected):
        raise ValueError(f"Wrong workbook or sample count in {path}")
    samples = []
    for r in runs:
        key = r["sample"], r["variant"], r["phase"]
        if (key not in expected or type(r["sample"]) is not int
                or type(r["iteration"]) is not int or r["iteration"] != int(r["phase"] == "rebuild")
                or type(r["artifacts"]) is not int
                or any(type(r[k]) is not int or r[k] < 0 for k in ("stderr_bytes", "report_bytes"))
                or any(v is not None and (type(v) is not int or v < 0)
                       for v in (r["input_blocks"], r["output_blocks"]))
                or any(type(r[k]) is not int or r[k] <= 0 for k in
                       ("jobs", "rows", "width", "input_bytes", "artifact_bytes", "peak_rss_bytes"))
                or any(not re.fullmatch("[0-9a-f]{64}", r[k]) for k in ("binary_sha256", "artifacts_sha256"))
                or type(r["seconds"]) not in (int, float) or not math.isfinite(r["seconds"]) or r["seconds"] <= 0):
            raise ValueError(f"Invalid workbook sample in {path}")
        expected.remove(key)
        validate_trace(r["trace"], r["jobs"], published=True, unchanged=r["phase"] == "rebuild")
        if (any(r[k] != value for k, value in meta.items()) or r["artifacts"] != 3
                or r["tables"] != 1 or r["output_format"] != "mixed" or type(r["tables"]) is not int):
            raise ValueError(f"Inconsistent export in {path}")
        samples.append([r["sample"], r["variant"], r["phase"], r["seconds"], r["peak_rss_bytes"]])
    return dict(meta, samples=samples)


# Keep aligned with the four tools/microbench/benches runners.
CRITERION_CASES = {
    "encoding/bin", "encoding/json", "encoding/messagepack", "encoding/resolve",
    "encoding/resolve_distinct", "encoding/resolve_varied", "encoding/sha256_1mib",
    "normalized/nested", "normalized/scalar",
    "parsing/ints_64", "parsing/mixed", "parsing/object_pair", "parsing/objects_16",
    "rules/combined", "rules/dense_fk", "rules/grouped_sum", "rules/shuffled_index", "rules/sparse_fk",
}


def criterion(directory):
    micro = {}
    for path in sorted((directory).glob("*/*/new/sample.json")):
        data = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_object)
        for field in ("times", "iters"):
            if (not isinstance(data[field], list) or len(data[field]) != 30
                    or not all(type(x) in (int, float) and math.isfinite(x) and x > 0
                               and (field != "iters" or int(x) == x) for x in data[field])):
                raise ValueError(f"Invalid Criterion samples in {path}")
        key = "/".join(path.parts[-4:-2])
        if key in micro:
            raise ValueError(f"Duplicate Criterion case: {key}")
        micro[key] = data
    if micro.keys() != CRITERION_CASES:
        raise ValueError(f"Criterion mismatch: missing={sorted(CRITERION_CASES - micro.keys())}, "
                         f"unknown={sorted(micro.keys() - CRITERION_CASES)}")
    return micro


def collect(args):
    if any(not isinstance(v, str) or not v.strip()
           for v in (args.revision, args.cpu, args.platform, args.paired)):
        raise ValueError("Missing public benchmark metadata")
    books = [excel(args.input / f"public-{case}.jsonl", case) for case in ("xlsx", "mixed-xlsx")]
    if len({(b["binary_sha256"], b["jobs"]) for b in books}) != 1:
        raise ValueError("Use the same CLI and job count")
    micro = criterion(args.input / "public-micro")
    return dict(revision=args.revision, cpu=args.cpu, platform=args.platform, paired=args.paired,
                columns=["sample", "variant", "phase", "seconds", "peak_rss_bytes"], books=books, criterion=micro)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, default=ROOT / "target")
    parser.add_argument("--revision", required=True)
    parser.add_argument("--cpu", required=True)
    parser.add_argument("--platform", required=True)
    parser.add_argument("--paired", required=True)
    result = collect(parser.parse_args())
    Path(__file__).with_name("benchmark.json").write_text(json.dumps(result, indent=2, allow_nan=False)+"\n", encoding="utf-8")
