# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Compare two checkouts on one host. Correctness is mandatory, timing is advisory by default."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tempfile

from performance_summary import read_record, validate_report
from benchmark import trace_us, criterion_sample, check_iteration, unique_object

ROOT = Path(__file__).resolve().parents[1]
SUITES = {
    "parsing": ("object_pair", "objects_16", "ints_64", "mixed"),
    "encoding": ("resolve", "resolve_varied", "resolve_distinct", "json", "bin", "messagepack", "sha256_1mib"),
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
    suffix = ".exe" if os.name == "nt" else ""
    artifacts = {}
    for line in subprocess.check_output(cmd, cwd=ROOT, text=True).splitlines():
        record = json.loads(line)
        if record["reason"] == "compiler-artifact" and record.get("executable"):
            name = record["target"]["name"]
            if name in SUITES:
                # A shared Cargo target can reuse executable names across builds.
                artifacts[name] = shutil.copy2(record["executable"], work / (name + suffix))
    if artifacts.keys() != SUITES.keys():
        raise ValueError("missing benchmark binary")
    # The two packages can have identical names, versions and feature flags.
    # Cargo can leave the last built top-level binary in a shared target even
    # when it reports a cache hit for the other checkout.
    target = cli_target(root)
    subprocess.run(["cargo", "build", "--locked", "--release", "--bin", "config-forge",
                    "--target-dir", target], cwd=root, check=True)
    cli = "config-forge" + suffix
    artifacts["cli"] = shutil.copy2(target / "release" / cli, work / cli)
    return artifacts


def compare_case(case, reverse):
    def mean(label):
        data = criterion_sample(case / label / "sample.json", modes=("Flat",))
        return statistics.mean(t / n for t, n in zip(data["times"], data["iters"]))

    a, b = mean("reference"), mean("new")
    interval = json.loads((case / "change" / "estimates.json").read_text(), object_pairs_hook=unique_object)["mean"]["confidence_interval"]
    lo, hi = interval["lower_bound"], interval["upper_bound"]
    if (interval["confidence_level"] != 0.95 or any(type(x) not in (int, float) for x in (lo, hi))
            or not -1 < lo <= hi < math.inf):
        raise ValueError("invalid confidence interval")
    if reverse:
        a, b = b, a
        lo, hi = 1 / (1 + hi) - 1, 1 / (1 + lo) - 1
    return dict(before_ns=a, after_ns=b, ratio=b / a, lower=lo, upper=hi)


def regression(pair):
    return len(pair) == 2 and all(r["ratio"] > 1.10 and r["lower"] > 0 for r in pair)


def cpu(before, after, output, selected=None):
    """Each pass gets its own reference directory, including filtered rechecks."""
    results = {}
    for reverse, order in enumerate(((before, after), (after, before))):
        dest = output / ("reverse" if reverse else "forward")
        env = dict(os.environ, CRITERION_HOME=str(dest))
        for binaries, mode in zip(order, ("--save-baseline", "--baseline")):
            for suite in SUITES:
                keys = [f"{suite}/{name}" for name in SUITES[suite]]
                if selected is not None:
                    keys = [key for key in keys if key in selected]
                if keys:
                    pattern = "^(" + "|".join(map(re.escape, keys)) + ")$"
                    subprocess.run([binaries[suite], "--bench", mode, "reference", pattern],
                                   check=True, env=env)
        for suite, cases in SUITES.items():
            for name in cases:
                key = f"{suite}/{name}"
                if selected is None or key in selected:
                    results.setdefault(key, []).append(compare_case(dest / key, reverse))
    return results


def p90(values):
    return sorted(values)[math.ceil(len(values) * 0.9) - 1]


def publication_stats(group, variant):
    rows = [r for r in group if r["variant"] == variant and r["sample"]]
    stages = [r["trace"]["stages"] for r in rows]

    def durations(*names):
        return [sum(trace_us(s) for s in trace if s.get("name") in names) / 1000
                for trace in stages]

    # Some paths include write, sync or clone in prepare. Add only siblings,
    # never the inclusive finish_artifacts parent.
    prep = durations("publication_clone", "publication_write", "publication_sync", "publication_prepare")
    cleanup = durations("publication_cleanup")
    sync = durations("publication_sync")
    # Missing steps are distinct from genuine sub-millisecond (or zero) work.
    steps = {}
    for name in ("load_shared_sources", "read_shared_rows", "open_publication", "publication_diff",
                 "publication_inputs", "publication_inspect", "publication_records", "publication_preflight",
                 "publication_journal", "publication_hints", "publication_release", "finish_artifacts"):
        values = [sum(trace_us(s) for s in trace if s.get("name") == name)
                  for trace in stages if any(s.get("name") == name for s in trace)]
        if values:
            steps[name] = dict(samples=len(values), median=statistics.median(values), p90=p90(values))
    return dict(samples=len(rows), stages_us=steps,
                p90_prepare_ms=p90(prep),
                sync_samples=sum(any(s.get("name") == "publication_sync" for s in t) for t in stages),
                p90_sync_ms=p90(sync), journals=sum(any(s.get("name") == "publication_journal" for s in t) for t in stages),
                document_rewrites=sum(r.get("document_rewrites", 0) for r in rows),
                prepare_ms=statistics.median(prep), max_prepare_ms=max(prep),
                cleanup_ms=statistics.median(cleanup), max_cleanup_ms=max(cleanup))


def cli_series(records, phases, hashes=None, *, game=False):
    if not records or any(not isinstance(r, dict) for r in records):
        raise ValueError("missing CLI records")
    if any(r.get("case") != records[0].get("case") for r in records):
        raise ValueError("mixed CLI cases")
    for r in records:
        check_iteration(r)
        if (not re.fullmatch("[a-f0-9]{64}", r.get("artifacts_sha256", ""))
                or any(type(r.get(k)) is not int or r[k] <= 0 for k in ("input_bytes", "artifacts", "artifact_bytes"))
                or type(r["seconds"]) not in (int, float) or type(r["peak_rss_bytes"]) is not int):
            raise ValueError("invalid CLI measurement")
    if hashes is not None and any(r.get("variant") not in hashes or r.get("binary_sha256") != hashes[r["variant"]]
                                  or type(r.get("jobs")) is not int or r["jobs"] != 4
                                  for r in records):
        raise ValueError("unexpected CLI identity or worker count")
    results = {}
    pairs = 10 if game else 5
    if len(records) != 2 * (pairs + 1) * len(phases):
        raise ValueError("unexpected number of CLI samples")
    if game:
        machine = records[0].get("machine")
        if (not isinstance(machine, dict)
                or not all(isinstance(machine.get(k), str) and machine[k].strip()
                           for k in ("system", "release", "arch", "timer"))
                or machine.get("memory") not in ("peak_rss", "peak_working_set")
                or type(machine.get("cores")) is not int or machine["cores"] <= 0
                or not re.fullmatch("[a-f0-9]{64}", machine.get("fixture_sha256", ""))
                or not re.fullmatch("[a-f0-9]{64}", records[0].get("input_sha256", ""))):
            raise ValueError("invalid GameConfig inputs or machine")
        if any(r.get("machine") != records[0].get("machine") or r["case"] != "game-config"
               or r["input_sha256"] != records[0]["input_sha256"]
               for r in records):
            raise ValueError("inconsistent GameConfig inputs")
        for r in records:
            stages = [s.get("name") for s in r["trace"]["stages"]]
            if stages.count("finish_artifacts") != 1:
                raise ValueError("incomplete GameConfig publication trace")
            if r["variant"] == "candidate" and stages.count("publication_journal") != int(r["phase"] != "rebuild"):
                raise ValueError("unexpected GameConfig publication transaction")
    for phase in phases:
        group = [r for r in records if r.get("phase") == phase]
        variants = ("baseline", "candidate")
        if [(r["sample"], r["variant"]) for r in group] != [
                (i, v) for i in range(pairs + 1) for v in (variants if i % 2 == 0 else variants[::-1])]:
            raise ValueError("unpaired CLI samples")
        fields = ("case", "input_bytes", "artifacts", "artifact_bytes", "artifacts_sha256")
        if group[0]["case"] == "game-config":
            fields += ("input_sha256",)
        for field in fields:
            if not group[0][field] or any(r[field] != group[0][field] for r in group):
                raise ValueError(f"inconsistent {field}")
        for r in group:
            if not r["trace"]["stages"] or any(s["status"] != "succeeded" for s in r["trace"]["stages"]):
                raise ValueError("failed build stage")
        if group[0]["case"] in ("docs", "game-config"):
            for r in group:
                if (r.get("cross_second") is not True or type(r.get("document_rewrites")) is not int
                        or not 0 <= r["document_rewrites"] <= 2):
                    raise ValueError("invalid cross-second documentation sample")
                if r["variant"] == "candidate" and r["document_rewrites"]:
                    raise ValueError("unexpected document rewrite")
        for field in ("seconds", "peak_rss_bytes"):
            if any(not math.isfinite(r[field]) or r[field] <= 0 for r in group):
                raise ValueError("invalid CLI measurement")
            old, new = ([r[field] for r in group if r["variant"] == v and r["sample"]]
                        for v in variants)
            a, b = statistics.median(old), statistics.median(new)
            slower = sum(y > x for x, y in zip(old, new))
            limit = 1.10 if game else 1.20
            results[f"{phase or 'full'}/{field}"] = dict(
                before=a, after=b, ratio=b / a, slower=slower,
                max_before=max(old), max_after=max(new), noisy=max(old) > 3*a or max(new) > 3*b,
                alert=b > limit * a and slower >= pairs * 0.8)
            if game and field == "seconds":
                x, y = p90(old), p90(new)
                results[f"{phase}/p90/seconds"] = dict(
                    before=x, after=y, ratio=y / x, slower=slower, noisy=False,
                    alert=y > 1.25 * x and slower >= 6)
        results[f"{phase or 'full'}/seconds"]["publication"] = {
            v: publication_stats(group, v) for v in variants
        }
    return results


def cli(before, after, output, hashes, selected=None, *, game_config=None):
    cases = (
        ("docs", ["benchmark_projects.py", "--docs", "--cross-second", "--stable-docs"],
         ("new", "rebuild")),
        ("catalog", ["benchmark_projects.py", "--targets", "split", "--catalog-update",
                     "--rows", "20000"], ("new", "rebuild", "updated")),
        ("secondary", ["benchmark_projects.py", "--targets", "split", "--secondary-update",
                       "--rows", "20000"], ("new", "rebuild", "updated")),
        ("deep", ["benchmark.py", "deep", "--output-format", "mixed"], (None,)),
        ("publication", ["benchmark.py", "publication", "--publication-updates", "32"],
         ("new", "unchanged", "updated")),
    )
    if game_config is not None:
        cases += (("game", ["benchmark_projects.py", "--game-config", game_config,
                            "--game-update", "--cross-second", "--stable-docs"],
                   ("new", "rebuild", "updated")),)
    results = {}
    for name, (script, *args), phases in cases:
        if selected is not None and name not in selected:
            continue
        log = output / (name + ".jsonl")
        game = name == "game"
        repeats = "11" if game else "6"
        with log.open("w") as stream:
            subprocess.run([sys.executable, ROOT / "tools" / script, *args, "--jobs", "4", "--repeat", repeats,
                            "--baseline-binary", before["cli"], "--binary", after["cli"]],
                           check=True, stdout=stream)
        results[name] = cli_series([json.loads(line, object_pairs_hook=unique_object) for line in log.read_text().splitlines()], phases, hashes, game=game)
    return results


def alerts(cpu_results, projects):
    return ([k for k, pair in cpu_results.items() if regression(pair)],
            [f"{case}/{key}" for case, metrics in projects.items()
             for key, sample in metrics.items() if sample["alert"]])


def compare(before, after, output, recheck, game_config=None):
    hashes = {name: hashlib.sha256(binary["cli"].read_bytes()).hexdigest()
              for name, binary in (("baseline", before), ("candidate", after))}
    timings = cpu(before, after, output)
    projects = cli(before, after, output, hashes, game_config=game_config)
    first_cpu, first_cli = alerts(timings, projects)
    # Never discard the initial pair or use a retry to hide a correctness error.
    cpu_keys = set(first_cpu) | set(recheck)
    noisy = sorted(case for case, metrics in projects.items()
                   if any(item.get("noisy") for item in metrics.values()))
    cli_cases = {key.split("/")[0] for key in first_cli} | set(noisy)
    retry = output / "recheck"
    retry.mkdir()
    checked_cpu = cpu(before, after, retry, cpu_keys) if cpu_keys else {}
    checked_cli = (cli(before, after, retry, hashes, cli_cases, game_config=game_config)
                   if cli_cases else {})
    second_cpu, second_cli = alerts(checked_cpu, checked_cli)
    failures = sorted(set(first_cpu) & set(second_cpu))
    warnings = sorted(set(first_cli) & set(second_cli))
    unstable = sorted((set(first_cpu) ^ set(second_cpu)) | (set(first_cli) ^ set(second_cli)))
    return dict(cpu=timings, cli=projects, cli_sha256=hashes,
                recheck=dict(cpu=checked_cpu, cli=checked_cli),
                initial_cpu=first_cpu, initial_cli=first_cli, noisy_projects=noisy,
                cpu_regressions=failures, cli_warnings=warnings, unconfirmed=unstable)


def environment():
    files = [Path(__file__), ROOT / "tools/benchmark.py", ROOT / "tools/benchmark_projects.py",
             ROOT / "tools/microbench/Cargo.toml", ROOT / "tools/microbench/Cargo.lock"]
    files.extend(ROOT / f"tools/microbench/benches/{suite}.rs" for suite in SUITES)
    fixture = hashlib.sha256()
    for path in files:
        fixture.update(hashlib.sha256(path.read_bytes()).digest())
    return dict(system=platform.system(), arch=platform.machine(), cores=os.cpu_count(),
                rustc=subprocess.check_output(["rustc", "-V"], text=True).strip(),
                fixture_sha256=fixture.hexdigest())


def game_identity(log):
    identities = set()
    for line in log.read_text(encoding="utf-8").splitlines():
        value = read_record(line).get("input_sha256")
        if not isinstance(value, str) or not re.fullmatch("[a-f0-9]{64}", value):
            raise ValueError("invalid GameConfig input identity")
        identities.add(value)
    if len(identities) != 1:
        raise ValueError("expected a single GameConfig input identity")
    return identities.pop()


def failed(report, strict, strict_game):
    return (strict and bool(report["cpu_regressions"])) or (
        strict_game and any(key.startswith("game/") for key in report["cli_warnings"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path, help="directory containing the baseline source")
    parser.add_argument("output", type=Path, help="new directory for raw samples and report")
    parser.add_argument("--strict", action="store_true", help="fail on a confirmed CPU regression")
    parser.add_argument("--strict-game", action="store_true",
                        help="fail on repeated GameConfig time, P90 or memory regressions")
    parser.add_argument("--game-config", type=Path, help="include a copied local GameConfig project")
    parser.add_argument("--history", type=Path, help="directory of previous run directories")
    parser.add_argument("--recheck", action="append", default=[],
                        choices=[f"{s}/{k}" for s, cases in SUITES.items() for k in cases],
                        help="also repeat this CPU case even without an alert")
    args = parser.parse_args()
    if args.strict_game and not args.game_config:
        parser.error("--strict-game requires --game-config")
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    base = args.baseline.resolve(strict=True)
    if base == ROOT:
        parser.error("baseline and candidate must be distinct directories")
    os.environ["CARGO_TARGET_DIR"] = str(Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve())
    with tempfile.TemporaryDirectory() as tmp:
        before, after = (build(root, Path(tmp) / label)
                         for root, label in ((base, "before"), (ROOT, "after")))
        report = compare(before, after, output, args.recheck, args.game_config)
    report["environment"] = environment()
    if args.game_config:
        # Bind history to the measured input bytes. No private
        # paths or project data need to be copied into the summary.
        report["environment"]["game_sha256"] = game_identity(output / "game.jsonl")
        retry = output / "recheck/game.jsonl"
        if retry.exists() and game_identity(retry) != report["environment"]["game_sha256"]:
            raise ValueError("GameConfig changed between passes")
    validate_report(report)
    (output / "report.json").write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
    from performance_summary import write_summary
    for key in write_summary(report, output, args.history):
        print(f"::warning::Sustained increase in {key}. Review trend.json.")
    for key, pair in report["cpu"].items():
        print(key, *(f"{r['ratio'] - 1:+.1%}" for r in pair))
    failures = report["cpu_regressions"]
    for key in report["unconfirmed"]:
        print(f"::notice::Inconsistent measurements in {key}. See both passes in report.json.")
    for key in failures + report["cli_warnings"]:
        print(f"::warning::Performance regression candidate in {key}. Review report.json.")
    return int(failed(report, args.strict, args.strict_game))


if __name__ == "__main__":
    sys.exit(main())
