#!/usr/bin/env python3
"""Run every Botty Shop check, in order, and print a summary.

    python3 tools/check.py                    # everything this machine can run
    python3 tools/check.py --fast             # skip the slow lifecycle suites
    python3 tools/check.py --only fitmap --full  # fit map over every Coachworks part
    python3 tools/check.py --only fmt,clippy  # named checks only
    python3 tools/check.py --skip book        # all but the named checks
    python3 tools/check.py --require-engines  # missing Godot or Blender fails
    python3 tools/check.py --require-tools    # missing cargo-deny, mdbook, ... fails
    python3 tools/check.py --list             # names, in run order

Suites that need Godot (GODOT_BIN or `godot` on PATH) or Blender (BLENDER_BIN
or `blender`) print `SKIP <suite>: <reason>` when the engine is missing.
supplier then runs against tools/stub_godot.py instead, which covers its
ledger steps but not the engine run. Checks that need another tool
(cargo-deny, mdbook, uv, Node.js, Chromium) skip the same way unless --require-tools
is set. The formal checks in tools/verify.py
are not run here; the `digests` check only confirms their receipts still
match the models and sources.
"""

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
PY = sys.executable

# Lifecycle suites in tests/ that need no engine, in run order. Slow ones
# (about half a minute or more each) are left out by --fast.
SUITES = [
    "workflow",
    "handles",
    "assemblies",
    "fit",
    "quality",
    "ledger",
    "provenance",
    "publication_race",
    "concurrency",
    "handoff",
    "coachworks",
    "fleet_wheels",
    "fitmap",
]
SLOW = {"fleet_wheels", "fitmap"}
GODOT = os.environ.get("GODOT_BIN", "godot")
BLENDER = os.environ.get("BLENDER_BIN", "blender")
REQUIRE_TOOLS = False


class Skip(Exception):
    pass


def run(*command, cwd=ROOT, env=None, capture=False):
    """Run one command; raise on failure. Output streams unless captured."""
    printable = " ".join(str(c) for c in command)
    print(f"$ {printable}", flush=True)
    result = subprocess.run(
        [str(c) for c in command],
        cwd=cwd,
        env=None if env is None else {**os.environ, **env},
        text=True,
        capture_output=capture,
    )
    if result.returncode:
        if capture:
            sys.stdout.write(result.stdout + result.stderr)
        raise RuntimeError(f"`{printable}` exited {result.returncode}")
    return result.stdout if capture else None


def need(tool, why):
    if not shutil.which(tool):
        if REQUIRE_TOOLS:
            raise RuntimeError(f"{tool} not found; {why}; --require-tools is set")
        raise Skip(f"{tool} not found; {why}")


def npm_ci(directory):
    need("npm", "install Node.js 22.12+")
    if not (directory / "node_modules").is_dir():
        run("npm", "ci", "--no-audit", "--no-fund", cwd=directory)


# Package contents: everything src/ embeds must ship in the crate.

EMBED = re.compile(r'include_(?:bytes|str)!\(\s*"([^"]+)"\s*\)')


def embedded(crate):
    """Paths, relative to the crate root, that the crate's sources embed."""
    found = set()
    for source in sorted((crate / "src").rglob("*.rs")):
        for target in EMBED.findall(source.read_text()):
            path = (source.parent / target).resolve()
            found.add(path.relative_to(crate.resolve()).as_posix())
    return found


def package_check(fast):
    listing = run(
        "cargo", "package", "--locked", "--workspace", "--no-verify", "--list",
        "--allow-dirty", capture=True,
    )
    # cargo lists the crates in workspace order, each file list starting
    # with .cargo_vcs_info.json, so split on that marker.
    crates = [ROOT / "crates" / "release", ROOT]
    lists, current = [], None
    for line in listing.splitlines():
        if line == ".cargo_vcs_info.json":
            current = set()
            lists.append(current)
        if current is not None:
            current.add(line)
    if len(lists) != len(crates):
        raise RuntimeError(f"expected {len(crates)} package lists, found {len(lists)}")
    missing = []
    for crate, files in zip(crates, lists):
        name = crate.relative_to(ROOT).as_posix() or "."
        embeds = embedded(crate)
        missing += [f"{name}: {path}" for path in sorted(embeds - files)]
        print(f"{name}: {len(files)} files packaged, {len(embeds)} embedded by src/")
    if missing:
        raise RuntimeError("embedded but not packaged (fix Cargo.toml include):\n  " + "\n  ".join(missing))
    if not fast:
        # Build both crates from their packaged sources.
        run("cargo", "package", "--locked", "--workspace", "--allow-dirty")


def advisories():
    """RustSec advisories, bans, licenses and sources, per deny.toml."""
    need("cargo-deny", "install cargo-deny 0.20 to check advisories and licenses")
    run("cargo", "deny", "--locked", "check")


def book():
    need("mdbook", "install mdbook 0.5.2 to build the book")
    run("mdbook", "build", "book")
    run(PY, "scripts/check-book-links.py")


def geometry():
    """Rebuild both geometry bundles and NOTICES.txt; they must match git."""
    need("node", "install Node.js 22.12+")
    need("git", "the bundle check compares with git")
    npm_ci(ROOT / "geometry")
    run("node", "build.mjs", cwd=ROOT / "geometry")
    run("git", "diff", "--exit-code", "--stat", "--", "geometry/")


def web():
    """Headless demo checks: the Khronos validator and the Rapier contact runs."""
    need("node", "install Node.js 22.12+")
    npm_ci(ROOT / "demos" / "web")
    run("node", "validate.mjs", cwd=ROOT / "demos" / "web")
    run("node", "contact-test.mjs", cwd=ROOT / "demos" / "web")


def engine(binary, name, required):
    if shutil.which(binary):
        return True
    if required:
        raise RuntimeError(f"{name} not found ({binary}); --require-engines is set")
    return False


def supplier(required):
    if engine(GODOT, "Godot", required):
        run(PY, "tests/supplier.py")
        return
    print(f"SKIP supplier engine run: Godot not found ({GODOT}); using tools/stub_godot.py")
    run(PY, "tests/supplier.py", env={"GODOT_BIN": str(ROOT / "tools" / "stub_godot.py")})
    return "stub Godot"


def engine_suite(suite, binary, name, variable, required):
    if not engine(binary, name, required):
        raise Skip(f"{name} not found ({binary}); set {variable} or use --require-engines")
    run(PY, f"tests/{suite}.py")


def chromium():
    """A Chromium for the headless playtests: $CHROMIUM, else one on PATH."""
    for candidate in (os.environ.get("CHROMIUM"), "chromium-browser", "chromium", "google-chrome"):
        if candidate and shutil.which(candidate):
            return shutil.which(candidate)
    return None


def showcase_changed():
    """In CI, whether this change touches demos/showcase/; outside CI, always True.

    SHOWCASE_BASE is the pull request's base commit or the push's before-sha
    (set in check.yml). Without a usable base the answer is True, so the full
    suite runs.
    """
    if os.environ.get("CI") != "true":
        return True
    base = os.environ.get("SHOWCASE_BASE", "")
    if not re.fullmatch(r"[0-9a-f]{40}", base) or set(base) == {"0"}:
        print("showcase: no base commit; running the full suite", flush=True)
        return True
    fetched = subprocess.run(["git", "fetch", "--quiet", "--depth=1", "origin", base], cwd=ROOT)
    diff = subprocess.run(["git", "diff", "--name-only", base, "HEAD", "--", "demos/showcase/"],
                          cwd=ROOT, text=True, capture_output=True)
    if fetched.returncode or diff.returncode:
        print(f"showcase: cannot diff against {base}; running the full suite", flush=True)
        return True
    return bool(diff.stdout.strip())


def showcase():
    """The committed showcase site must match a fresh build; then play it headless.

    In CI the playtests run only when the change touches demos/showcase/.
    """
    need("node", "install Node.js 22.12+")
    directory = ROOT / "demos" / "showcase"
    npm_ci(directory)
    run("node", "build.mjs", "--check", cwd=directory)
    if not showcase_changed():
        return "playtests left out: demos/showcase/ unchanged"
    browser = chromium()
    if not browser:
        if REQUIRE_TOOLS:
            raise RuntimeError("Chromium not found; set CHROMIUM; --require-tools is set")
        raise Skip("Chromium not found; set CHROMIUM to run the showcase playtests")
    run("node", "tests/playtest.mjs", "--no-shots", cwd=directory, env={"CHROMIUM": browser})


def checks(args):
    """(name, needs the debug binary, slow, action) in run order."""

    def with_uv(*command):
        need("uv", "install uv")
        run(*command)

    items = [
        ("english", False, False, lambda: with_uv("uv", "run", "tools/check_english.py")),
        ("english-tests", False, False, lambda: with_uv(PY, "tests/check_english.py")),
        ("prose", False, False, lambda: (
            run(PY, "tools/check_prose.py", "--quiet"), run(PY, "tests/test_check_prose.py"))[0]),
        ("ai-markers", False, False, lambda: (
            run("tools/bin/ai-markers", "all", "HEAD"),
            run(PY, "tests/test_commit_authorship.py"),
            run(PY, "tools/test_ai_markers.py"))[0]),
        ("shell", False, False, lambda: (
            run("tools/bin/ai-markers", "shell"), run(PY, "tests/test_pre_commit.py"),
            run(PY, "tests/test_godot_inspections.py"))[0]),
        ("fmt", False, False, lambda: run("cargo", "fmt", "--check")),
        ("clippy", False, False, lambda: run(
            "cargo", "clippy", "--locked", "--workspace", "--all-targets", "--", "-D", "warnings")),
        ("advisories", False, False, advisories),
        ("test", False, False, lambda: run("cargo", "test", "--locked", "--workspace")),
        ("test-weak", False, False, lambda: run(
            "cargo", "test", "--locked", "-p", "botty-release", "--features", "weak")),
        ("build", False, False, lambda: run("cargo", "build", "--locked")),
        ("digests", False, False, lambda: run(PY, "tools/verify.py", "--check-digests")),
        ("package", False, False, lambda: package_check(args.fast)),
        ("club_racer", True, False, lambda: run(PY, "tools/club_racer.py")),
        ("inspect_deliveries", True, False, lambda: run(PY, "tools/inspect_deliveries.py")),
    ]
    for suite in SUITES:
        extra = ["--full"] if args.full and suite == "fitmap" else []
        items.append((suite, True, suite in SLOW, lambda s=suite, e=extra: run(PY, f"tests/{s}.py", *e)))
    items += [
        ("supplier", True, False, lambda: supplier(args.require_engines)),
        ("packages", True, False, lambda: engine_suite(
            "packages", GODOT, "Godot", "GODOT_BIN", args.require_engines)),
        ("blender_order", True, False, lambda: engine_suite(
            "blender_order", BLENDER, "Blender", "BLENDER_BIN", args.require_engines)),
        ("cli-reference", True, False, lambda: run(PY, "tools/cli_reference.py", "--check")),
        ("book", False, False, book),
        ("geometry", False, False, geometry),
        ("web", False, False, web),
        ("showcase", False, True, showcase),
    ]
    return items


def names(value):
    return {n for part in value for n in part.split(",") if n}


def main():
    parser = argparse.ArgumentParser(
        description=__doc__.split("\n\n")[0],
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=__doc__.split("\n\n", 1)[1],
    )
    parser.add_argument("--only", action="append", default=[], metavar="NAMES",
                        help="run only these checks (comma-separated, repeatable)")
    parser.add_argument("--skip", action="append", default=[], metavar="NAMES",
                        help="skip these checks (comma-separated, repeatable)")
    parser.add_argument("--fast", action="store_true",
                        help="leave out the slow suites and the packaged build")
    parser.add_argument("--full", action="store_true",
                        help="run the fit map over the whole Coachworks shelf, not the short one")
    parser.add_argument("--require-engines", action="store_true",
                        help="fail, rather than skip, when Godot or Blender is missing")
    parser.add_argument("--require-tools", action="store_true",
                        help="fail, rather than skip, when a check's tool such as cargo-deny is missing")
    parser.add_argument("--list", action="store_true", help="print check names and exit")
    args = parser.parse_args()
    global REQUIRE_TOOLS
    REQUIRE_TOOLS = args.require_tools
    items = checks(args)
    known = [name for name, *_ in items]
    if args.list:
        for name, _, slow, _ in items:
            print(name + "  (slow)" * slow)
        return
    only, skip = names(args.only), names(args.skip)
    unknown = sorted((only | skip) - set(known))
    if unknown:
        parser.error(f"unknown check {', '.join(unknown)}; see --list")

    results = []
    built = False
    for name, needs_binary, slow, action in items:
        if (only and name not in only) or name in skip:
            continue
        if args.fast and slow:
            results.append((name, "SKIP", 0.0, "--fast"))
            continue
        print(f"\n== {name}", flush=True)
        start = time.monotonic()
        try:
            if needs_binary and not built:
                run("cargo", "build", "--locked")
                built = True
            note = action()
            built = built or name == "build"
            status, note = "PASS", note if isinstance(note, str) else ""
        except Skip as reason:
            print(f"SKIP {name}: {reason}")
            status, note = "SKIP", str(reason)
        except Exception as error:  # report it, then run the remaining checks
            print(f"FAIL {name}: {error}")
            status, note = "FAIL", str(error).splitlines()[0]
        results.append((name, status, time.monotonic() - start, note))

    width = max([len(r[0]) for r in results] + [5])
    print(f"\n{'check':<{width}}  result  seconds  note")
    for name, status, seconds, note in results:
        print(f"{name:<{width}}  {status:<6}  {seconds:7.1f}  {note}")
    failed = [r[0] for r in results if r[1] == "FAIL"]
    counts = {s: sum(r[1] == s for r in results) for s in ("PASS", "SKIP", "FAIL")}
    print(f"\n{counts['PASS']} passed, {counts['SKIP']} skipped, {counts['FAIL']} failed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
