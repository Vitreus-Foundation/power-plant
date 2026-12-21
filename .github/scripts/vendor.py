#!/usr/bin/env python3
"""The vendored crates in vendor/. Run from the repository root:

    python3 .github/scripts/vendor.py check
    python3 .github/scripts/vendor.py sync <crate>

vendor/README.md describes the layout and how to write a patch.
"""
import argparse
import os
import re
import shutil
import subprocess
import tempfile
import tomllib
from contextlib import contextmanager
from pathlib import Path

from workflow import fail, git

VENDOR = Path("vendor")
PATCHES = VENDOR / "patches"
UPSTREAM = "upstream.toml"
FIELDS = {"repository", "commit", "path"}


def copies():
    """Return the names of the copies, failing unless each copy and its patch folder come in pairs."""
    if not VENDOR.is_dir():
        return []
    # Without the pairing, the patches of a removed copy would stay behind unnoticed.
    crates = {p.name for p in VENDOR.iterdir() if p.is_dir() and p != PATCHES}
    described = {p.name for p in PATCHES.iterdir() if p.is_dir()} if PATCHES.is_dir() else set()
    for name in sorted(crates - described):
        fail(f"{VENDOR / name} has no {PATCHES / name / UPSTREAM}")
    for name in sorted(described - crates):
        fail(f"{PATCHES / name} has no copy in {VENDOR / name}")
    return sorted(crates)


def upstream(name):
    """Return the repository, commit and path that vendor/patches/<name>/upstream.toml records."""
    file = PATCHES / name / UPSTREAM
    if not file.is_file():
        fail(f"{file} is missing")
    with open(file, "rb") as f:
        source = tomllib.load(f)
    if set(source) != FIELDS:
        fail(f"{file} must have exactly the keys {', '.join(sorted(FIELDS))}")
    # git fetches a commit by its full hash only.
    if not re.fullmatch(r"[0-9a-f]{40}", source["commit"]):
        fail(f"{file}: commit must be a full 40-character hash, not {source['commit']}")
    path = os.path.normpath(source["path"])
    if os.path.isabs(path) or path == "." or path.split("/")[0] == "..":
        fail(f"{file}: path must be a directory inside the repository, not {source['path']}")
    source["path"] = path
    return source


@contextmanager
def built(name):
    """Yield a temporary directory with the upstream crate of `name` and its patches applied."""
    source = upstream(name)
    with tempfile.TemporaryDirectory(prefix=f"vendor-{name}-") as work:
        repo = Path(work)
        git("init", "-q", work)
        git("-C", work, "remote", "add", "origin", source["repository"])
        # Only the crate's directory is checked out, and blob:none fetches the files of that
        # directory alone, not every file of the commit.
        git("-C", work, "sparse-checkout", "set", "--no-cone", f"/{source['path']}/")
        git("-C", work, "fetch", "-q", "--depth=1", "--filter=blob:none", "origin", source["commit"])
        git("-C", work, "checkout", "-q", "FETCH_HEAD")
        crate = repo / source["path"]
        if not crate.is_dir():
            fail(f"{source['repository']} has no directory {source['path']} at {source['commit']}")
        for patch in sorted((PATCHES / name).glob("*.patch")):
            # Paths in a patch start at the crate's directory. Inside a repository, git apply
            # takes them from the repository's root, so --directory puts them back.
            result = subprocess.run(
                ["git", "-C", work, "apply", f"--directory={source['path']}", str(patch.resolve())],
                capture_output=True,
                text=True,
            )
            if result.returncode != 0:
                fail(
                    f"{patch} doesn't apply: {result.stderr.strip()}. Write it again as in "
                    f"\"Change a patch\" of {VENDOR / 'README.md'}"
                )
        yield crate


def files(root):
    """Return what git records of each file under `root`: its content and executable bit, or the
    target of a symlink, by path relative to `root`."""
    found = {}
    for directory, subdirectories, names in os.walk(root):
        # os.walk lists a symlink to a directory among the directories and doesn't descend into it.
        links = [name for name in subdirectories if Path(directory, name).is_symlink()]
        for file in names + links:
            path = Path(directory, file)
            relative = path.relative_to(root).as_posix()
            if path.is_symlink():
                found[relative] = ("symlink", os.readlink(path))
            else:
                found[relative] = (path.read_bytes(), os.access(path, os.X_OK))
    return found


def check():
    """Fail unless every copy in vendor/ is its upstream directory with its patches applied."""
    for name in copies():
        with built(name) as crate:
            expected = files(crate)
        actual = files(VENDOR / name)
        differ = sorted(p for p in expected.keys() | actual.keys() if expected.get(p) != actual.get(p))
        if differ:
            fail(
                f"{VENDOR / name} differs from its upstream with the patches applied in "
                f"{', '.join(differ)}. Every change to a copy goes into a patch, see "
                f"{VENDOR / 'README.md'}, and `vendor.py sync {name}` rebuilds the copy"
            )
        patches = len(list((PATCHES / name).glob("*.patch")))
        print(f"{VENDOR / name} is its upstream with {patches} patch{'' if patches == 1 else 'es'} applied")


def sync(name):
    """Put the upstream crate of `name` with its patches applied into vendor/<name>. The copy
    stays as it is if a patch doesn't apply."""
    # The name becomes a directory that is deleted, so it must not reach outside vendor/.
    if Path(name).name != name or name in (".", "..", PATCHES.name):
        fail(f"{name} isn't the name of a copy")
    with built(name) as crate:
        target = VENDOR / name
        if target.exists():
            shutil.rmtree(target)
        shutil.copytree(crate, target, symlinks=True)
    print(f"{target} is its upstream with its patches applied")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="The vendored crates in vendor/.")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser(
        "check", help="fail unless every copy in vendor/ is its upstream directory with its patches applied"
    )
    commands.add_parser("sync", help="rebuild vendor/<crate> from its upstream and its patches").add_argument(
        "crate", help="the copy's directory in vendor/, which is the crate's package name"
    )
    args = parser.parse_args()
    if args.command == "check":
        check()
    else:
        sync(args.crate)
