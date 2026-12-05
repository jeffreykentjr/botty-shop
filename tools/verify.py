"""Run Botty Shop's formal checks and refresh their receipts.

Botty Shop verifies one release rule: nothing is released unless every
requirement in its policy has accepted evidence that still stands. Three
jobs check it, one tool each, and each job writes one receipt:

    design  TLA+ models of the release rule, checked by Dive
            -> evidence/verification/design.json
    code    the Rust release check `publish` calls, proved by Verus through Sail
            -> evidence/verification/code.json
    runs    recorded runs, validated against the TLA+ model by Dive
            -> evidence/verification/runs.json

    python3 tools/verify.py              # all three jobs
    python3 tools/verify.py design code  # a subset
    python3 tools/verify.py kani         # Kani on ledger id resolution

Each job also checks a build of the rule without its publish guard and
requires that build to fail. Receipts open with a one-line summary and keep
verdicts, counts, tool versions and digests, with no machine-local paths.
Build output and traces stay under target/.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CRATE = ROOT / "crates" / "release"
EVIDENCE = ROOT / "evidence"
RECEIPTS = "verification"
WORK = ROOT / "target" / "verify"
MODEL = "models/Release.tla"
GUARDED = ROOT / "models" / "Release.cfg"
DEPTH = 6
# The design job's models: the release rule, and two writers racing for one
# edition name.
MODELS = ["Release", "EditionRace"]


def version(*command):
    return subprocess.check_output(command, text=True).strip()


def write(name, receipt):
    text = json.dumps(receipt, indent=2) + "\n"
    assert str(Path.home()) not in text and str(ROOT) not in text, name
    path = EVIDENCE / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    print(f"  receipt {path.relative_to(ROOT)}")


def digests(files):
    return {
        str(f.relative_to(ROOT)): hashlib.sha256(f.read_bytes()).hexdigest()
        for f in files
    }


def sources():
    """SHA-256 of every file the release crate compiles from."""
    return digests([CRATE / "Cargo.toml", *sorted((CRATE / "src").glob("*.rs"))])


def unguarded_config(module):
    """The model's configuration with `Weak = TRUE`, which drops its guard."""
    WORK.mkdir(parents=True, exist_ok=True)
    path = WORK / f"{module}-unguarded.cfg"
    path.write_text((ROOT / "models" / f"{module}.cfg").read_text().replace("FALSE", "TRUE"))
    return path


# Job 1, design: check the TLA+ models with Dive.


def dive_value(value):
    """A `dive check` value in the trace format `dive validate-trace` reads.
    The models hold only sets, records and scalars."""
    if isinstance(value, list):
        return {"set": [dive_value(v) for v in value]}
    if isinstance(value, dict):
        return {"record": {k: dive_value(v) for k, v in value.items()}}
    return value


def dive_check(module, config):
    """`dive check` on one model, as its JSON report."""
    result = subprocess.run(
        ["dive", "check", f"models/{module}.tla", "--config", str(config)]
        + ["--sequential", "--exit-codes", "native", "--output", "json"],
        cwd=ROOT,
        text=True,
        capture_output=True,
    )
    assert result.stdout.strip(), result.stderr
    return json.loads(result.stdout)


def check_model(module):
    guarded = dive_check(module, ROOT / "models" / f"{module}.cfg")
    stats = guarded["statistics"]
    assert guarded["verdict"] == "success" and stats["left_on_queue"] == 0, guarded
    loose = dive_check(module, unguarded_config(module))
    assert loose["verdict"] == "invariant-violation" and loose["property"] == "Safe", loose
    trace = {
        "ending": {"kind": "invariant", "name": loose["property"]},
        "states": [
            {
                "action": {"name": s["action"]} if s["action"] else None,
                "values": {k: dive_value(v) for k, v in s["values"].items()},
            }
            for s in loose["counterexample"]["states"]
        ],
    }
    steps = [s["action"]["name"] for s in trace["states"][1:]]
    print(
        f"  {module}: Safe holds in all {stats['distinct']} reachable states "
        f"(depth {stats['depth']})"
    )
    return {
        "invariant": "Safe",
        "verdict": "holds",
        "reachable_states": stats["distinct"],
        "states_left_unexplored": stats["left_on_queue"],
        "depth": stats["depth"],
        "statistics": stats,
        "without_guard": {
            "verdict": "fails",
            "steps": steps,
            "statistics": loose["statistics"],
            "trace": trace,
        },
    }


def design():
    print("design: TLA+ models of the release rule, checked by Dive")
    models = {m: check_model(m) for m in MODELS}
    release, race = models["Release"], models["EditionRace"]
    write(
        f"{RECEIPTS}/design.json",
        {
            "summary": (
                "The release rule (Safe) holds in every reachable state of both "
                f"TLA+ models: all {release['reachable_states']} of Release and all "
                f"{race['reachable_states']} of EditionRace."
            ),
            "tool": version("dive", "--version"),
            "command": "dive check models/MODULE.tla",
            "models": digests(
                [ROOT / "models" / f"{m}.{x}" for m in MODELS for x in ("tla", "cfg")]
            ),
            **models,
        },
    )


# Job 2, code: prove the release crate with Verus, run through Sail.


def fresh_sail_cache():
    """Environment for `sail verify` against a new, empty cache, and its cleanup.

    The cache lives outside the workspace, as Sail requires, under a short
    path because its daemon socket must fit in a Unix socket address.
    """
    build = json.loads(version("sail", "engine", "status"))["build"]
    root = Path(tempfile.mkdtemp(prefix="bsv-", dir="/tmp"))
    socket = root / "d.sock"
    env = {
        "SAIL_VERUS_BUILD": build,
        "SAIL_CACHE_DIR": str(root),
        "SAIL_DAEMON_SOCKET": str(socket),
    }

    def cleanup():
        # Stop the daemon `sail verify` started for this cache, then remove it.
        for cmdline in Path("/proc").glob("[0-9]*/cmdline"):
            try:
                argv = cmdline.read_bytes().split(b"\0")
            except OSError:
                continue
            if b"serve" in argv and str(socket).encode() in argv:
                try:
                    os.kill(int(cmdline.parent.name), signal.SIGTERM)
                except ProcessLookupError:
                    pass
        shutil.rmtree(root, ignore_errors=True)

    return env, cleanup


def sail_verify(cache, *features):
    """One forced `sail verify` of the release crate, with its JSON report."""
    command = ["sail", "verify", "--output", "json"]
    if features:
        command += ["--features", ",".join(features)]
    result = subprocess.run(
        command,
        cwd=CRATE,
        env=dict(os.environ, SAIL_MANAGED_FORCE="1", **cache),
        text=True,
        capture_output=True,
    )
    assert result.stdout.strip(), result.stderr
    doc = json.loads(result.stdout)
    (report,) = [
        t["report"]
        for t in doc["targets"]
        if "lib" in t["kind"]
        and any(c["name"] == "botty_release" for c in t["report"]["crates"])
    ]
    (crate,) = [c for c in report["crates"] if c["name"] == "botty_release"]
    return doc, report, crate, result.stderr


def failed_postconditions(stderr):
    """The source text of each ensures clause Verus reports as unproved."""
    lines = stderr.splitlines()
    found = []
    for i, line in enumerate(lines):
        if line.startswith("error: postcondition not satisfied"):
            path, number = re.search(r"--> (\S+):(\d+):\d+", lines[i + 1]).groups()
            clause = []
            for text in (ROOT / path).read_text().splitlines()[int(number) - 1 :]:
                clause.append(text.strip())
                if text.rstrip().endswith(","):
                    break
            found.append(" ".join(clause).rstrip(","))
    return found


def smt_checks(crate):
    """How many SMT checks Z3 solved in this run and how many Sail's cache served."""
    totals = {"solved": 0, "served": 0}
    for f in crate["functions"]:
        provenance = f.get("provenance") or {}
        totals["solved"] += provenance.get("checks_solved", 0)
        totals["served"] += provenance.get("checks_served", 0)
    return totals


def code():
    print("code: the Rust release check publish calls, proved by Verus through Sail")
    cache, cleanup = fresh_sail_cache()
    try:
        code_with(cache)
    finally:
        cleanup()


def code_with(cache):
    doc, report, crate, stderr = sail_verify(cache)
    functions = [
        {k: f[k] for k in ("function", "fn_mode", "verdict", "evidence_tier")}
        for f in crate["functions"]
    ]
    assert doc["exit_code"] == 0 and crate["verus"]["success"], stderr
    assert all(f["verdict"] == "verified" for f in functions), functions
    checks = smt_checks(crate)
    assert checks["solved"] > 0 and checks["served"] == 0, checks
    verus = crate["verus"]
    print(
        f"  crates/release: all {len(functions)} functions verified, "
        f"{verus['errors']} errors"
    )
    weak_doc, _, weak, weak_stderr = sail_verify(cache, "weak")
    failed = [f["function"] for f in weak["functions"] if f["verdict"] != "verified"]
    postconditions = failed_postconditions(weak_stderr)
    assert weak_doc["exit_code"] != 0 and not weak["verus"]["success"], weak_stderr
    assert failed == ["botty_release::review::Review::publish"], failed
    assert "out.0.view().safe()" in postconditions, (postconditions, weak_stderr)
    write(
        f"{RECEIPTS}/code.json",
        {
            "summary": (
                f"Verus proves crates/release with {verus['errors']} errors: all "
                f"{len(functions)} functions verified, including support::gate, the "
                "release check publish calls, and Review::publish, which keeps Safe."
            ),
            "tool": f"sail {report['sail_version']}",
            "command": "cd crates/release && sail verify",
            "crate": "crates/release",
            "functions_verified": len(functions),
            "errors": verus["errors"],
            "sources": sources(),
            "solver": {k: report["solver"][k] for k in ("name", "version", "sha256")},
            "verus": verus,
            # Solved in this run: the cache starts empty.
            "smt_checks": checks,
            "functions": functions,
            "without_guard": {
                "command": "cd crates/release && sail verify --features weak",
                "verus": weak["verus"],
                "failed": failed,
                "postconditions": postconditions,
            },
        },
    )


# Job 3, runs: validate recorded runs against the TLA+ model with Dive.


def validate(trace, config=GUARDED):
    """`dive validate-trace` on one trace file, as its JSON report."""
    result = subprocess.run(
        ["dive", "validate-trace", MODEL, "--config", str(config), "--trace", str(trace)]
        + ["--claim", "behavior", "--output", "json"],
        cwd=ROOT,
        text=True,
        capture_output=True,
    )
    report = json.loads(result.stdout)
    assert (result.returncode == 0) == (report["result"] == "valid"), result
    return report


def validate_all(traces, config=GUARDED):
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        return list(pool.map(lambda t: validate(t, config), traces))


def failing_action(trace, report):
    """The action label on the step `dive` rejected."""
    state = json.loads(Path(trace).read_text())["states"][report["failure"]["state"]]
    return (state["action"] or {}).get("name")


def build_release(*features):
    """Build botty-release; a feature build gets its own target directory."""
    target = ROOT / "target"
    command = ["cargo", "build", "--locked", "--quiet", "-p", "botty-release"]
    if features:
        target = target / "-".join(features)
        command += ["--features", ",".join(features), "--target-dir", str(target)]
    subprocess.run(command, cwd=ROOT, check=True)
    return target / "debug" / "botty-release"


def schedules():
    """Every schedule of up to DEPTH review events through the proved transitions,
    validated by Dive. The build without the guard must be rejected exactly
    at its unguarded `Publish` steps."""
    unguarded = unguarded_config("Release")
    receipt = {"events": DEPTH}
    for name, features in (("proved", ()), ("without_guard", ("weak",))):
        binary = build_release(*features)
        directory = WORK / f"explore-{name}"
        shutil.rmtree(directory, ignore_errors=True)
        subprocess.run(
            [binary, "explore", str(DEPTH), directory], check=True, capture_output=True
        )
        traces = sorted(directory.glob("*.json"))
        reports = validate_all(traces)
        rejected = [(t, r) for t, r in zip(traces, reports) if r["result"] != "valid"]
        states = {
            json.dumps(s["values"], sort_keys=True)
            for t in traces
            for s in json.loads(t.read_text())["states"]
        }
        entry = {
            "runs": len(traces),
            "valid": len(traces) - len(rejected),
            "rejected": len(rejected),
            "distinct_states": len(states),
        }
        if not features:
            assert not rejected, rejected[:3]
            entry["command"] = f"botty-release explore {DEPTH} DIR"
            print(
                f"  schedules: {entry['valid']} of {len(traces)} runs of up to {DEPTH} events "
                "through the proved transitions valid"
            )
        else:
            # Every rejection is a Publish step the unguarded model allows.
            actions = {failing_action(t, r) for t, r in rejected}
            assert rejected and actions == {"Publish"}, actions
            loose = validate_all(traces, unguarded)
            assert all(r["result"] == "valid" for r in loose)
            entry["rejected_at"] = sorted(actions)
            entry["valid_against_unguarded_model"] = len(loose)
        receipt[name] = entry
        shutil.rmtree(directory)
    receipt["without_guard"]["propose_publish"] = propose_publish(unguarded)
    return receipt


def propose_publish(unguarded):
    """`propose publish`: refused by the proved build; the build without the
    guard repeats the design job's counterexample, which Dive rejects at
    `Publish`."""
    schedule = ["propose", "publish"]
    refused = subprocess.run(
        [build_release(), "run", *schedule], text=True, capture_output=True
    )
    assert refused.returncode != 0, refused.stdout
    ran = subprocess.run(
        [build_release("weak"), "run", *schedule],
        check=True,
        text=True,
        capture_output=True,
    )
    path = WORK / "propose-publish.json"
    path.write_text(ran.stdout)
    states = [s["values"] for s in json.loads(ran.stdout)["states"]]
    design = json.loads((EVIDENCE / RECEIPTS / "design.json").read_text())
    counterexample = design["Release"]["without_guard"]["trace"]
    same = states == [s["values"] for s in counterexample["states"]]
    guarded, loose = validate(path), validate(path, unguarded)
    assert same, "the unguarded build's trace differs from the design counterexample"
    assert guarded["result"] == "invalid" and failing_action(path, guarded) == "Publish"
    assert loose["result"] == "valid"
    return {
        "schedule": schedule,
        "proved_build": refused.stderr.strip(),
        "matches_design_counterexample": same,
        "guarded": {"result": guarded["result"], "failure": guarded["failure"]},
        "unguarded": {"result": loose["result"]},
    }


def shop(project, *args):
    result = subprocess.run(
        [ROOT / "target" / "debug" / "botty-shop", "--project", project, "--json", *args],
        text=True,
        capture_output=True,
    )
    assert result.returncode == 0, (args, result.stderr)
    return json.loads(result.stdout)


def actions(path):
    return [s["action"]["name"] for s in json.loads(path.read_text())["states"][1:]]


def showcase_traces(directory):
    """Run tools/showcase.py in a fresh project and export the trace of every
    candidate in its Rally and Panel Van projects for each requirement its
    chain records or the policy gates."""
    project = WORK / "showcase"
    shutil.rmtree(project, ignore_errors=True)
    subprocess.run(
        [sys.executable, ROOT / "tools" / "showcase.py", project],
        check=True,
        capture_output=True,
    )
    rows = []
    for root in (project, project / "van"):
        policy = shop(root, "policy")
        gated = set(policy["required"]) | set(policy.get("requirements", {}))
        for row in shop(root, "list", "candidates"):
            candidate = row["candidate"]
            records = shop(root, "history", candidate)["records"].values()
            scopes = {r["scope"] for r in records if r.get("scope")}
            for scope in sorted(scopes | gated):
                path = directory / f"{candidate[:12]}-{scope}.json"
                path.write_text(json.dumps(shop(root, "trace", candidate, scope)))
                rows.append(
                    {
                        "source": "tools/showcase.py",
                        "candidate": candidate,
                        "trim": row["trim"],
                        "editions": row["editions"],
                        "requirement": scope,
                        "path": path,
                    }
                )
    shutil.rmtree(project)
    return rows


def test_traces(directory):
    """Run the release guard tests: the CLI must refuse the design job's
    counterexample on replay, and the trace test exports its traces here."""
    tests = ["weakened_model_counterexample_is_refused", "trace_exports_each_recorded_action"]
    result = subprocess.run(
        ["cargo", "test", "--locked", "--quiet", "--test", "release_guard", "--", *tests],
        cwd=ROOT,
        env=dict(os.environ, BOTTY_SHOP_TRACES=str(directory)),
        text=True,
        capture_output=True,
    )
    assert result.returncode == 0 and f"{len(tests)} passed" in result.stdout, (
        result.stdout + result.stderr
    )
    rows = [
        {
            "source": f"tests/release_guard.rs::{tests[1]}",
            "requirement": requirement,
            "path": directory / f"{requirement}.json",
        }
        for requirement in ("car.engine", "WheelFL.fit")
    ]
    return rows, {"test": f"tests/release_guard.rs::{tests[0]}", "outcome": "passed"}


def ledger_traces():
    """The trace `botty-shop trace` exports for every review the demo and the
    trace test record, each validated by Dive."""
    subprocess.run(["cargo", "build", "--locked", "--quiet"], cwd=ROOT, check=True)
    directory = WORK / "ledger-traces"
    shutil.rmtree(directory, ignore_errors=True)
    directory.mkdir(parents=True)
    rows = showcase_traces(directory)
    tested, replay = test_traces(directory)
    rows += tested
    for row, report in zip(rows, validate_all([r["path"] for r in rows])):
        row["actions"] = actions(row.pop("path"))
        row["result"] = report["result"]
        assert report["result"] == "valid", (row, report)
    print(f"  ledger: {len(rows)} of {len(rows)} reviews the demo and tests record valid")
    return rows, replay


def runs():
    print("runs: recorded runs, validated against the TLA+ model by Dive")
    explored = schedules()
    rows, replay = ledger_traces()
    loose = explored["without_guard"]
    loose["cli_replay"] = replay
    proved = explored["proved"]
    write(
        f"{RECEIPTS}/runs.json",
        {
            "summary": (
                f"Dive accepts every recorded run as a behavior of the release model: "
                f"all {proved['runs']} runs of up to {DEPTH} events through the proved "
                f"transitions and all {len(rows)} reviews the demo and tests record."
            ),
            "tool": version("dive", "--version"),
            "command": "dive validate-trace models/Release.tla --trace TRACE --claim behavior",
            "sources": sources(),
            "schedules": {"events": DEPTH, **proved},
            "ledger": {"command": "botty-shop --json trace CANDIDATE REQUIREMENT", "traces": rows},
            "without_guard": loose,
        },
    )


# Kani


def harness_names():
    """Every #[kani::proof] function in the id resolution."""
    source = (CRATE / "src" / "resolve.rs").read_text()
    names = re.findall(r"#\[kani::proof\]\s*(?:#\[[^\]]*\]\s*)*fn (\w+)", source)
    return sorted("resolve::proofs::" + n for n in names)


def kani_env():
    env = dict(os.environ, CARGO_INCREMENTAL="0")
    env.pop("RUSTC_WRAPPER", None)
    return env


def kani_through_sail():
    result = subprocess.run(
        ["sail", "verify", "--backend", "kani", "--output", "json"],
        cwd=CRATE,
        env=kani_env(),
        text=True,
        capture_output=True,
    )
    if not result.stdout.strip():
        return None, result.stderr.strip()
    doc = json.loads(result.stdout)
    keep = (
        "harness",
        "outcome",
        "native_status",
        "native_exit_status",
        "evidence_tier",
        "check_counts",
    )
    return {
        "runner": "sail verify --backend kani",
        "sail": version("sail", "--version"),
        "backend": doc.get("backend", "kani"),
        "counts": doc.get("counts"),
        "input_closure_authenticated": doc.get("input_closure_authenticated"),
        "harnesses": [
            {k: h[k] for k in keep if k in h} for h in doc.get("harnesses", [])
        ],
    }, None


def kani_direct():
    """Stock `cargo kani`, used when Sail cannot start its supervised driver."""
    export = WORK / "kani-export.json"
    export.parent.mkdir(parents=True, exist_ok=True)
    # Never read a previous run's export.
    export.unlink(missing_ok=True)
    result = subprocess.run(
        ["cargo", "kani", "-Z", "unstable-options", "--export-json", str(export)]
        + ["--output-format", "terse", "-j"],
        cwd=CRATE,
        env=kani_env(),
        text=True,
        capture_output=True,
    )
    assert result.returncode == 0 and export.exists(), (
        f"cargo kani exited {result.returncode}:\n{result.stderr or result.stdout}"
    )
    doc = json.loads(export.read_text())
    properties = {
        p["harness_id"]: p["property_details"] for p in doc["property_details"]
    }
    harnesses = []
    for r in doc["verification_results"]["results"]:
        p = properties[r["harness_id"]]
        harnesses.append(
            {
                "harness": r["harness_id"],
                "outcome": "bounded_success"
                if r["status"] == "Success"
                else "counterexample",
                "native_status": r["status"],
                "evidence_tier": "bounded",
                "check_counts": {
                    k: p[k] for k in ("total_properties", "passed", "failed", "unreachable")
                },
            }
        )
    counts = {"bounded_success": 0, "counterexample": 0}
    for h in harnesses:
        counts[h["outcome"]] += 1
    return {
        "runner": "cargo kani",
        "tools": {k: doc["tools"][k] for k in ("kani", "cbmc")},
        "backend": "kani",
        "counts": counts,
        "harnesses": sorted(harnesses, key=lambda h: h["harness"]),
    }


# Each mutant is a plausible resolution bug that one named harness must catch.
MUTANTS = [
    (
        "a withdrawal does not reach observations derived from the withdrawn one",
        "resolution_preserves_withdrawal",
        "source: e.source.as_ref().and_then(|s| position(entries, s)),",
        "source: None,",
    ),
    (
        "a citation of an id outside the chain resolves to the first record",
        "resolution_preserves_standing",
        "position(entries, id).unwrap_or(entries.len())",
        "position(entries, id).unwrap_or(0)",
    ),
    (
        "a supersession or withdrawal resolves to the record after the one it names",
        "resolution_preserves_withdrawal",
        "retracts: e.retracts.as_ref().and_then(|r| position(entries, r)),",
        "retracts: e.retracts.as_ref().and_then(|r| position(entries, r)).map(|p| p + 1),",
    ),
]


def kani_mutants():
    """Rerun each named harness on a mutated copy of the crate; each must fail."""
    work = WORK / "mutant"
    results = []
    for name, harness, before, after in MUTANTS:
        shutil.rmtree(work / "src", ignore_errors=True)
        shutil.copytree(CRATE / "src", work / "src")
        manifest = (CRATE / "Cargo.toml").read_text()
        (work / "Cargo.toml").write_text(manifest + "\n[workspace]\n")
        shutil.copy(ROOT / "Cargo.lock", work / "Cargo.lock")
        source = (work / "src" / "resolve.rs").read_text()
        assert source.count(before) == 1, name
        (work / "src" / "resolve.rs").write_text(source.replace(before, after))
        result = subprocess.run(
            ["cargo", "kani", "--harness", "resolve::proofs::" + harness],
            cwd=work,
            env=kani_env(),
            text=True,
            capture_output=True,
        )
        refuted = "VERIFICATION:- FAILED" in result.stdout
        assert refuted, f"{harness} did not catch mutant: {name}\n{result.stderr}"
        results.append(
            {
                "mutant": name,
                "harness": "resolve::proofs::" + harness,
                "outcome": "counterexample",
            }
        )
        print(f"Kani mutant '{name}': {harness} finds a counterexample")
    return results


def kani():
    receipt, failure = kani_through_sail()
    if receipt is None:
        code = re.search(r"SAIL\d+", failure)
        print(
            f"Sail could not start Kani ({code.group() if code else 'no report'}); "
            "running cargo kani."
        )
        receipt = kani_direct()
    expected = harness_names()
    found = sorted(h["harness"] for h in receipt["harnesses"])
    assert found == expected, (found, expected)
    failed = [h for h in receipt["harnesses"] if h["outcome"] != "bounded_success"]
    assert not failed, failed
    for h in receipt["harnesses"]:
        checks = h.get("check_counts") or {}
        print(
            f"Kani {h['harness']}: {h['outcome']}"
            + (f", {checks['passed']} checks" if "passed" in checks else "")
        )
    receipt["sources"] = sources()
    receipt["mutants"] = kani_mutants()
    write("kani.json", receipt)


JOBS = {"design": design, "code": code, "runs": runs}
STEPS = {**JOBS, "kani": kani}


def main():
    parser = argparse.ArgumentParser(
        description="Verify the release rule: nothing is released unless every "
        "requirement in its policy has accepted evidence that still stands.",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="jobs:\n"
        "  design  TLA+ models of the release rule, checked by Dive\n"
        "  code    the Rust release check publish calls, proved by Verus through Sail\n"
        "  runs    recorded runs, validated against the TLA+ model by Dive\n"
        "  kani    Kani on ledger id resolution (separate from the three jobs)\n\n"
        "With no job, runs design, code and runs. Receipts go to\n"
        "evidence/verification/JOB.json; kani writes evidence/kani.json.",
    )
    parser.add_argument("jobs", nargs="*", metavar="job", help="design, code, runs or kani")
    chosen = parser.parse_args().jobs or list(JOBS)
    unknown = sorted(set(chosen) - set(STEPS))
    if unknown:
        parser.error(f"unknown job {', '.join(unknown)}; choose from {', '.join(STEPS)}")
    for name in STEPS:
        if name in chosen:
            STEPS[name]()


if __name__ == "__main__":
    main()
