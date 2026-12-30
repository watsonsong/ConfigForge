# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Compare two checkouts on one host. Correctness is mandatory, timing is advisory by default."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SUITES = {
    "parsing": ("object_pair", "objects_16", "ints_64", "mixed"),
    "encoding": ("resolve", "json", "bin", "messagepack", "sha256_1mib"),
}


def cli_target(root):
    key = hashlib.sha256(os.fsencode(root.resolve())).hexdigest()[:20]
    return Path(os.environ["CARGO_TARGET_DIR"]) / "performance-cli" / key


def build(root, work):
    """Compile the current fixture against each library with a shared bench lockfile."""
    harness = work / "microbench"
    template = ROOT / "tools/microbench"
    shutil.copytree(template / "benches", harness / "benches")
    shutil.copyfile(template / "Cargo.lock", harness / "Cargo.lock")
    manifest = (template / "Cargo.toml").read_text()
    if manifest.count('path = "../.."') != 1:
        raise ValueError("missing ConfigForge dependency")
    manifest = manifest.replace('path = "../.."', 'path = ' + json.dumps(str(root)))
    (harness / "Cargo.toml").write_text(manifest)
    cmd = ["cargo", "bench", "--manifest-path", harness / "Cargo.toml",
           "--locked", "--no-run", "--message-format=json-render-diagnostics"]
    for suite in SUITES:
        cmd.extend(["--bench", suite])
    artifacts = {}
    for line in subprocess.check_output(cmd, cwd=ROOT, text=True).splitlines():
        record = json.loads(line)
        if record["reason"] == "compiler-artifact" and record.get("executable"):
            name = record["target"]["name"]
            if name in SUITES:
                # A shared Cargo target can reuse executable names across builds.
                artifacts[name] = shutil.copy2(record["executable"], work / name)
    if artifacts.keys() != SUITES.keys():
        raise ValueError("missing benchmark binary")
    # The two packages can have identical names, versions and feature flags.
    # Cargo can leave the last built top-level binary in a shared target even
    # when it reports a cache hit for the other checkout.
    target = cli_target(root)
    subprocess.run(["cargo", "build", "--locked", "--release", "--bin", "config-forge",
                    "--target-dir", target], cwd=root, check=True)
    artifacts["cli"] = shutil.copy2(target / "release/config-forge", work / "config-forge")
    return artifacts


def compare_case(case, reverse):
    def load(label, filename):
        return json.loads((case / label / filename).read_text())

    def mean(label):
        data = load(label, "sample.json")
        if data["sampling_mode"] != "Flat" or any(len(data[k]) != 30 for k in ("times", "iters")):
            raise ValueError(f"incomplete Criterion samples in {case}")
        if not all(math.isfinite(n) and n > 0 for k in ("times", "iters") for n in data[k]):
            raise ValueError("invalid sample")
        return statistics.mean(t / n for t, n in zip(data["times"], data["iters"]))

    a, b = mean("reference"), mean("new")
    interval = load("change", "estimates.json")["mean"]["confidence_interval"]
    lo, hi = interval["lower_bound"], interval["upper_bound"]
    if interval["confidence_level"] != 0.95 or not -1 < lo <= hi < math.inf:
        raise ValueError("invalid confidence interval")
    if reverse:
        a, b = b, a
        lo, hi = 1 / (1 + hi) - 1, 1 / (1 + lo) - 1
    return dict(before_ns=a, after_ns=b, ratio=b / a, lower=lo, upper=hi)


def regression(pair):
    return len(pair) == 2 and all(r["ratio"] > 1.10 and r["lower"] > 0 for r in pair)


def cpu(before, after, output):
    results = {}
    for reverse, order in enumerate(((before, after), (after, before))):
        dest = output / ("reverse" if reverse else "forward")
        env = dict(os.environ, CRITERION_HOME=str(dest))
        for binaries, mode in zip(order, ("--save-baseline", "--baseline")):
            for suite in SUITES:
                subprocess.run([binaries[suite], "--bench", mode, "reference"], check=True, env=env)
        for suite, cases in SUITES.items():
            for name in cases:
                key = f"{suite}/{name}"
                results.setdefault(key, []).append(compare_case(dest / key, reverse))
    return results


def cli_series(records, phases):
    results = {}
    if len(records) != 12 * len(phases):
        raise ValueError("unexpected number of CLI samples")
    for phase in phases:
        group = [r for r in records if r.get("phase") == phase]
        variants = ("baseline", "candidate")
        if [(r["sample"], r["variant"]) for r in group] != [
                (i, v) for i in range(6) for v in (variants if i % 2 == 0 else variants[::-1])]:
            raise ValueError("unpaired CLI samples")
        for field in ("case", "input_bytes", "artifacts", "artifact_bytes", "artifacts_sha256"):
            if not group[0][field] or any(r[field] != group[0][field] for r in group):
                raise ValueError(f"inconsistent {field}")
        for r in group:
            if not r["trace"]["stages"] or any(s["status"] != "succeeded" for s in r["trace"]["stages"]):
                raise ValueError("failed build stage")
        for field in ("seconds", "peak_rss_bytes"):
            if any(not math.isfinite(r[field]) or r[field] <= 0 for r in group):
                raise ValueError("invalid CLI measurement")
            a, b = (statistics.median(r[field] for r in group if r["variant"] == v and r["sample"])
                    for v in variants)
            wins = sum(y[field] > x[field] for x, y in zip(
                [r for r in group if r["variant"] == "baseline" and r["sample"]],
                [r for r in group if r["variant"] == "candidate" and r["sample"]]))
            results[f"{phase or 'full'}/{field}"] = dict(before=a, after=b, ratio=b / a,
                                                        alert=b > 1.2 * a and wins >= 4)
    return results


def cli(before, after, output):
    cases = (
        ("secondary", ["benchmark_projects.py", "--targets", "split", "--secondary-update",
                       "--rows", "20000"], ("new", "rebuild", "updated")),
        ("deep", ["benchmark.py", "deep", "--output-format", "mixed"], (None,)),
        ("publication", ["benchmark.py", "publication", "--publication-updates", "32"],
         ("new", "unchanged", "updated")),
    )
    results = {}
    for name, (script, *args), phases in cases:
        log = output / (name + ".jsonl")
        with log.open("w") as stream:
            subprocess.run([sys.executable, ROOT / "tools" / script, *args, "--jobs", "4", "--repeat", "6",
                            "--baseline-binary", before["cli"], "--binary", after["cli"]],
                           check=True, stdout=stream)
        results[name] = cli_series([json.loads(line) for line in log.read_text().splitlines()], phases)
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path, help="directory containing the baseline source")
    parser.add_argument("output", type=Path, help="new directory for raw samples and report")
    parser.add_argument("--strict", action="store_true", help="fail on a confirmed CPU regression")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    base = args.baseline.resolve(strict=True)
    if base == ROOT:
        parser.error("baseline and candidate must be distinct directories")
    os.environ["CARGO_TARGET_DIR"] = str(Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve())
    with tempfile.TemporaryDirectory() as tmp:
        before, after = (build(root, Path(tmp) / label)
                         for root, label in ((base, "before"), (ROOT, "after")))
        timings = cpu(before, after, output)
        projects = cli(before, after, output)
    failures = [key for key, pair in timings.items() if regression(pair)]
    warnings = [f"{case}/{key}" for case, metrics in projects.items()
                for key, sample in metrics.items() if sample["alert"]]
    report = dict(cpu=timings, cli=projects, cpu_regressions=failures, cli_warnings=warnings)
    (output / "report.json").write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
    for key, pair in timings.items():
        print(key, *(f"{r['ratio'] - 1:+.1%}" for r in pair))
    for key in failures + warnings:
        print(f"::warning::Performance regression candidate in {key}. Review report.json.")
    return int(args.strict and bool(failures))


if __name__ == "__main__":
    sys.exit(main())
