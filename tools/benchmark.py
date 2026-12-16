# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Run deterministic CSV builds on macOS/Linux. Emit one JSON record per build."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import time

# Tables, rows per table, fields
CASES = {
    "small": (10, 100, 3),
    "regular": (10, 1000, 30),
    "text": (10, 1000, 12),
    "medium": (100, 1000, 3),
    "large": (200, 10000, 3),
    "wide": (1, 1000, 500),
    "million": (1, 1000000, 3),
    "heavy": (100, 1000, 3),
    "errors": (1, 10000, 3),
    "multi": (100, 1000, 3),
    "unchanged": (100, 1000, 3),
    "publication": (100, 1000, 3),
}


def generate(root, case, tables, rows, width):
    data = root / "data"
    data.mkdir()
    meta = ['[project]', 'name = "bench"', 'input = "data"',
            '[[targets]]', 'name = "bench"']
    formats = ["json"]
    if case == "multi":
        formats.extend(["bin", "messagepack", "rust", "typescript"])
    for fmt in formats:
        meta.extend(['[[targets.exports]]', f'type = "{fmt}"', f'output = "out/{fmt}"'])
    names = ["id", "bucket", "amount"] + [f"extra{i}" for i in range(width - 3)]
    header = (",".join(names) + "\n") * 2
    suffix = ",".join(["1"] * (width - 2))
    if case == "text":
        suffix = ",".join(f"field{n}-" + "配置文本" * 21 for n in range(width - 2))
    for i in range(tables):
        name = f"records_{i}"
        with (data / f"{name}.csv").open("w") as csv:
            csv.write(header)
            for row in range(rows):
                csv.write(f"{row + 1},{row % 10},{suffix}\n")
        meta.extend(['[[tables]]', f'name = "{name}"', f'source = "{name}.csv"'])
        if case == "heavy":
            meta.extend(['primary_index = "by_id"', '[[tables.indexes]]',
                         'name = "by_id"', 'fields = ["id"]', 'unique = true',
                         'primary = true', '[[tables.validators]]', 'kind = "sum"',
                         'field = "amount"', 'group_by = ["bucket"]', 'min = 1'])
        for field in names:
            kind = "string" if case == "text" and field not in ("id", "bucket") else "int"
            meta.extend(['[[tables.fields]]', f'name = "{field}"', f'type = "{kind}"'])
            if field == "id" and case == "heavy" and i:
                meta.append('foreign_key = { target_table = "records_0", target_index = "by_id" }')
            if field == "amount" and case == "errors":
                meta.extend(['[[tables.fields.validators]]', 'kind = "range"', 'max = 0'])
    (root / "ConfigForge.toml").write_text("\n".join(meta) + "\n")
    return sum(p.stat().st_size for p in root.rglob("*") if p.is_file())


def sample_rss(pid, interval_ms, samples):
    # Only query the benchmark child. Anchor samples to the trace write after build.
    stamp = time.time_ns()
    before = time.perf_counter()
    probe = subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True)
    after = time.perf_counter()
    if probe.stdout.strip().isdigit():
        samples.append((stamp + int((after - before) * 5e8), int(probe.stdout) * 1024))
    elif probe.stderr.strip():
        raise SystemExit(f"RSS sampling failed: {probe.stderr.decode().strip()}")
    time.sleep(max(0, interval_ms / 1000 - (after - before)))


def stage_samples(trace, samples, trace_written_ns):
    start = trace_written_ns - trace["total_duration_ms"] * 1_000_000
    samples = [((stamp - start) / 1e6, rss) for stamp, rss in samples]
    results = []
    for stage in trace["stages"]:
        begin = stage["started_at_ms"]
        end = begin + stage["duration_ms"]
        values = [rss for ms, rss in samples if begin <= ms < end]
        results.append(dict(stage=stage["name"], count=len(values),
                            max_rss_bytes=max(values, default=None)))
    return results


def measure(root, binary, case, rows, jobs, iteration, rss_ms):
    trace = root / f"trace{iteration}.json"
    report = root / "report.json"
    log = root / "stderr"
    cmd = [binary, "--project", "ConfigForge.toml", "--target", "bench", "--trace-tasks", trace]
    cmd.extend(["--serial"] if jobs == 1 else ["--jobs", str(jobs)])
    if case == "errors":
        cmd.extend(["--report", "json", "--report-output", report])
    with log.open("wb") as stderr:
        start = time.perf_counter()
        with subprocess.Popen(cmd, cwd=root, stdout=subprocess.DEVNULL, stderr=stderr) as child:
            samples = []
            flags = os.WNOHANG if rss_ms else 0
            while True:
                pid, status, usage = os.wait4(child.pid, flags)
                if pid:
                    break
                sample_rss(child.pid, rss_ms, samples)
            child.returncode = os.waitstatus_to_exitcode(status)
        seconds = time.perf_counter() - start
    artifacts = [p for p in (root / "out").rglob("*") if p.is_file()]
    if case == "errors":
        ok = (child.returncode > 0 and not artifacts and report.exists()
              and len(json.loads(report.read_bytes())["issues"]) == rows)
    else:
        ok = child.returncode == 0 and artifacts
    if not ok:
        with log.open() as stream:
            raise SystemExit(f"Unexpected {case} build (exit {child.returncode})\n{stream.read(1200)}")
    metrics = dict(seconds=seconds, peak_rss_bytes=usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024),
                input_blocks=usage.ru_inblock, output_blocks=usage.ru_oublock,
                artifacts=len(artifacts), artifact_bytes=sum(p.stat().st_size for p in artifacts),
                stderr_bytes=log.stat().st_size, report_bytes=report.stat().st_size if report.exists() else 0,
                trace=json.loads(trace.read_bytes()))
    if rss_ms:
        if not samples:
            raise SystemExit("No RSS samples, check ps permissions or use a longer workload")
        metrics["rss_interval_ms"] = rss_ms
        metrics["stage_rss"] = stage_samples(metrics["trace"], samples, trace.stat().st_mtime_ns)
    return metrics


def json_snapshot(root, tables):
    # Hash outside the CLI timer. Compare names and contents across paired runs.
    files = sorted((root / "out").rglob("*.json"))
    snapshot = {p.relative_to(root).as_posix(): (hashlib.sha256(p.read_bytes()).hexdigest(),
                                                p.stat().st_mtime_ns) for p in files}
    if len(snapshot) != tables:
        raise SystemExit("Unexpected JSON output count")
    return snapshot


def publication_digest(snapshot, phase, previous):
    if previous and snapshot.keys() != previous.keys():
        raise SystemExit("Unexpected publication output set")
    if phase == "unchanged" and snapshot != previous:
        raise SystemExit("Unchanged publication rewrote an artifact")
    if phase == "updated" and any(snapshot[k][0] == previous[k][0] for k in snapshot):
        raise SystemExit("Updated publication left a stale artifact")
    hashes = {name: value[0] for name, value in snapshot.items()}
    digest = hashlib.sha256(json.dumps(hashes, sort_keys=True).encode()).hexdigest()
    return digest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=CASES)
    parser.add_argument("--binary", type=Path, default=Path("target/release/config-forge"))
    parser.add_argument("--baseline-binary", type=Path,
                        help="Alternate this reference binary with --binary on identical inputs")
    parser.add_argument("--jobs", type=int, nargs="+", default=[1, 4])
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--smoke", action="store_true")
    parser.add_argument("--rss-ms", type=int, default=0,
                        help="Sample child RSS with ps at this interval (0 disables sampling)")
    args = parser.parse_args()
    if args.rss_ms < 0:
        parser.error("rss-ms must be nonnegative")
    if min(*args.jobs, args.repeat) < 1:
        parser.error("jobs and repeat must be positive")
    binaries = [args.binary.resolve()]
    if args.baseline_binary:
        binaries.insert(0, args.baseline_binary.resolve())
    digests = {path: hashlib.sha256(path.read_bytes()).hexdigest() for path in binaries}
    tables, rows, width = CASES[args.case]
    if args.smoke:
        tables, rows = min(2, tables), 20
    for sample in range(args.repeat):
        for jobs in args.jobs:
            reference = {}
            for binary in (binaries if sample % 2 == 0 else reversed(binaries)):
                with tempfile.TemporaryDirectory() as directory:
                    root = Path(directory).resolve()
                    size = generate(root, args.case, tables, rows, width)
                    iterations = {"unchanged": 2, "publication": 3}.get(args.case, 1)
                    previous = {}
                    for iteration in range(iterations):
                        if iteration == 2:
                            # Change one amount per table, keeping input byte counts stable.
                            for csv in (root / "data").glob("*.csv"):
                                csv.write_text(csv.read_text().replace("1,0,1\n", "1,0,2\n", 1))
                        metrics = measure(root, binary, args.case, rows, jobs, iteration, args.rss_ms)
                        if args.baseline_binary:
                            metrics["variant"] = "candidate" if binary == binaries[-1] else "baseline"
                        if args.case == "publication" or (
                            args.baseline_binary and args.case not in ("multi", "errors")
                        ):
                            snapshot = json_snapshot(root, tables)
                            if args.case == "publication":
                                phase = ("new", "unchanged", "updated")[iteration]
                                metrics["phase"] = phase
                                metrics["artifacts_sha256"] = publication_digest(snapshot, phase, previous)
                                previous = snapshot
                            hashes = {name: pair[0] for name, pair in snapshot.items()}
                            if hashes != reference.setdefault(iteration, hashes):
                                raise SystemExit("JSON outputs differ from the paired build")
                        print(json.dumps(dict(case=args.case, tables=tables, rows=rows, width=width,
                                              jobs=jobs, sample=sample, iteration=iteration,
                                              binary_sha256=digests[binary], platform=platform.platform(),
                                              input_bytes=size, **metrics)), flush=True)


if __name__ == "__main__":
    main()
