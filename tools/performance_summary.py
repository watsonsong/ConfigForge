# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Render the guard's paired results without changing its verdict."""
import json
import math
from statistics import median


def metrics(run):
    for key, pair in run["cpu"].items():
        yield key, "ns", median(r["before_ns"] for r in pair), median(
            r["after_ns"] for r in pair), median(r["ratio"] for r in pair), False
    for case, series in run["cli"].items():
        for key, result in series.items():
            unit, scale = ("ms", 1000) if key.endswith("/seconds") else ("MiB", 2**-20)
            yield (f"{case}/{key}", unit, result["before"] * scale, result["after"] * scale,
                   result["ratio"], result["noisy"])


def comparable(report, output, history):
    if history is None:
        return
    for path in sorted(history.glob("*/report.json"), key=lambda p: p.stat().st_mtime, reverse=True):
        if path.parent.resolve() == output.resolve():
            continue
        data = json.loads(path.read_text())
        if data.get("environment") == report["environment"]:
            yield data


def previous(report, output, history):
    runs = []
    for data in comparable(report, output, history):
        if data["cli_sha256"]["baseline"] == report["cli_sha256"]["baseline"]:
            runs.append({m[0]: m[4] for m in metrics(data)})
            if len(runs) == 5:
                break
    return runs


def trend(report, output, history):
    """Compare two consecutive candidates against an independent older window."""
    runs = []
    for data in comparable(report, output, history):
        runs.append({m[0]: m[3] for m in metrics(data)})
        if len(runs) == 6:
            break
    if len(runs) < 4:
        return {}
    changes = {}
    for key, unit, _, current, _, _ in metrics(report):
        older = [r[key] for r in runs[1:] if key in r]
        if key not in runs[0] or len(older) < 3:
            continue
        last = runs[0][key]
        if not all(math.isfinite(x) and x > 0 for x in [current, last, *older]):
            continue
        ref = median(older)
        limit = 1.25 if "/p90/" in key else 1.10 if unit == "ns" or key.startswith("game/") else 1.20
        changes[key] = dict(reference=ref, unit=unit, samples=len(older),
                            previous=last, current=current, ratio=current / ref,
                            sustained=min(last, current) > limit * ref)
    return changes


def write_summary(report, output, history):
    runs = previous(report, output, history)
    env = report["environment"]
    hashes = report["cli_sha256"]
    lines = ["## Performance comparison", "",
             f"{env['system']} {env['arch']} · {env['cores']} cores · {env['rustc']}",
             f"CLI SHA-256 `{hashes['baseline']}` → `{hashes['candidate']}`", ""]
    for name, label in (("cpu_regressions", "Confirmed CPU regressions"),
                        ("cli_warnings", "Repeated CLI warnings"),
                        ("unconfirmed", "Unconfirmed alerts")):
        lines.append(f"- {label}  " + (", ".join(report[name]) or "None"))
    lines.extend(["", "Positive changes are slower or larger. CPU changes average both orders.",
                  f"History uses the median change from {len(runs)} matching runs.",
                  "A * marks a CLI maximum above 3× its median.", "",
                  "| Sample | Unit | Before | After | Change | History |",
                  "|---|---|---:|---:|---:|---:|"])
    for prefix, run in (("", report), ("Recheck ", report["recheck"])):
        for key, unit, a, b, ratio, noisy in metrics(run):
            values = [r[key] for r in runs if key in r]
            past = f"{median(values) - 1:+.1%}" if values else "—"
            flag = " *" if noisy else ""
            lines.append(f"| {prefix}{key}{flag} | {unit} | {a:.2f} | {b:.2f} "
                         f"| {ratio - 1:+.1%} | {past} |")
    lines.extend(["", "### Publication", "",
                  "Times are in ms. Preparation shows median / P90 / maximum, cleanup median / maximum.",
                  "Preparation includes cloning, writes, sync and verification. Sync P90 requires separate timings in all samples.", "",
                  "| Case | Version | Samples | Journals | Index rewrites | Preparation | Sync P90 | Cleanup |",
                  "|---|---|---:|---:|---:|---:|---:|---:|"])
    for prefix, run in (("", report), ("Recheck ", report["recheck"])):
        for case, series in run["cli"].items():
            for key, sample in series.items():
                for version, stats in sample.get("publication", {}).items():
                    stats = {k: round(v, 4) if isinstance(v, float) else v for k, v in stats.items()}
                    sync = stats["p90_sync_ms"] if stats["sync_samples"] == stats["samples"] else "—"
                    lines.append(f"| {prefix}{case}/{key.split('/')[0]} | {version} "
                                 f"| {stats['samples']} | {stats['journals']} | {stats['document_rewrites']} "
                                 f"| {stats['prepare_ms']} / {stats['p90_prepare_ms']} / "
                                 f"{stats['max_prepare_ms']} | {sync} "
                                 f"| {stats['cleanup_ms']} / {stats['max_cleanup_ms']} |")
    lines.extend(["", "### Stage timings", "",
                  "Median / P90 in µs. A dash means the stage was absent. "
                  "Legacy ms traces retain their original precision. Load shared includes Read rows. Finish includes publication steps. Diff includes Inputs, Inspect and Records.", "",
                  "| Case | Version | µs traces | Load shared | Read rows | Open | Diff | Inputs | Inspect | Records | Preflight | Journal | Hints | Release | Finish |",
                  "|---|---|" + "---:|" * 13])
    for prefix, run in (("", report), ("Recheck ", report["recheck"])):
        for case, series in run["cli"].items():
            for key, sample in series.items():
                for version, stats in sample.get("publication", {}).items():
                    def cell(name):
                        step = stats.get("stages_us", {}).get(name)
                        if not step:
                            return "—"
                        return f"{step['median']:g} / {step['p90']}"
                    values = " | ".join(cell(name) for name in (
                        "load_shared_sources", "read_shared_rows", "open_publication", "publication_diff",
                        "publication_inputs", "publication_inspect", "publication_records", "publication_preflight",
                        "publication_journal", "publication_hints", "publication_release", "finish_artifacts"))
                    lines.append(f"| {prefix}{case}/{key.split('/')[0]} | {version} "
                                 f"| {stats.get('microsecond_traces', 0)}/{stats['samples']} | {values} |")
    changes = trend(report, output, history)
    lines.extend(["", "### Candidate history", "",
                  "Absolute values across baselines on matching environments. "
                  "Two consecutive increases above the threshold are flagged for review.", ""])
    if not changes:
        lines.append("Waiting for four comparable prior runs.")
    else:
        lines.extend(["| Sample | Unit | Older median (n) | Previous | Current | Change | Sustained |",
                      "|---|---|---:|---:|---:|---:|---|"])
        for key, row in changes.items():
            lines.append(f"| {key} | {row['unit']} | {row['reference']:.2f} ({row['samples']}) "
                         f"| {row['previous']:.2f} | {row['current']:.2f} "
                         f"| {row['ratio'] - 1:+.1%} | {'Yes' if row['sustained'] else 'No'} |")
    (output / "trend.json").write_text(json.dumps(changes, indent=2, allow_nan=False) + "\n")
    (output / "summary.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return [key for key, row in changes.items() if row["sustained"]]
