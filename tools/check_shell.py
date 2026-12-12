#!/usr/bin/env python3
"""Ratchet on shell scripts: no tracked shell file outside the allowlist.

A tracked file counts as shell when its name ends in ``.sh`` or its first line
is a ``sh``, ``bash``, ``dash``, ``ksh`` or ``zsh`` shebang. Every such file must
be listed in ``tools/shell-allowlist.txt`` (one path per line, ``#`` comments),
and every listed path must still be a tracked shell file, so the list only
shrinks as scripts are ported or retired. With ``--base REF`` the list may also
not gain entries relative to REF's copy (no check when REF has no list yet).

Exit status: 0 clean, 1 findings, 2 git or usage error. Copied from the
ai-markers repository (tools/check_shell.py); edit it there.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

ALLOWLIST = "tools/shell-allowlist.txt"
SHEBANG = re.compile(rb"^#!\s*(?:\S*/)?(?:env\s+(?:-\S+\s+)*)?(?:sh|bash|dash|ksh|zsh)\b")


def git(root: Path, *args: str) -> bytes:
    """Run git in ``root`` and return stdout; raise on failure.

    ``root`` is marked safe for this read-only call, so a checkout owned by
    another user (a CI container) can still be listed.
    """
    safe = f"safe.directory={root.resolve()}"
    return subprocess.run(["git", "-c", safe, *args], cwd=root, capture_output=True, check=True).stdout


def is_shell(path: Path) -> bool:
    """True for a ``.sh`` name or a shell shebang on the first line."""
    if path.name.endswith(".sh"):
        return True
    try:
        with path.open("rb") as handle:
            return bool(SHEBANG.match(handle.readline(256)))
    except OSError:
        return False


def parse_allowlist(text: str) -> list[str]:
    """Paths from an allowlist: blank lines and ``#`` comments dropped."""
    entries = []
    for line in text.splitlines():
        line = line.split("#", 1)[0].strip()
        if line:
            entries.append(line)
    return entries


def tracked_shell(root: Path) -> set[str]:
    """Tracked paths that are shell scripts (symlinks skipped)."""
    names = git(root, "ls-files", "-z").decode("utf-8", "surrogateescape").split("\0")
    found = set()
    for name in filter(None, names):
        path = root / name
        if not path.is_symlink() and path.is_file() and is_shell(path):
            found.add(name)
    return found


def findings(root: Path, base: str | None) -> list[str]:
    """Every problem: unlisted shell, stale entries, and growth against ``base``."""
    listed_path = root / ALLOWLIST
    listed = parse_allowlist(listed_path.read_text(encoding="utf-8")) if listed_path.exists() else []
    shell = tracked_shell(root)
    problems = [f"{name}: shell script not in {ALLOWLIST}; port it (no new shell)"
                for name in sorted(shell - set(listed))]
    problems += [f"{ALLOWLIST}: {name} is no longer a tracked shell script; remove the entry"
                 for name in sorted(set(listed) - shell)]
    if base:
        try:
            before = set(parse_allowlist(git(root, "show", f"{base}:{ALLOWLIST}").decode()))
        except subprocess.CalledProcessError:
            before = None  # the ratchet starts at this change
        if before is not None:
            problems += [f"{ALLOWLIST}: {name} was added; the list only shrinks"
                         for name in sorted(set(listed) - before)]
    return problems


def main(argv: list[str] | None = None) -> int:
    """Print findings and return the exit status."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--root", type=Path, default=Path("."), help="repository root (default: .)")
    parser.add_argument("--base", help="fail if the allowlist gained entries since this ref")
    args = parser.parse_args(argv)
    try:
        root = Path(git(args.root, "rev-parse", "--show-toplevel").decode().strip())
        problems = findings(root, args.base)
    except subprocess.CalledProcessError as error:
        print(f"check_shell: {error}: {error.stderr.decode(errors='replace').strip()}", file=sys.stderr)
        return 2
    except OSError as error:
        print(f"check_shell: {error}", file=sys.stderr)
        return 2
    for problem in problems:
        print(problem, file=sys.stderr)
    if problems:
        return 1
    print("check_shell: no shell outside the allowlist.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
