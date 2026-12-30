# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Render the guard's paired results without changing its verdict."""
import json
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


def previous(report, output, history):
    if history is None:
        return []
    runs = []
    for path in sorted(history.glob("*/report.json"), key=lambda p: p.stat().st_mtime, reverse=True):
        if path.parent.resolve() == output.resolve():
            continue
        data = json.loads(path.read_text())
        if (data.get("environment") == report["environment"] and
                data["cli_sha256"]["baseline"] == report["cli_sha256"]["baseline"]):
            runs.append({m[0]: m[4] for m in metrics(data)})
            if len(runs) == 5:
                break
    return runs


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
                    sync = stats["p90_sync_ms"] if stats["sync_samples"] == stats["samples"] else "—"
                    lines.append(f"| {prefix}{case}/{key.split('/')[0]} | {version} "
                                 f"| {stats['samples']} | {stats['journals']} | {stats['document_rewrites']} "
                                 f"| {stats['prepare_ms']} / {stats['p90_prepare_ms']} / "
                                 f"{stats['max_prepare_ms']} | {sync} "
                                 f"| {stats['cleanup_ms']} / {stats['max_cleanup_ms']} |")
    (output / "summary.md").write_text("\n".join(lines) + "\n")
