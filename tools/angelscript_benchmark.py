# SPDX-License-Identifier: Apache-2.0
"""Benchmark generated SDK AngelScript in fresh asrun processes on macOS or Linux."""
import argparse
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "tests/fixtures/angelscript"
COUNTS = {"unique": 100000, "composite": 100000, "miss": 100000, "group": 1000}


def prepare(work, cli):
    config = (FIXTURE / "ConfigForge.toml").read_text(encoding="utf-8")
    config = config.replace("[[tables.indexes]]", """[[tables.indexes]]
name = "by_price"
fields = ["price"]
[[tables.indexes]]
name = "by_price_id"
fields = ["price", "id"]
unique = true

[[tables.indexes]]""")
    (work / "ConfigForge.toml").write_text(config, encoding="utf-8")
    with (work / "items.csv").open("w", encoding="utf-8") as out:
        out.write("id,name,price\n")
        for i in range(1, 100001):
            out.write(f"{i},Item-{i},{i % 1000}\n")
    shutil.copyfile(FIXTURE / "Benchmark.as", work / "Benchmark.as")
    subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "client",
                    "--target", "sdk"], cwd=work, check=True, stdout=subprocess.DEVNULL)
    return (work / "Content/Probe/items.json").stat().st_size


def rss(pid):
    try:
        return int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(pid)],
                                           stderr=subprocess.DEVNULL)) / 1024
    except (OSError, subprocess.CalledProcessError, ValueError):
        return None


def measure(work, asrun):
    samples = {key: [] for key in COUNTS}
    with subprocess.Popen([asrun, "Benchmark.as"], cwd=work, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) as proc:
        try:
            def expect(label):
                line = proc.stdout.readline().strip()
                while " : INFO : " in line or " : WARN : " in line:
                    print(line, file=sys.stderr)
                    line = proc.stdout.readline().strip()
                if line != label:
                    raise RuntimeError(f"expected {label}, got {line!r}, status {proc.poll()}")

            def batch(label):
                start = time.perf_counter_ns()
                proc.stdin.write("\n")
                proc.stdin.flush()
                expect(label)
                return time.perf_counter_ns() - start

            expect("ready")
            before = rss(proc.pid)
            load_ms = batch("load") / 1e6
            loaded = rss(proc.pid)
            for n in range(11):
                for key, count in COUNTS.items():
                    elapsed = batch(key)
                    if n:
                        samples[key].append(elapsed / count / 1000)
            batch("PASS")
            _, status, usage = os.wait4(proc.pid, 0)
            proc.returncode = os.waitstatus_to_exitcode(status)
            if proc.returncode:
                raise RuntimeError(f"asrun exited {proc.returncode}")
        finally:
            if proc.poll() is None:
                proc.kill()
    peak = usage.ru_maxrss / (1024 ** 2 if sys.platform == "darwin" else 1024)
    return dict(load_ms=load_ms, before_mib=before, loaded_mib=loaded,
                peak_mib=peak, samples_us=samples)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, default=ROOT / "target/debug/config-forge")
    parser.add_argument("--asrun", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        size = prepare(work, args.cli.resolve())
        print(f"100000 rows, {size} bytes", flush=True)
        runs = []
        for _ in range(args.runs):
            result = measure(work, args.asrun.resolve())
            runs.append(result)
            print(json.dumps({k: v for k, v in result.items() if k != "samples_us"}), flush=True)
        for key in COUNTS:
            values = sorted(v for r in runs for v in r["samples_us"][key])
            print(f"{key} us/query: batch median {statistics.median(values):.3f}, "
                  f"p90 {values[math.ceil(len(values) * .9) - 1]:.3f}")


if __name__ == "__main__":
    main()
