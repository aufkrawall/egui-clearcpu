"""Report Cargo disk use. Only prune older incremental generations on explicit request."""

import argparse
import os
import re
import shutil
import stat
import time
from collections import Counter
from contextlib import ExitStack, contextmanager
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GIB = 2**30
GENERATION = re.compile(r"(\w+)-[a-z0-9]{13}(?:-main)?")
LOCKS = (".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock")


def linked(info):
    return stat.S_ISLNK(info.st_mode) or getattr(info, "st_file_attributes", 0) & 0x400


@contextmanager
def locked(profile):
    """Use Cargo's existing profile locks. Never create or truncate a lock."""
    with ExitStack() as stack:
        for name in LOCKS:
            path = profile / name
            if not path.exists() and name != ".cargo-lock":
                continue
            if linked(path.lstat()):
                raise OSError("linked Cargo lock")
            handle = stack.enter_context(path.open("r+b"))
            if os.name == "nt":
                import msvcrt

                msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl

                fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def inventory(root):
    sizes = Counter()
    newest = {}
    seen = set()
    versions = set()
    revisions = set()
    pending = [root]
    while pending:
        path = pending.pop()
        if linked(path.lstat()):
            raise OSError(f"refusing linked path {path}")
        with os.scandir(path) as entries:
            for entry in entries:
                if path == root and entry.name == "zig":
                    continue  # locally installed toolchain, not Cargo output
                p = Path(entry.path)
                info = p.lstat()
                if linked(info):
                    raise OSError(f"refusing linked path {p}")
                if stat.S_ISDIR(info.st_mode):
                    pending.append(p)
                    continue
                if not stat.S_ISREG(info.st_mode):
                    continue
                parts = p.relative_to(root).parts
                key = root / parts[0]
                if "incremental" in parts:
                    i = parts.index("incremental")
                    if (i and parts[i - 1] in ("debug", "release")
                            and i + 2 < len(parts) and GENERATION.fullmatch(parts[i + 1])):
                        key = root.joinpath(*parts[:i + 2])
                        newest[key] = max(newest.get(key, 0), info.st_mtime)
                if info.st_nlink > 1:
                    identity = (info.st_dev, info.st_ino)
                    if identity in seen:
                        continue
                    seen.add(identity)
                sizes[key] += info.st_size
                if p.suffix == ".d" and p.name.startswith(("tm_", "libtm_", "taskman", "egui-", "libegui-")):
                    data = p.read_bytes()
                    versions.update(re.findall(rb"(?m)^# env-dep:CARGO_PKG_VERSION=([\w.+-]+)", data))
                    revisions.update(re.findall(rb"egui-clearcpu-\w+[\\/]([a-f0-9]{7,40})[\\/]", data))
    return sizes, newest, versions, revisions


def candidates(sizes, newest, cutoff, budget):
    keep = set()
    total = sum(sizes.values())
    stale = []
    for path in sorted(newest, key=newest.get, reverse=True):
        group = (path.parent, GENERATION.fullmatch(path.name)[1])
        if group in keep and newest[path] < cutoff:
            stale.append(path)
        keep.add(group)
    for path in reversed(stale):
        if total <= budget:
            break
        total -= sizes[path]
        yield path


def prune(root, path, stamp):
    profile = path.parent.parent
    if (profile.name not in ("debug", "release") or path.parent.name != "incremental"
            or not GENERATION.fullmatch(path.name)
            or not path.is_relative_to(root) or path.resolve(strict=True) != path):
        raise OSError("unsafe cache path")
    with locked(profile):
        if path.resolve(strict=True) != path:
            raise OSError("cache path changed")
        for directory, dirs, files in os.walk(path, onerror=raise_error):
            for name in dirs + files:
                info = (Path(directory) / name).lstat()
                if linked(info) or (stat.S_ISREG(info.st_mode) and info.st_mtime > stamp):
                    raise OSError("cache changed since scan")
        shutil.rmtree(path)


def raise_error(error):
    raise error


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--days", type=int, default=14, help="minimum age in days")
    parser.add_argument("--budget-gib", type=int, default=0, help="stop at this target size")
    parser.add_argument("--apply", action="store_true", help="remove listed incremental generations")
    args = parser.parse_args()
    if args.days < 0 or args.budget_gib < 0:
        parser.error("age and budget must be nonnegative")
    root = ROOT / "target"
    if not root.exists():
        print("No target directory")
        return 0
    try:
        sizes, newest, versions, revisions = inventory(root)
    except OSError as error:
        print(f"Incomplete inventory, no cleanup: {error}")
        return 1
    groups = Counter()
    for path, size in sizes.items():
        groups[path.relative_to(root).parts[0]] += size
    for name, size in groups.most_common():
        if size >= 2**20:
            note = " (review benchmark cache)" if "bench" in name else ""
            print(f"{size/GIB:7.2f} GiB  {name}{note}")
    for label, values in [("Package versions", versions), ("egui revisions", revisions)]:
        print(label, ", ".join(sorted(v.decode() for v in values)) or "unknown")
    manifest = (ROOT / "Cargo.toml").read_bytes()
    lock = (ROOT / "Cargo.lock").read_bytes()
    current = re.search(rb'(?m)^version = "([^"]+)"', manifest)
    for version in sorted(versions):
        if current and version != current[1]:
            print("Other package version (review only)", version.decode())
    for revision in sorted(revisions):
        if b"#" + revision not in lock:
            print("Revision outside lockfile (review only)", revision.decode())
    print(f"Total (excluding zig) {sum(sizes.values())/GIB:.2f} GiB, incremental {sum(sizes[p] for p in newest)/GIB:.2f} GiB")
    cutoff = time.time() - args.days * 86400
    selected = 0
    failed = False
    for path in candidates(sizes, newest, cutoff, args.budget_gib * GIB):
        if os.name == "nt" and path.relative_to(root).parts[0].startswith("wsl-"):
            print("Review from WSL", path.relative_to(root))
            continue
        print("Pruning" if args.apply else "Would prune", path.relative_to(root))
        if args.apply:
            try:
                prune(root, path, newest[path])
            except OSError as error:
                print(f"Skipped or incomplete (busy or inaccessible): {error}")
                failed = True
                continue
        selected += sizes[path]
    print(f"{'Pruned' if args.apply else 'Dry run'}: {selected/GIB:.2f} GiB estimated")
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
