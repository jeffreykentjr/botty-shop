"""Run every formal check and refresh the receipts in evidence/.

    python3 tools/verify.py            # TLA+, Kani and Verus
    python3 tools/verify.py tla kani   # a subset

TLA+ runs both models, guarded and weakened, through Sail's Dive temporal
runtime. Kani runs the harnesses in src/policy.rs through
`sail verify --backend kani`, or stock `cargo kani` when Sail cannot start its
Kani driver, then reruns each harness against a mutated copy of the policy and
requires a counterexample. Verus runs proofs/verus/support.rs through
`sail verify`. Receipts keep verdicts, counts, tool versions and digests, and
no machine-local paths.
"""

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "evidence"
MODELS = [
    ("Release", "release-model", "weakened-model"),
    ("EditionRace", "publication-race", "weakened-race"),
]


def sail_version():
    return subprocess.check_output(["sail", "--version"], text=True).strip()


def write(name, receipt):
    text = json.dumps(receipt, indent=2) + "\n"
    assert str(Path.home()) not in text and str(ROOT) not in text, name
    (EVIDENCE / name).write_text(text)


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
        sail=sail_version(),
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


def harness_names():
    """Every #[kani::proof] function in the production policy file."""
    source = (ROOT / "src" / "policy.rs").read_text()
    names = re.findall(r"#\[kani::proof\]\s*(?:#\[[^\]]*\]\s*)*fn (\w+)", source)
    return sorted("policy::proofs::" + n for n in names)


def kani_env():
    env = dict(os.environ, CARGO_INCREMENTAL="0")
    env.pop("RUSTC_WRAPPER", None)
    return env


def kani_through_sail():
    result = subprocess.run(
        ["sail", "verify", "--backend", "kani", "--output", "json"],
        cwd=ROOT / "proofs",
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
        "sail": sail_version(),
        "backend": doc.get("backend", "kani"),
        "counts": doc.get("counts"),
        "input_closure_authenticated": doc.get("input_closure_authenticated"),
        "harnesses": [
            {k: h[k] for k in keep if k in h} for h in doc.get("harnesses", [])
        ],
    }, None


def kani_direct():
    """Stock `cargo kani`, used when Sail cannot start its supervised driver."""
    export = ROOT / "proofs" / "target" / "kani-export.json"
    export.parent.mkdir(parents=True, exist_ok=True)
    # Never read a previous run's export.
    export.unlink(missing_ok=True)
    result = subprocess.run(
        [
            "cargo",
            "kani",
            "-Z",
            "unstable-options",
            "--export-json",
            str(export),
            "--output-format",
            "terse",
            "-j",
        ],
        cwd=ROOT / "proofs",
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


# Each mutant is a plausible policy bug that one named harness must catch.
MUTANTS = [
    (
        "support requires every cited observation live",
        "publishable_matches_model",
        "cited.is_empty() || cited.iter().any(|c| live(chain, dead, *c))",
        "cited.is_empty() || cited.iter().all(|c| live(chain, dead, *c))",
    ),
    (
        "withdrawal does not reach derived observations",
        "closure_matches_fixpoint",
        "out |= dead[j] && chain[j].id == source;",
        "let _ = (j, source);",
    ),
    (
        "requirement coverage ignores withdrawal",
        "withdrawal_is_monotone",
        ".map(|(j, c)| applicable(k, j) && live(chain, dead, *c))",
        ".map(|(j, _)| applicable(k, j))",
    ),
]


def kani_mutants():
    """Rerun each named harness on a mutated policy; each must fail."""
    work = ROOT / "proofs" / "target" / "mutants"
    results = []
    for name, harness, before, after in MUTANTS:
        shutil.rmtree(work / "proofs" / "src", ignore_errors=True)
        (work / "proofs" / "src").mkdir(parents=True)
        (work / "src").mkdir(parents=True, exist_ok=True)
        for f in ("Cargo.toml", "Cargo.lock", "src/lib.rs"):
            shutil.copy(ROOT / "proofs" / f, work / "proofs" / f)
        source = (ROOT / "src" / "policy.rs").read_text()
        assert source.count(before) == 1, name
        (work / "src" / "policy.rs").write_text(source.replace(before, after))
        result = subprocess.run(
            ["cargo", "kani", "--harness", "policy::proofs::" + harness],
            cwd=work / "proofs",
            env=kani_env(),
            text=True,
            capture_output=True,
        )
        refuted = "VERIFICATION:- FAILED" in result.stdout
        assert refuted, f"{harness} did not catch mutant: {name}\n{result.stderr}"
        results.append(
            {"mutant": name, "harness": "policy::proofs::" + harness, "outcome": "counterexample"}
        )
        print(f"Kani mutant '{name}': {harness} finds a counterexample")
    return results


def kani():
    receipt, failure = kani_through_sail()
    if receipt is None:
        print(f"Sail could not run Kani ({failure}); running cargo kani directly.")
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
    receipt["mutants"] = kani_mutants()
    write("kani.json", receipt)


def verus():
    result = subprocess.run(
        ["sail", "verify", "proofs/verus/support.rs", "--output", "json"],
        cwd=ROOT,
        text=True,
        capture_output=True,
    )
    assert result.stdout.strip(), result.stderr
    doc = json.loads(result.stdout)
    assert doc["exit_code"] == 0, result.stderr
    (target,) = doc["targets"]
    report = target["report"]
    (crate,) = report["crates"]
    functions = [
        {k: f[k] for k in ("function", "fn_mode", "verdict", "evidence_tier")}
        for f in crate["functions"]
    ]
    assert crate["verus"]["success"] and all(
        f["verdict"] == "verified" for f in functions
    ), functions
    receipt = {
        "runner": "sail verify",
        "sail": report["sail_version"],
        "source": "proofs/verus/support.rs",
        # Sail's input_revision changes when unrelated files are added to the
        # checkout, so the receipt records the proof source's own digest.
        "source_sha256": hashlib.sha256(
            (ROOT / "proofs/verus/support.rs").read_bytes()
        ).hexdigest(),
        "solver": {k: report["solver"][k] for k in ("name", "version", "sha256")},
        "verus": crate["verus"],
        "functions": functions,
    }
    write("verus.json", receipt)
    print(
        f"Verus {receipt['source']}: {crate['verus']['verified']} verified, "
        f"{crate['verus']['errors']} errors"
    )


if __name__ == "__main__":
    steps = {"tla": tla, "kani": kani, "verus": verus}
    chosen = sys.argv[1:] or list(steps)
    for name in chosen:
        steps[name]()
