"""Refresh public samples from the existing CLI and Criterion runners, without timing a docs build."""
import argparse
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def excel(path, case):
    runs = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    fields = ("case", "jobs", "binary_sha256", "rows", "width", "input_bytes", "artifact_bytes", "artifacts_sha256")
    meta = {k: runs[0][k] for k in fields}
    expected = {(i, v, p) for i in range(6) for v in ("baseline", "candidate") for p in ("new", "rebuild")}
    if meta["case"] != case or meta["width"] != 10 or len(runs) != len(expected):
        raise ValueError(f"Wrong workbook or sample count in {path}")
    samples = []
    for r in runs:
        expected.remove((r["sample"], r["variant"], r["phase"]))
        if (any(r[k] != value for k, value in meta.items()) or r["artifacts"] != 3
                or r["tables"] != 1 or r["output_format"] != "mixed" or not r["trace"]["stages"]
                or any(s["status"] != "succeeded" for s in r["trace"]["stages"])):
            raise ValueError(f"Inconsistent export in {path}")
        samples.append([r["sample"], r["variant"], r["phase"], r["seconds"], r["peak_rss_bytes"]])
    return dict(meta, samples=samples)


def collect(args):
    books = [excel(args.input / f"public-{case}.jsonl", case) for case in ("xlsx", "mixed-xlsx")]
    if len({(b["binary_sha256"], b["jobs"]) for b in books}) != 1:
        raise ValueError("Use the same CLI and job count")
    micro = {}
    for path in sorted((args.input / "public-micro").glob("*/*/new/sample.json")):
        data = json.loads(path.read_text(encoding="utf-8"))
        for field in ("times", "iters"):
            if len(data[field]) != 30 or not all(math.isfinite(x) and x > 0 for x in data[field]):
                raise ValueError(f"Invalid Criterion samples in {path}")
        micro["/".join(path.parts[-4:-2])] = data
    if {key.split("/")[0] for key in micro} != {"normalized", "rules", "encoding", "parsing"}:
        raise ValueError("Run all four benchmark suites in a fresh Criterion directory")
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
