"""Run the maker's change order in an empty directory with real engine evidence."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]

def shop_binary():
    """BOTTY_SHOP_BIN, else the checkout's debug build, else botty-shop on PATH."""
    built = ROOT / "target/debug/botty-shop"
    if os.environ.get("BOTTY_SHOP_BIN"):
        return os.environ["BOTTY_SHOP_BIN"]
    return str(built) if built.exists() else shutil.which("botty-shop") or str(built)

CARS = ROOT / "evidence/cars"
INSPECTIONS = ROOT / "evidence/inspections"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(project, capture=False, record=False, mcp=False):
    project = project.resolve()
    if (project / ".botty-shop").exists():
        raise SystemExit("Choose a new project directory for the walkthrough")
    project.mkdir(exist_ok=True, parents=True)
    binary = shop_binary()

    def call(name, *args, fail=None, **opts):
        positional = {
            "propose": ["trim"],
            "check": ["trim"],
            "publish": ["candidate", "edition"],
            "history": ["candidate"],
            "stage": ["candidate"],
            "evidence": ["candidate", "scope", "observer", "note"],
            "decide": ["candidate", "scope", "author", "verdict", "note"],
            "where-used": ["part"],
            "compare": ["before", "after"],
            "init": [],
        }
        command = [binary, "--project", str(project)]
        if mcp:
            params = {
                "name": name,
                "arguments": dict(zip(positional[name], args, strict=True), **opts),
            }
            request = {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": params,
            }
            result = subprocess.run(
                command + ["mcp"],
                input=json.dumps(request) + "\n",
                text=True,
                capture_output=True,
                check=True,
            )
            body = json.loads(result.stdout)["result"]
            if fail:
                assert body["isError"] and fail in body["content"][0]["text"], body
                return
            assert not body["isError"], body
            return body["structuredContent"]
        command += [name, *args]
        for key, value in opts.items():
            for item in value if isinstance(value, list) else [value]:
                command.extend(["--" + key.replace("_", "-"), item])
        result = subprocess.run(command, text=True, capture_output=True)
        if fail:
            assert result.returncode and fail in result.stderr, (command, result.stderr)
            return
        assert result.returncode == 0, result.stderr
        return json.loads(result.stdout)

    call("init")
    call("check", "rally", set=["Front=wheel.fl@1"], fail="[kind-mismatch] Front")
    street = call("propose", "street", intent="Retain the original street trim")
    stock = call("propose", "rally", intent="Establish the stock rally edition")
    change = dict(
        set=["Front=nose.sport@2"],
        baseline=stock["candidate"],
        preserve=["Body", "WheelRR"],
    )
    bad = call(
        "propose",
        "rally",
        **change,
        mount=["WheelFL=-1.537,0.42,-1.47"],
        intent="Trial fit the replacement front",
    )
    fixed = call(
        "propose",
        "rally",
        **change,
        intent="Fit the revised nose and return the front wheel to the approved track width",
    )
    cases = {
        "street-v1": street,
        "rally-v1": stock,
        "rally-offset": bad,
        "rally-v2": fixed,
    }
    call("publish", street["candidate"], "early", fail="Required inspections")
    for name, proposal in cases.items():
        sha = proposal["bom"]["file"]["sha256"]
        staged = call("stage", proposal["candidate"])
        obj = project / staged["glb"]
        assert digest(obj) == staged["sha256"] == sha
        if capture:
            shutil.copyfile(obj, CARS / (name + ".glb"))
        assert digest(CARS / (name + ".glb")) == sha, name
    if capture:
        subprocess.run(["node", "tools/three/probe.mjs"], cwd=ROOT, check=True)
        subprocess.run(["bash", "demos/godot/inspections/run.sh"], cwd=ROOT, check=True)
    three = json.loads((INSPECTIONS / "three.json").read_text())
    godot = json.loads((INSPECTIONS / "godot.json").read_text())
    assert not godot["errors"]
    proofs = project / "inspections"
    shutil.copytree(INSPECTIONS, proofs)
    receipts = {}
    for name, proposal in cases.items():
        candidate, sha = proposal["candidate"], proposal["bom"]["file"]["sha256"]
        assert (
            three["files"][name + ".glb"]["sha256"]
            == godot["assets"][name]["input_sha256"]
            == sha
        )
        png = "godot-" + name + ".png"
        assert digest(proofs / png) == godot["renders"][png]["sha256"]
        engine_record = {
            "artifact": sha,
            "godot": godot["assets"][name],
            "godot_build": godot["godot_build_hash"],
            "three": three["files"][name + ".glb"],
            "three_version": three["dependencies"]["three"],
            "three_report_sha256": digest(proofs / "three.json"),
            "godot_report_sha256": digest(proofs / "godot.json"),
        }
        attestation = "inspections/" + name + "-engines.json"
        (project / attestation).write_text(json.dumps(engine_record, indent=2) + "\n")
        engine = call(
            "evidence",
            candidate,
            "car.engine",
            "engine rehearsal",
            "Both engines loaded the delivery and exercised four wheel bindings.",
            attachment=attestation,
            method="import and wheel motion",
            engine="Godot "
            + godot["godot"]
            + " and Three.js "
            + three["dependencies"]["three"],
            camera="front-left",
            lighting="inspection studio",
        )["id"]
        call(
            "decide",
            candidate,
            "car.engine",
            "showcase maker",
            "accept",
            "Four bound wheels.",
            support=[engine],
        )
        faulty = name == "rally-offset"
        note = (
            "Front-left hub is 550 mm outboard."
            if faulty
            else "Front hubs match the intended track width."
        )
        hubs = godot["assets"][name]["wheel_motion"]
        difference = abs(hubs["WheelFL"]["pivot_m"][0] + hubs["WheelFR"]["pivot_m"][0])
        assert abs(difference - (0.55 if faulty else 0)) < 0.001
        fit = call(
            "evidence",
            candidate,
            "WheelFL.fit",
            "fit inspector",
            note,
            attachment="inspections/" + png,
            method="compare axle centers and inspect wheel arch",
            engine="Godot " + godot["godot"],
            camera="front-left",
            lighting="inspection studio",
        )["id"]
        call(
            "decide",
            candidate,
            "WheelFL.fit",
            "showcase maker",
            "reject" if faulty else "accept",
            note,
            support=[fit],
        )
        if faulty:
            call("publish", candidate, name, fail="Release blocked")
        else:
            receipt = call("publish", candidate, name)
            assert digest(project / receipt["glb"]) == sha
            receipts[name] = receipt
    editions = call("where-used", "nose.stock@1")["uses"]
    assert {(e["edition"], e["role"]) for e in editions} == {
        ("street-v1", "Front"),
        ("rally-v1", "Front"),
    }
    assert set(call("compare", bad["candidate"], fixed["candidate"])["changed"]) == {
        "export",
        "mount:WheelFL",
    }
    if record:
        trail = {name: call("history", p["candidate"]) for name, p in cases.items()}
        (ROOT / "evidence/releases.json").write_text(
            json.dumps(dict(editions=receipts, history=trail), indent=2) + "\n"
        )
    print(
        "Released Street v1, Rally v1, and corrected Rally v2. Rejected the outboard candidate."
    )
    return cases, receipts


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument(
        "--capture",
        action="store_true",
        help="Regenerate the engine inspection plates and input GLBs",
    )
    parser.add_argument(
        "--record",
        action="store_true",
        help="Save release receipts and review history to evidence",
    )
    parser.add_argument(
        "--mcp",
        action="store_true",
        help="Perform every shop operation through the stdio tools",
    )
    options = parser.parse_args()
    run(options.project, options.capture, options.record, options.mcp)
