# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Manage disposable local agent jobs on macOS/Linux (Python 3.9+)."""
import argparse
import fcntl
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
POOL = ROOT / ".agent-work"
MARK = ".agent-work-v1"
WEEK = 7 * 86400


def directory(path):
    try:
        return stat.S_ISDIR(path.lstat().st_mode) and not path.is_mount()
    except FileNotFoundError:
        return False


def managed(path):
    marker = path / MARK
    try:
        return (len(path.name) == 32 and uuid.UUID(hex=path.name).hex == path.name
                and directory(path) and stat.S_ISREG(marker.lstat().st_mode)
                and marker.read_bytes() == os.fsencode(path))
    except (ValueError, FileNotFoundError, NotADirectoryError):
        return False


def inspect_tree(path):
    size = 0
    newest = 0
    pending = [path]
    while pending:
        item = pending.pop()
        info = item.lstat()
        newest = max(newest, info.st_mtime)
        size += info.st_blocks * 512
        if stat.S_ISDIR(info.st_mode):
            if item.is_mount() or (item / ".git").exists():
                raise ValueError(f"protected mount or checkout: {item}")
            pending.extend(item.iterdir())
    return size, newest


def remove(path):
    if not shutil.rmtree.avoids_symlink_attacks:
        raise RuntimeError("fd-based rmtree required")
    if (ROOT / ".git").exists():
        tracked = subprocess.check_output(
            ["git", "-C", str(ROOT), "ls-files", "--", str(path.relative_to(ROOT))]
        )
        if tracked:
            raise ValueError(f"tracked files: {path}")
    shutil.rmtree(path)


def run(args):
    POOL.mkdir(mode=0o700, exist_ok=True)
    if not directory(POOL):
        raise ValueError(f"unsafe workspace: {POOL}")
    job = POOL / uuid.uuid4().hex
    job.mkdir(mode=0o700)
    with (job / MARK).open("xb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        lock.write(os.fsencode(job))
        lock.flush()
        env = dict(os.environ, AGENT_WORK=str(job), TMPDIR=str(job),
                   TEMP=str(job), TMP=str(job))
        if args.isolated:
            env["CARGO_TARGET_DIR"] = str(job / "target")
            if args.verify:
                # Nested tools can set their own --target-dir. Let Cargo follow it.
                env.pop("CARGO_BUILD_BUILD_DIR", None)
            else:
                env["CARGO_BUILD_BUILD_DIR"] = str(job / "target")
        print(f"job {job}", file=sys.stderr, flush=True)
        try:
            code = subprocess.call(args.command, env=env, pass_fds=(lock.fileno(),))
        finally:
            if not managed(job) or not os.path.samestat(os.fstat(lock.fileno()), (job / MARK).lstat()):
                raise ValueError(f"workspace marker changed: {job}")
            (job / MARK).touch()
            keep = args.keep
            if not keep:
                try:
                    inspect_tree(job)
                except ValueError as error:
                    print("retaining job:", error, file=sys.stderr)
                    keep = True
            if not keep:
                remove(job)
            elif not args.keep_builds:
                from agent_cache import clean_job
                try:
                    clean_job(ROOT, job, True, 0)
                except (OSError, ValueError, subprocess.CalledProcessError) as error:
                    print("cache cleanup skipped:", error, file=sys.stderr)
        return code if code >= 0 else 128 - code


def sweep(apply):
    if not directory(POOL):
        if POOL.is_symlink() or POOL.exists():
            raise ValueError(f"unsafe workspace: {POOL}")
        return
    for job in list(POOL.iterdir()):
        if not managed(job):
            print("unmanaged", job)
            continue
        try:
            with (job / MARK).open("rb") as lock:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                if not managed(job):
                    continue
                size, newest = inspect_tree(job)
                status = "recent"
                if newest <= time.time() - WEEK:
                    status = "eligible"
                    if apply:
                        remove(job)
                        status = "removed"
                print(status, size, job)
        except BlockingIOError:
            print("busy", job)
        except FileNotFoundError:
            print("changed", job)
        except ValueError as error:
            print("skipped", error)


def incremental(args):
    target = ROOT / "target"
    if not directory(target):
        raise ValueError(f"missing or unsafe Cargo target: {target}")
    for profile in ("debug", "release"):
        base = target / profile
        path = base / "incremental"
        if not directory(base) or not directory(path):
            continue
        if not directory(base / ".fingerprint"):
            raise ValueError(f"unrecognized profile: {base}")
        size, _ = inspect_tree(path)
        if args.apply:
            remove(path)
        print("removed" if args.apply else "candidate", size, path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action")
    jobs = sub.add_parser("run", help="discard job on command exit, including failure")
    jobs.add_argument("--verify", action="store_true",
                      help="isolate Cargo, preserve reports and reclaim build products on exit")
    jobs.add_argument("--keep-builds", action="store_true", help="also retain caches on exit")
    jobs.add_argument("--keep", action="store_true", help="retain for diagnosis")
    jobs.add_argument("--isolated", action="store_true", help="private Cargo output")
    jobs.add_argument("command", nargs=argparse.REMAINDER)
    caches = sub.add_parser("caches", help="only Cargo products in retained jobs")
    caches.add_argument("--hours", type=int, default=24)
    caches.add_argument("--job", action="append", help="limit to this job ID (repeatable)")
    caches.add_argument("--apply", action="store_true")
    caches.add_argument("--offline", action="store_true")
    clean = sub.add_parser("sweep", help="jobs untouched for seven days")
    clean.add_argument("--apply", action="store_true")
    cache = sub.add_parser("incremental", help="shared Cargo incremental cache only")
    cache.add_argument("--apply", action="store_true")
    cache.add_argument("--offline", action="store_true",
                       help="confirm all build tools and agents have stopped")
    args = parser.parse_args()
    if args.action == "caches":
        if args.hours < 1 or (args.apply and not args.offline):
            parser.error("minimum 1 hour; --apply requires --offline")
        from agent_cache import sweep_jobs
        return sweep_jobs(ROOT, POOL, MARK, managed, args)
    if args.action == "run":
        if args.verify:
            args.isolated = args.keep = True
        if args.keep_builds:
            args.keep = True
        if args.command[:1] == ["--"]:
            args.command.pop(0)
        if not args.command:
            parser.error("run requires a foreground command")
        return run(args)
    if args.action == "incremental":
        if args.apply and not args.offline:
            parser.error("stop builds and confirm with --offline")
        incremental(args)
    else:
        sweep(args.action == "sweep" and args.apply)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, RuntimeError) as exc:
        sys.exit(str(exc))
