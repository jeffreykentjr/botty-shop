"""Run every formal check and refresh the receipts in evidence/.

    python3 tools/verify.py                  # every check
    python3 tools/verify.py verus explore    # a subset

verus    proves crates/release with `sail verify`, then requires the build
         with the `weak` feature, which drops the publish guard, to fail on
         `Review::publish`'s postcondition that `Safe` holds. Both runs use
         a private, empty Sail cache, so Z3 solves every check afresh.
tla      checks both TLA+ models, guarded and weakened, through Sail's Dive
         temporal runtime.
explore  runs every schedule of six review events through the proved
         transitions and validates each trace with `dive validate-trace`.
         The weak build's traces that publish past the guard must be
         rejected at their `Publish` step.
traces   runs tools/showcase.py in a fresh project and validates the trace of
         every candidate and requirement it recorded, then replays the
         weakened model's counterexample against the CLI, which refuses it.
kani     checks the id resolution in crates/release/src/resolve.rs with
         `cargo kani` and requires each harness to catch its mutant.

Receipts keep verdicts, counts, tool versions and digests, and no
machine-local paths. Build output and traces stay under target/.
"""

from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CRATE = ROOT / "crates" / "release"
EVIDENCE = ROOT / "evidence"
WORK = ROOT / "target" / "verify"
MODEL = "models/Release.tla"
GUARDED = ROOT / "models" / "Release.cfg"
DEPTH = 6
MODELS = [
    ("Release", "release-model", "weakened-model"),
    ("EditionRace", "publication-race", "weakened-race"),
]


def version(*command):
    return subprocess.check_output(command, text=True).strip()


def write(name, receipt):
    text = json.dumps(receipt, indent=2) + "\n"
    assert str(Path.home()) not in text and str(ROOT) not in text, name
    (EVIDENCE / name).write_text(text)


def sources():
    """SHA-256 of every file the release crate compiles from."""
    files = [CRATE / "Cargo.toml", *sorted((CRATE / "src").glob("*.rs"))]
    return {
        str(f.relative_to(ROOT)): hashlib.sha256(f.read_bytes()).hexdigest()
        for f in files
    }


def weak_config():
    """Release.cfg with `Weak = TRUE`, the model whose `Publish` has no guard."""
    WORK.mkdir(parents=True, exist_ok=True)
    path = WORK / "Weak.cfg"
    path.write_text(GUARDED.read_text().replace("FALSE", "TRUE"))
    return path


# Verus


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


def verus():
    cache, cleanup = fresh_sail_cache()
    try:
        verus_with(cache)
    finally:
        cleanup()


def verus_with(cache):
    doc, report, crate, stderr = sail_verify(cache)
    functions = [
        {k: f[k] for k in ("function", "fn_mode", "verdict", "evidence_tier")}
        for f in crate["functions"]
    ]
    assert doc["exit_code"] == 0 and crate["verus"]["success"], stderr
    assert all(f["verdict"] == "verified" for f in functions), functions
    checks = smt_checks(crate)
    assert checks["solved"] > 0 and checks["served"] == 0, checks
    print(
        f"Verus crates/release: {crate['verus']['verified']} verified, "
        f"{crate['verus']['errors']} errors, {checks['solved']} SMT checks solved fresh"
    )
    weak_doc, _, weak, weak_stderr = sail_verify(cache, "weak")
    failed = [f["function"] for f in weak["functions"] if f["verdict"] != "verified"]
    postconditions = failed_postconditions(weak_stderr)
    assert weak_doc["exit_code"] != 0 and not weak["verus"]["success"], weak_stderr
    assert failed == ["botty_release::review::Review::publish"], failed
    assert "out.0.view().safe()" in postconditions, (postconditions, weak_stderr)
    print(
        f"Verus crates/release --features weak: {weak['verus']['verified']} verified, "
        f"{weak['verus']['errors']} error, {failed[0]} fails:"
    )
    for clause in postconditions:
        print(f"  ensures {clause}")
    write(
        "verus.json",
        {
            "runner": "sail verify",
            "sail": report["sail_version"],
            "crate": "crates/release",
            "sources": sources(),
            "solver": {k: report["solver"][k] for k in ("name", "version", "sha256")},
            "verus": crate["verus"],
            # Solved in this run: the cache starts empty.
            "smt_checks": checks,
            "functions": functions,
            "weak": {
                "features": ["weak"],
                "verus": weak["verus"],
                "failed": failed,
                "postconditions": postconditions,
            },
        },
    )


# TLA+


def model(module, weak):
    """Check one TLA+ configuration; the weakened one must be refuted."""
    files = {
        name: (ROOT / "models" / name).read_text()
        for name in (module + ".tla", module + ".cfg")
    }
    if weak:
        files[module + ".cfg"] = files[module + ".cfg"].replace("FALSE", "TRUE")
    job = dict(
        obligation_id=module,
        requirement_ids=["release-gate"],
        wall_time_ms=30000,
        request=dict(
            version=1,
            model=dict(root=module + ".tla", config=module + ".cfg", files=files),
            operation=dict(kind="check", max_states=5000, max_depth=100),
        ),
    )
    result = subprocess.run(
        ["sail", "runtime", "execute", "--file", "-"],
        input=json.dumps(dict(version=1, input=dict(kind="temporal", job=job))),
        text=True,
        capture_output=True,
    )
    assert result.stdout, result.stderr
    run = json.loads(result.stdout)["output"]["result"]
    response = run["response"]
    native = response["native_report"]
    assert response["outcome"] == ("refuted" if weak else "holds"), native.get(
        "message"
    )
    assert native["verdict"] == ("invariant-violation" if weak else "success")
    receipt = {
        key: run[key] for key in ("request_sha256", "backend_revision", "worker_sha256")
    }
    receipt.update(
        sail=version("sail", "--version"),
        bounds=job["request"]["operation"],
        outcome=response["outcome"],
        completion=response["completion"],
        verdict=native["verdict"],
        statistics=native["statistics"],
        trace=(native.get("counterexample") or {}).get("trace"),
    )
    return receipt


def tla():
    for module, good, weakened in MODELS:
        for weak, stem in ((False, good), (True, weakened)):
            receipt = model(module, weak)
            write(stem + ".json", receipt)
            stats = receipt["statistics"]
            trace = receipt["trace"]
            steps = [s["action"]["name"] for s in trace["states"][1:]] if trace else []
            print(
                f"TLA+ {module}{' weakened' if weak else ''}: {receipt['outcome']}, "
                f"{stats['distinct']} distinct states, depth {stats['depth']}"
                + (f", counterexample {' -> '.join(steps)}" if steps else "")
            )


# Traces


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


def explore():
    weak_cfg = weak_config()
    receipt = {"dive": version("dive", "--version"), "sources": sources(), "depth": DEPTH}
    for name, features in (("guarded", ()), ("weak", ("weak",))):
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
            "traces": len(traces),
            "valid": len(traces) - len(rejected),
            "rejected": len(rejected),
            "distinct_states": len(states),
        }
        line = (
            f"Explore {name}: {len(traces)} traces of {DEPTH} events through "
            f"{len(states)} distinct states, {entry['valid']} valid"
        )
        if not features:
            assert not rejected, rejected[:3]
        else:
            # Every rejection is a Publish step the weakened model allows.
            actions = {failing_action(t, r) for t, r in rejected}
            assert rejected and actions == {"Publish"}, actions
            loose = validate_all(traces, weak_cfg)
            assert all(r["result"] == "valid" for r in loose)
            entry["rejected_at"] = sorted(actions)
            entry["valid_with_weak_true"] = len(loose)
            line += (
                f", {len(rejected)} rejected at Publish; "
                f"all {len(loose)} valid with Weak = TRUE"
            )
        receipt[name] = entry
        print(line)
        shutil.rmtree(directory)
    receipt["publication_without_inspection"] = unguarded(weak_cfg)
    write("explore.json", receipt)


def unguarded(weak_cfg):
    """`propose publish`: refused by the proved build; the weak build's trace
    is the weakened TLC counterexample, which Dive rejects at `Publish`."""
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
    path = WORK / "publication-without-inspection.json"
    path.write_text(ran.stdout)
    states = [s["values"] for s in json.loads(ran.stdout)["states"]]
    tlc = json.loads((EVIDENCE / "weakened-model.json").read_text())["trace"]
    same = states == [s["values"] for s in tlc["states"]]
    guarded, loose = validate(path), validate(path, weak_cfg)
    assert same, "the weak build's trace differs from the TLC counterexample"
    assert guarded["result"] == "invalid" and failing_action(path, guarded) == "Publish"
    assert loose["result"] == "valid"
    print(
        "Explore propose -> publish: refused by the proved build; the weak build "
        "repeats the TLC counterexample, rejected at Publish and valid with Weak = TRUE"
    )
    return {
        "schedule": schedule,
        "proved_build": refused.stderr.strip(),
        "weak_build_matches_tlc_counterexample": same,
        "guarded": {"result": guarded["result"], "failure": guarded["failure"]},
        "weak_true": {"result": loose["result"]},
    }


def shop(project, *args):
    result = subprocess.run(
        [ROOT / "target" / "debug" / "botty-shop", "--project", project, *args],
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
        policy = json.loads((root / "botty.json").read_text())["policy"]
        gated = set(policy.get("required", [])) | set(policy.get("requirements", {}))
        ledger = sqlite3.connect(
            f"file:{root / '.botty-shop' / 'ledger.sqlite'}?mode=ro", uri=True
        )
        query = "SELECT key, value FROM records WHERE collection = ? ORDER BY key"
        candidates = [(k, json.loads(v)["trim"]) for k, v in ledger.execute(query, ("candidates",))]
        editions = {}
        for name, _ in ledger.execute(query, ("editions",)):
            editions.setdefault(shop(root, "history", name)["candidate"], []).append(name)
        ledger.close()
        for candidate, trim in candidates:
            records = shop(root, "history", candidate)["records"].values()
            scopes = {r["scope"] for r in records if r.get("scope")}
            for scope in sorted(scopes | gated):
                path = directory / f"{candidate[:12]}-{scope}.json"
                path.write_text(json.dumps(shop(root, "trace", candidate, scope)))
                rows.append(
                    {
                        "source": "tools/showcase.py",
                        "candidate": candidate,
                        "trim": trim,
                        "editions": editions.get(candidate, []),
                        "requirement": scope,
                        "path": path,
                    }
                )
    shutil.rmtree(project)
    return rows


def test_traces(directory):
    """Run the release guard tests: the weakened model's counterexample must
    be refused on replay, and the trace test exports its traces here."""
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
    print(f"Replay {tests[0]}: the CLI refuses Propose -> Publish")
    rows = [
        {
            "source": f"tests/release_guard.rs::{tests[1]}",
            "requirement": requirement,
            "path": directory / f"{requirement}.json",
        }
        for requirement in ("car.engine", "WheelFL.fit")
    ]
    return rows, {"test": f"tests/release_guard.rs::{tests[0]}", "outcome": "passed"}


def traces():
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
        label = f"{row['trim']} {row['candidate'][:12]}" if "trim" in row else "test"
        print(
            f"Trace {label} {row['requirement']}: {report['result']}, "
            f"{' -> '.join(row['actions'])}"
        )
    write(
        "traces.json",
        {"dive": version("dive", "--version"), "traces": rows, "replay": replay},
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


if __name__ == "__main__":
    steps = {"verus": verus, "tla": tla, "explore": explore, "traces": traces, "kani": kani}
    chosen = sys.argv[1:] or list(steps)
    for name in chosen:
        steps[name]()
