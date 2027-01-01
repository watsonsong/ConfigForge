"""Reclaim only Cargo output in a locked, managed Unix agent job."""
from contextlib import ExitStack
import fcntl
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import time


TAG = b"Signature: 8a477f597d28d172789f06886806bc55"
UNIT = re.compile(r"build/[\w-]+/([0-9a-f]{16})/out")
SESSION = re.compile(r"incremental/\w+-[a-z0-9]{13}/s-[a-z0-9]+-[a-z0-9]+-[a-z0-9]+")
RUSTC = re.compile(r"(?:dep-graph|query-cache|work-products)\.bin|metadata\.rmeta|[a-z0-9]{20,32}\.(?:o|pre-lto\.bc)")
LIB = re.compile(r"lib([\w-]+)\.(?:rlib|rmeta|so|dylib|a)")
OBJECT = re.compile(r"([\w-]+)\.(?:[a-z0-9]{20,26}\.[a-z0-9]{7}|\w+\.[a-f0-9]{12,16}-cgu\.\d+)\.rcgu\.o")


def regular(path):
    try:
        return stat.S_ISREG(path.lstat().st_mode)
    except FileNotFoundError:
        return False


def opened():
    # Ignore the parent process's own marker descriptor, but not its children.
    lines = subprocess.check_output(["lsof", "-nP", "-Fpn"]).splitlines()
    own = False
    paths = set()
    for line in lines:
        if line.startswith(b"p"):
            own = line == b"p%d" % os.getpid()
        elif not own and line.startswith(b"n/"):
            paths.add(os.fsdecode(line[1:]))
    if not paths:
        raise ValueError("cannot verify open files")
    return paths


def busy(job, paths):
    prefix = str(job) + "/"
    return any(p == str(job) or p.startswith(prefix) for p in paths)


def profiles(job):
    for name, dirs, files in os.walk(job):
        path = Path(name)
        dirs[:] = [d for d in dirs if d not in (".git", "node_modules", ".agent-work")
                   and not (path / d).is_symlink() and not (path / d).is_mount()]
        if path.name not in ("debug", "release") or ".cargo-lock" not in files:
            continue
        # Cross-compilation outputs can be delivery inputs.
        if re.match(r"^(?:aarch64|x86_64|i[3-6]86|arm\w*|wasm\d+|riscv\w*)-", path.parent.name):
            dirs.clear()
            continue
        dirs.clear()
        tag = path.parent / "CACHEDIR.TAG"
        if (regular(tag) and tag.read_bytes().startswith(TAG)
                and ("build" in os.listdir(path) or (path / ".fingerprint").is_dir())):
            yield path


def tracked(root, profile):
    for parent in profile.parents:
        if os.path.lexists(parent / ".git"):
            if subprocess.check_output(["git", "-C", str(parent), "ls-files", "-z", "--",
                                        str(profile.relative_to(parent))]):
                return True
        if parent == root:
            return False
    raise ValueError("outside repository")


def candidates(base):
    for folder, dirs, files in os.walk(base):
        path = Path(folder)
        if ".git" in dirs or ".git" in files:
            raise ValueError(f"checkout inside profile: {path}")
        dirs[:] = [d for d in dirs if not (path / d).is_symlink() and not (path / d).is_mount()]
        rel = str(path.relative_to(base))
        if rel == ".":
            dirs[:] = [d for d in dirs if d in ("deps", "examples", "build", "incremental")]
        unit = UNIT.fullmatch(rel)
        session = SESSION.fullmatch(rel)
        if not session and not unit and rel not in (".", "deps", "examples"):
            continue
        names = set(files)
        for name in files:
            item = path / name
            if session:
                if RUSTC.fullmatch(name) and regular(item):
                    yield item
                continue
            lib = LIB.fullmatch(name)
            obj = OBJECT.fullmatch(name)
            if not lib and not obj and not re.fullmatch(r"[\w-]+", name):
                continue
            stem = (lib or obj)[1] if lib or obj else name
            if rel == "." and lib:
                stem = "lib" + stem
            if rel in ("deps", "examples") and not re.search("-[0-9a-f]{16}$", stem):
                continue
            if unit and not (path.parent / "fingerprint").is_dir():
                continue
            dep = path / (stem + ".d")
            if dep.name not in names or not regular(dep) or not regular(item):
                continue
            if not lib and not obj and not item.stat().st_mode & 0o111:
                continue
            # A .d may refer to another checkout. Never follow paths from it.
            expected = dep if obj else item
            if any(line.startswith(os.fsencode(expected) + b":") for line in dep.read_bytes().splitlines()):
                yield item


def clean_profile(root, job, base, apply, cutoff):
    with ExitStack() as locks:
        for name in (".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"):
            path = base / name
            if name != ".cargo-lock" and not os.path.lexists(path):
                continue
            if not regular(path) or path.stat().st_nlink != 1:
                raise ValueError(f"unsafe lock: {path}")
            stream = locks.enter_context(path.open("rb"))
            fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if tracked(root, base):
            raise ValueError(f"tracked output: {base}")
        items = [(path, path.lstat()) for path in candidates(base)]
        if not items:
            return
        if any(info.st_mtime > cutoff for _, info in items):
            print("recent", base, file=sys.stderr)
            return
        if apply:
            if busy(job, opened()):
                raise BlockingIOError("job in use")
            for path, info in items:
                if path.resolve() != path or not stat.S_ISREG(info.st_mode):
                    raise ValueError(f"changed path: {path}")
                fd = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
                try:
                    now = os.stat(path.name, dir_fd=fd, follow_symlinks=False)
                    if not os.path.samestat(now, info) or now.st_mtime_ns != info.st_mtime_ns:
                        raise ValueError(f"changed file: {path}")
                    os.unlink(path.name, dir_fd=fd)
                finally:
                    os.close(fd)
        size = sum(s.st_blocks * 512 for _, s in items if s.st_nlink == 1)
        print("removed" if apply else "candidate", len(items), size, base, file=sys.stderr, flush=True)


def clean_job(root, job, apply, hours, paths=None):
    if busy(job, opened() if paths is None else paths):
        print("busy", job, file=sys.stderr)
        return
    cutoff = time.time() - hours * 3600
    for base in profiles(job):
        try:
            clean_profile(root, job, base, apply, cutoff)
        except (ValueError, OSError, subprocess.CalledProcessError) as error:
            print("skipped", base, error, file=sys.stderr)


def sweep_jobs(root, pool, marker, managed, args):
    if not os.path.lexists(pool):
        return
    if pool.is_symlink() or pool.is_mount() or not pool.is_dir():
        raise ValueError("unsafe job pool")
    paths = opened()
    for job in sorted(pool.iterdir()):
        if args.job and job.name not in args.job:
            continue
        if not managed(job):
            print("unmanaged", job, file=sys.stderr)
            continue
        try:
            with (job / marker).open("rb") as lock:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                if managed(job) and os.path.samestat(os.fstat(lock.fileno()), (job / marker).lstat()):
                    clean_job(root, job, args.apply, args.hours, paths)
        except BlockingIOError:
            print("busy", job, file=sys.stderr)
        except FileNotFoundError:
            print("changed", job, file=sys.stderr)
