"""Shared, short-lived index of local Git checkouts (including linked worktrees)."""

import argparse
import fcntl
import json
import os
import subprocess as sp
import tempfile
import time
from pathlib import Path

HOME = Path.home()
CODE = HOME / "code"
CACHE = Path(os.getenv("XDG_CACHE_HOME") or HOME / ".cache") / "project-index"


def discover():
    candidates = [HOME / ".dotfiles", HOME / "obsidian"]
    if CODE.is_dir():
        markers = sp.check_output(
            [
                "fd",
                "--hidden",
                "--no-ignore",
                "--prune",
                "--print0",
                "--threads",
                "2",
                r"^\.git$",
                str(CODE),
            ]
        )
        candidates.extend(
            sorted(Path(os.fsdecode(p)).parent for p in markers.split(b"\0") if p)
        )
    names = set()
    for path in candidates:
        if not (path / ".git").exists():
            continue
        check = sp.run(
            ["git", "-C", path, "rev-parse", "--show-toplevel"],
            check=False,
            stdout=sp.PIPE,
            stderr=sp.DEVNULL,
        )
        if check.returncode or os.fsdecode(check.stdout[:-1]) != str(path):
            continue
        relative = (
            str(path.relative_to(CODE)) if path.is_relative_to(CODE) else path.name
        )
        base = (
            relative.replace(".", "_")
            .replace(":", "_")
            .replace("\t", "_")
            .replace("\n", "_")
        )
        name = base
        suffix = 2
        while name in names:
            name = f"{base}-{suffix}"
            suffix += 1
        names.add(name)
        yield {"name": name, "path": str(path)}


def index(refresh):
    CACHE.mkdir(parents=True, exist_ok=True, mode=0o700)
    target = CACHE / "repos.json"
    with (CACHE / "lock").open("w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if (
            not refresh
            and target.exists()
            and 0 <= time.time() - target.stat().st_mtime < 30
        ):
            return target.read_text()
        data = json.dumps(list(discover()), ensure_ascii=False)
        with tempfile.NamedTemporaryFile(dir=CACHE, mode="w", delete=False) as tmp:
            tmp.write(data)
        os.replace(tmp.name, target)
        return data


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--refresh", action="store_true")
    # Never inherit the caller's repository selection (e.g. inside Git hooks).
    for key in ("GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR"):
        os.environ.pop(key, None)
    print(index(parser.parse_args().refresh))
