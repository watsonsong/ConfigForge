# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Run deterministic CSV builds on macOS, Linux and Windows. Emit one JSON record per build."""
import argparse
import hashlib
import json
import math
import os
import re
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import time

# Tables, rows per table, leaf fields
CASES = {
    "small": (10, 100, 3),
    "regular": (10, 1000, 30),
    "text": (10, 1000, 12),
    "nested": (5, 2000, 12),
    "nested-large": (4, 25000, 12),
    "lists": (4, 25000, 25),
    "lists-single": (1, 50000, 25),
    "nested-single": (1, 50000, 12),
    "deep": (1, 50000, 13),
    "wide-large": (1, 5000, 500),
    "short-default": (5, 2000, 12),
    "long-default": (5, 2000, 12),
    "medium": (100, 1000, 3),
    "large": (200, 10000, 3),
    "ten-million": (100, 100000, 3),
    "wide": (1, 1000, 500),
    "million": (1, 1000000, 3),
    "three-million": (1, 3000000, 3),
    "heavy": (100, 1000, 3),
    "errors": (1, 10000, 3),
    "multi": (100, 1000, 3),
    "unchanged": (100, 1000, 3),
    "publication": (100, 1000, 3),
}


def data_formats(output_format):
    return ["json", "bin", "messagepack"] if output_format == "mixed" else [output_format or "json"]


def generate(root, case, tables, rows, width, rules="all", interleave=False, output_format=None):
    data = root / "data"
    data.mkdir()
    meta = ['[project]', 'name = "bench"', 'input = "data"',
            '[[targets]]', 'name = "bench"']
    formats = data_formats(output_format)
    if case == "multi":
        formats.extend(["bin", "messagepack", "rust", "typescript"])
    for fmt in formats:
        meta.extend(['[[targets.exports]]', f'type = "{fmt}"', f'output = "out/{fmt}"'])
    if case == "deep":
        generate_deep_input(data, meta, rows)
    elif case in ("nested", "nested-large", "nested-single", "lists", "lists-single", "short-default", "long-default"):
        generate_trace_inputs(data, meta, case, tables, rows, width)
    else:
        generate_scalar_inputs(data, meta, case, tables, rows, width, rules, interleave)
    (root / "ConfigForge.toml").write_text("\n".join(meta) + "\n")
    return sum(p.stat().st_size for p in root.rglob("*") if p.is_file())


def generate_deep_input(data, meta, rows):
    import csv

    meta.extend([
        '[[structs]]', 'name = "Bonus"',
        'fields = [{name = "id", type = "int"}, {name = "text", type = "string"}]',
        '[[structs]]', 'name = "Stats"',
        'fields = [{name = "base", type = "Bonus"}, {name = "extras", type = "Bonus[]"},'
        ' {name = "weights", type = "int[]"}]',
        '[[tables]]', 'name = "items"', 'sources = [{path = "items.csv"}]',
        'fields = [{name = "id", type = "int"}, {name = "stats", type = "Stats"}]',
    ])
    with (data / "items.csv").open("w", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerows([["id", "stats"]] * 2)
        bonuses = [dict(id=i, text=f"奖励 {i}") for i in range(3)]
        for row in range(1, rows + 1):
            stats = dict(base=dict(id=row, text=f"基础 {row}"), extras=bonuses, weights=[1, 2, 3, 4])
            writer.writerow([row, json.dumps(stats, ensure_ascii=False)])


def generate_trace_inputs(data, meta, case, tables, rows, width):
    """Exercise derived raw text and shared child paths without changing scalar cases."""
    import csv

    names = ["id"] + [f"attr{i}" for i in range(width - 1)]
    text = "道具示例_" + "x" * 40
    suffix = [""] * (width - 1)
    if case in ("nested", "nested-large", "nested-single"):
        meta.extend(['[[structs]]', 'name = "Stats"'])
        for field in names[1:]:
            meta.extend(['[[structs.fields]]', f'name = "{field}"', 'type = "string"'])
        suffix = [json.dumps(dict.fromkeys(names[1:], text), ensure_ascii=False)]
        names = ["id", "stats"]
    elif case in ("lists", "lists-single"):
        meta.extend(['[[structs]]', 'name = "Item"', '[[structs.fields]]', 'name = "id"',
                     'type = "int"', '[[structs.fields]]', 'name = "name"', 'type = "string"'])
        names = ["id", "values", "items"]
        suffix = [json.dumps(list(range(16))),
                  json.dumps([dict(id=i, name=text) for i in range(4)], ensure_ascii=False)]
    for i in range(tables):
        name = f"items{i}"
        meta.extend(['[[tables]]', f'name = "{name}"', f'sources = [{{ path = "{name}.csv" }}]'])
        for field in names:
            meta.extend(['[[tables.fields]]', f'name = "{field}"'])
            if field == "id":
                meta.append('type = "int"')
            elif case in ("nested", "nested-large", "nested-single"):
                meta.append('type = "Stats"')
            elif case in ("lists", "lists-single"):
                meta.append('type = "int[]"' if field == "values" else 'type = "Item[]"')
            elif case == "short-default":
                meta.extend(['type = "int"', 'default = 1'])
            else:
                meta.extend(['type = "string"', f'default = "{text}"'])
        with (data / f"{name}.csv").open("w", newline="") as stream:
            writer = csv.writer(stream)
            writer.writerow(names)
            writer.writerow(names)
            for row in range(rows):
                if case == "nested-single":
                    cells = [suffix[0].replace(text, f"{text}-{row}", 1)]
                elif case == "lists-single":
                    cells = [suffix[0].replace("[0,", f"[{row},", 1),
                             suffix[1].replace('"id": 0', f'"id": {row}', 1)]
                else:
                    cells = suffix
                writer.writerow([row + 1, *cells])


def generate_scalar_inputs(data, meta, case, tables, rows, width, rules, interleave):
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
                # Interleave low and high IDs without allocating a shuffled list.
                key = (rows - row // 2 if row % 2 else row // 2 + 1) if interleave else row + 1
                csv.write(f"{key},{row % 10},{suffix}\n")
        meta.extend(['[[tables]]', f'name = "{name}"', f'sources = [{{ path = "{name}.csv" }}]'])
        if case == "heavy":
            meta.extend(['primary_index = "by_id"', '[[tables.indexes]]',
                         'name = "by_id"', 'fields = ["id"]', 'unique = true',
                         'primary = true'])
            if rules in ("sum", "grouped", "all"):
                meta.extend(['[[tables.validators]]', 'kind = "sum"', 'field = "amount"', 'min = 1'])
                if rules != "sum":
                    meta.append('group_by = ["bucket"]')
        for field in names:
            kind = "string" if case == "text" and field not in ("id", "bucket") else "int"
            meta.extend(['[[tables.fields]]', f'name = "{field}"', f'type = "{kind}"'])
            if field == "id" and case == "heavy" and i and rules in ("fk", "all"):
                meta.append('foreign_key = { target_table = "records_0", target_index = "by_id" }')
            if field == "amount" and case == "errors":
                meta.extend(['[[tables.fields.validators]]', 'kind = "range"', 'max = 0'])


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


def trace_us(record, field="duration"):
    key = field + "_us"
    value = record.get(key)
    if type(value) is not int or value < 0:
        raise ValueError(f"expected nonnegative integer trace {key}")
    return value


def criterion_sample(path, modes=("Flat", "Linear")):
    data = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_object)
    if (not isinstance(data, dict) or set(data) != {"sampling_mode", "times", "iters"}
            or data["sampling_mode"] not in modes):
        raise ValueError(f"invalid Criterion metadata in {path}")
    for field in ("times", "iters"):
        values = data[field]
        if (not isinstance(values, list) or len(values) != 30
                or not all(type(x) in (int, float) and math.isfinite(x) and x > 0
                           and (field != "iters" or int(x) == x) for x in values)):
            raise ValueError(f"invalid Criterion samples in {path}")
    return data


def check_iteration(record):
    phase = record.get("phase")
    expected = {None: 0, "new": 0, "rebuild": 1, "unchanged": 1, "updated": 2}
    if (not isinstance(phase, (str, type(None))) or phase not in expected
            or type(record.get("iteration")) is not int or record["iteration"] != expected[phase]
            or type(record.get("sample")) is not int or record["sample"] < 0):
        raise ValueError("invalid sample or phase iteration")


def unique_object(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate JSON key")
    return obj


TRACE_FIELDS = {"target", "jobs", "serial", "total_duration_us", "stages"}
STAGE_FIELDS = {"name", "status", "started_at_us", "duration_us"}
BATCH = ("publication_write", "publication_sync", "publication_prepare")
BUILD_STAGES = tuple("""create_cpu_pool load_project normalize_target open_publication
    plan_dependencies build_execution_view prepare_build_inputs run_exporters
    prepare_export_branches normalize_data validate_data generate_data_artifacts
    collect_export_diagnostics publication_inputs publication_inspect publication_records
    publication_diff publication_preflight publication_journal""".split()) + BATCH + (
    "publication_apply", "publication_cleanup", "publication_hints", "publication_release", "finish_artifacts")


def validate_trace(trace, jobs=None, *, published=False, unchanged=False):
    if not isinstance(trace, dict) or not isinstance(trace.get("stages"), list) or not trace["stages"]:
        raise ValueError("missing trace stages")
    if (trace.keys() != TRACE_FIELDS or not isinstance(trace["target"], str) or not trace["target"].strip()
            or type(trace["jobs"]) is not int or not 1 <= trace["jobs"] <= 128
            or type(trace["serial"]) is not bool or (trace["serial"] and trace["jobs"] != 1)
            or (jobs is not None and (trace["jobs"] != jobs or trace["serial"] != (jobs == 1)))):
        raise ValueError("unexpected trace execution settings")
    total = trace_us(trace, "total_duration")
    seen = set()
    intervals = {}
    previous_end = 0
    publication_end = 0
    for stage in trace["stages"]:
        if not isinstance(stage, dict) or not total or trace_us(stage, "started_at") + trace_us(stage) > total:
            raise ValueError("invalid trace stage interval")
        name = stage.get("name")
        if (stage.keys() - {"detail"} != STAGE_FIELDS
                or ("detail" in stage and not isinstance(stage["detail"], str))
                or stage["status"] not in ("succeeded", "failed")
                or not isinstance(name, str) or not re.fullmatch("[a-z][a-z0-9_]*", name)
                or (name in seen and name not in BATCH)):
            raise ValueError("invalid or duplicate stage")
        start = trace_us(stage, "started_at")
        end = start + trace_us(stage)
        intervals[name] = start, end
        # Inclusive timers share their children's clock, not their position in the list.
        if name not in ("run_exporters", "publication_diff", "finish_artifacts"):
            if trace["serial"] and start < previous_end:
                raise ValueError("serial stages overlap or run backwards")
            previous_end = end
            if name.startswith("publication_"):
                if start < publication_end:
                    raise ValueError("publication stages overlap or run backwards")
                publication_end = end
        seen.add(name)
    if published:
        names = tuple(s["name"] for s in trace["stages"])
        count = names.count(BATCH[0])
        start = BUILD_STAGES.index(BATCH[0])
        expected = BUILD_STAGES[:start] + BATCH * count + BUILD_STAGES[start + len(BATCH):]
        if unchanged:
            # A rebuild with identical artifacts skips the write transaction.
            expected = expected[:expected.index("publication_preflight")] + expected[expected.index("publication_hints"):]
        if (trace["target"] != "bench" or (not unchanged and not count) or names != expected
                or any(s["status"] != "succeeded" for s in trace["stages"])):
            raise ValueError("incomplete benchmark trace")
        for parent, children in (
                ("run_exporters", BUILD_STAGES[8:12]),
                ("publication_diff", BUILD_STAGES[13:16]),
                ("finish_artifacts", expected[expected.index("publication_inputs"):-1])):
            start, end = intervals[parent]
            # Integer microseconds truncate the start and duration independently.
            if any(intervals[c][0] < start or intervals[c][1] > end + 1 for c in children):
                raise ValueError(f"stage outside {parent}")
    return trace


def read_trace(path, jobs=None):
    return validate_trace(json.loads(path.read_bytes(), object_pairs_hook=unique_object), jobs)


def stage_samples(trace, samples, trace_written_ns):
    start = trace_written_ns - trace_us(trace, "total_duration") * 1000
    samples = [(stamp - start, rss) for stamp, rss in samples]
    results = []
    for stage in trace["stages"]:
        begin = trace_us(stage, "started_at") * 1000
        end = begin + trace_us(stage) * 1000
        values = [rss for ns, rss in samples if begin <= ns < end]
        results.append(dict(stage=stage["name"], count=len(values),
                            max_rss_bytes=max(values, default=None)))
    return results


def windows_peak(handle):
    """Read the kernel high-water mark before Popen closes the process handle."""
    import ctypes as c
    from ctypes import wintypes as w

    class Counters(c.Structure):
        _fields_ = [("size", w.DWORD), ("faults", w.DWORD), ("peak", c.c_size_t),
                    ("remaining", c.c_size_t * 7)]

    query = c.WinDLL("kernel32", use_last_error=True).K32GetProcessMemoryInfo
    query.argtypes = [w.HANDLE, c.POINTER(Counters), w.DWORD]
    query.restype = w.BOOL
    counters = Counters()
    counters.size = c.sizeof(counters)
    if not query(int(handle), c.byref(counters), counters.size):
        raise c.WinError(c.get_last_error())
    return counters.peak


def wait_metrics(child, rss_ms, samples):
    if sys.platform == "win32":
        if rss_ms:
            raise ValueError("Windows supports peak working set only, use --rss-ms 0")
        child.wait()
        return windows_peak(child._handle), None, None
    flags = os.WNOHANG if rss_ms else 0
    while True:
        pid, status, usage = os.wait4(child.pid, flags)
        if pid:
            break
        sample_rss(child.pid, rss_ms, samples)
    child.returncode = os.waitstatus_to_exitcode(status)
    scale = 1 if sys.platform == "darwin" else 1024
    return usage.ru_maxrss * scale, usage.ru_inblock, usage.ru_oublock


DEFAULT_BINARY = Path("target/release/config-forge.exe" if sys.platform == "win32" else "target/release/config-forge")


def measure(root, binary, case, rows, jobs, iteration, rss_ms, dry_run=False, *, all_targets=False):
    trace = root / f"trace{iteration}.json"
    report = root / "report.json"
    log = root / "stderr"
    cmd = [binary, "--project", "ConfigForge.toml", "--trace-tasks", trace]
    cmd.extend(["--all-targets", "--isolate-inputs"] if all_targets else ["--target", "bench"])
    cmd.extend(["--serial"] if jobs == 1 else ["--jobs", str(jobs)])
    if dry_run:
        cmd.append("--dry-run")
    if case == "errors":
        cmd.extend(["--report", "json", "--report-output", report])
    with log.open("wb") as stderr:
        start = time.perf_counter()
        with subprocess.Popen(cmd, cwd=root, stdout=subprocess.DEVNULL, stderr=stderr) as child:
            samples = []
            peak, reads, writes = wait_metrics(child, rss_ms, samples)
        seconds = time.perf_counter() - start
    out = root / ("Out" if all_targets else "out")
    artifacts = [p for p in out.rglob("*") if p.is_file()]
    if case == "errors":
        ok = (child.returncode > 0 and not artifacts and report.exists()
              and len(json.loads(report.read_bytes())["issues"]) == rows)
    elif dry_run:
        ok = child.returncode == 0 and not artifacts
    else:
        ok = child.returncode == 0 and artifacts
    if not ok:
        with log.open() as stream:
            raise SystemExit(f"Unexpected {case} build (exit {child.returncode})\n{stream.read(1200)}")
    metrics = dict(seconds=seconds, peak_rss_bytes=peak,
                input_blocks=reads, output_blocks=writes,
                artifacts=len(artifacts), artifact_bytes=sum(p.stat().st_size for p in artifacts),
                stderr_bytes=log.stat().st_size, report_bytes=report.stat().st_size if report.exists() else 0,
                trace=read_trace(trace, jobs))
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


def publication_digest(snapshot, phase, previous, changed_tables):
    if previous and snapshot.keys() != previous.keys():
        raise SystemExit("Unexpected publication output set")
    if phase == "unchanged" and snapshot != previous:
        raise SystemExit("Unchanged publication rewrote an artifact")
    if phase == "updated":
        changed = {Path(k).stem for k in snapshot if snapshot[k][0] != previous[k][0]}
        if changed != changed_tables:
            raise SystemExit("Publication changed the wrong set of artifacts")
        if any(snapshot[k] != previous[k] for k in snapshot if Path(k).stem not in changed):
            raise SystemExit("Partial publication rewrote an unchanged artifact")
    return snapshot_digest(snapshot)


def snapshot_digest(snapshot):
    hashes = {name: value[0] for name, value in snapshot.items()}
    return hashlib.sha256(json.dumps(hashes, sort_keys=True).encode()).hexdigest()


def data_digest(root, tables, output_format):
    out = root / "out"
    hashes = {}
    for fmt in data_formats(output_format):
        suffix = "msgpack" if fmt == "messagepack" else fmt
        files = list((out / fmt).glob(f"*.{suffix}"))
        if len(files) != tables:
            raise SystemExit(f"Unexpected {fmt} output count")
        for path in files:
            hashes[path.relative_to(out).as_posix()] = hashlib.sha256(path.read_bytes()).hexdigest()
    if len(hashes) != sum(p.is_file() for p in out.rglob("*")):
        raise SystemExit("Unexpected extra output")
    return hashlib.sha256(json.dumps(hashes, sort_keys=True).encode()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=CASES)
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--baseline-binary", type=Path,
                        help="Alternate this reference binary with --binary on identical inputs")
    parser.add_argument("--jobs", type=int, nargs="+", default=[1, 4])
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--smoke", action="store_true")
    parser.add_argument("--output-format", choices=["json", "bin", "messagepack", "mixed"],
                        help="Select data formats and verify published outputs across samples and binaries")
    parser.add_argument("--verify-json", action="store_true",
                        help="Check JSON paths and contents across jobs and samples outside the CLI timer")
    parser.add_argument("--rss-ms", type=int, default=0,
                        help="Sample child RSS with ps at this interval (0 disables sampling)")
    parser.add_argument("--heavy-shape", type=int, nargs=2, metavar=("TABLES", "ROWS"),
                        help="Heavy only: override the table count and rows per table")
    parser.add_argument("--interleave-ids", action="store_true",
                        help="Heavy only: alternate low and high IDs in each table")
    parser.add_argument("--heavy-rules", choices=["index", "fk", "sum", "grouped", "all"],
                        help="Heavy only: keep indexes and select additional checks")
    parser.add_argument("--publication-updates", type=int, metavar="N",
                        help="Medium/Heavy/publication: run new, unchanged, then update N tables")
    parser.add_argument("--publication-start", type=int, default=0, metavar="INDEX",
                        help="First table to change, e.g. 1 to keep the Heavy FK parent unchanged")
    parser.add_argument("--rebuild", action="store_true", help="Repeat a data export and check content and timestamps")
    parser.add_argument("--dry-run", action="store_true",
                        help="Exercise validation and serialization without publishing")
    args = parser.parse_args()
    if args.rebuild and (not args.output_format or args.dry_run):
        parser.error("--rebuild requires --output-format and actual publication")
    if args.output_format and (args.verify_json or args.publication_updates is not None
                               or args.case in ("errors", "multi", "publication")):
        parser.error("--output-format requires an ordinary data build without --verify-json")
    if args.verify_json and (args.dry_run or args.case == "errors"):
        parser.error("--verify-json requires a build that publishes JSON")
    if args.dry_run and (args.publication_updates is not None or args.case == "unchanged"
                         or (not args.output_format and args.case not in ("medium", "heavy"))):
        parser.error("--dry-run requires medium, heavy or --output-format without updates or unchanged")
    if (args.heavy_rules or args.heavy_shape or args.interleave_ids) and args.case != "heavy":
        parser.error("heavy options require heavy")
    if args.heavy_shape and min(args.heavy_shape) < 1:
        parser.error("--heavy-shape requires positive counts")
    if args.rss_ms < 0:
        parser.error("rss-ms must be nonnegative")
    if min(*args.jobs, args.repeat) < 1:
        parser.error("jobs and repeat must be positive")
    binaries = [args.binary.resolve()]
    if args.baseline_binary:
        binaries.insert(0, args.baseline_binary.resolve())
    digests = {path: hashlib.sha256(path.read_bytes()).hexdigest() for path in binaries}
    tables, rows, width = CASES[args.case]
    if args.heavy_shape:
        tables, rows = args.heavy_shape
    if args.smoke:
        tables, rows = min(2, tables), 20
    updates = args.publication_updates
    if updates is not None:
        if args.case not in ("medium", "heavy", "publication") or not 1 <= updates <= tables:
            parser.error("--publication-updates requires medium, heavy or publication and 1..tables")
    elif args.case == "publication":
        updates = tables
    if args.publication_start and (
            not updates or args.publication_start < 0 or args.publication_start + updates > tables):
        parser.error("--publication-start requires a valid publication update range")
    verified = {}
    for sample in range(args.repeat):
        for jobs in args.jobs:
            reference = verified if args.verify_json or args.output_format else {}
            for binary in (binaries if sample % 2 == 0 else reversed(binaries)):
                with tempfile.TemporaryDirectory() as directory:
                    root = Path(directory).resolve()
                    size = generate(root, args.case, tables, rows, width, args.heavy_rules or "all",
                                    args.interleave_ids, args.output_format)
                    iterations = 3 if updates else (2 if args.case == "unchanged" or args.rebuild else 1)
                    changed_tables = set()
                    previous = {}
                    for iteration in range(iterations):
                        if iteration == 2:
                            for i in range(args.publication_start, args.publication_start + updates):
                                csv = root / "data" / f"records_{i}.csv"
                                changed_tables.add(csv.stem)
                                csv.write_text(csv.read_text().replace("1,0,1\n", "1,0,2\n", 1))
                        metrics = measure(root, binary, args.case, rows, jobs, iteration, args.rss_ms, args.dry_run)
                        if args.dry_run:
                            metrics["dry_run"] = True
                        if args.baseline_binary:
                            metrics["variant"] = "candidate" if binary == binaries[-1] else "baseline"
                        if args.case == "heavy":
                            metrics["heavy_rules"] = args.heavy_rules or "all"
                            if args.interleave_ids:
                                metrics["interleave_ids"] = True
                        if args.output_format:
                            metrics["output_format"] = args.output_format
                        if args.output_format and not args.dry_run:
                            digest = data_digest(root, tables, args.output_format)
                            metrics["artifacts_sha256"] = digest
                            if args.rebuild:
                                metrics["phase"] = "rebuild" if iteration else "new"
                                current = {p.relative_to(root).as_posix(): p.stat().st_mtime_ns
                                           for p in (root / "out").rglob("*") if p.is_file()}
                                if iteration and (previous != current or digest != reference[0]):
                                    raise SystemExit("Unchanged data outputs changed or were rewritten")
                                previous = current
                            if digest != reference.setdefault(iteration, digest):
                                raise SystemExit(f"Outputs differ at jobs={jobs}, sample={sample}, iteration={iteration}")
                        elif args.verify_json or updates or (
                            args.baseline_binary and not args.dry_run and args.case not in ("multi", "errors")
                        ):
                            snapshot = json_snapshot(root, tables)
                            if updates:
                                phase = ("new", "unchanged", "updated")[iteration]
                                metrics["phase"] = phase
                                metrics["publication_updates"] = updates
                                metrics["publication_start"] = args.publication_start
                                metrics["artifacts_sha256"] = publication_digest(
                                    snapshot, phase, previous, changed_tables)
                                previous = snapshot
                            elif args.verify_json:
                                metrics["artifacts_sha256"] = snapshot_digest(snapshot)
                            hashes = {name: pair[0] for name, pair in snapshot.items()}
                            if hashes != reference.setdefault(iteration, hashes):
                                raise SystemExit(
                                    f"JSON outputs differ at jobs={jobs}, sample={sample}, iteration={iteration}")
                        print(json.dumps(dict(case=args.case, tables=tables, rows=rows, width=width,
                                              jobs=jobs, sample=sample, iteration=iteration,
                                              binary_sha256=digests[binary], platform=platform.platform(),
                                              input_bytes=size, **metrics)), flush=True)


if __name__ == "__main__":
    main()
