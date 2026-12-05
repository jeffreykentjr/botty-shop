"""Run the maker's change order in an empty directory with real engine evidence."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from coachworks import prepare  # noqa: E402 (local tools directory)
import keys  # noqa: E402
from keys import shop_binary  # noqa: E402

# The showcase's signers. The maker manages releases and signs every write
# that records no author; the inspectors sign their observations.
MAKER = "showcase maker"
INSPECTORS = ("engine rehearsal", "fit inspector")
# Signs the load each game package records; register-load requires it.
PACKAGER = "track packager"

CARS = ROOT / "evidence/cars"
INSPECTIONS = ROOT / "evidence/inspections"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


TABLES = {"list", "loads", "holds", "orders", "package-queue", "garage-history", "log"}
POSITIONAL = {
    "propose": ["trim"],
    "check": ["trim"],
    "publish": ["candidate", "edition"],
    "history": ["candidate"],
    "stage": ["candidate"],
    "evidence": ["candidate", "scope", "observer", "note"],
    "decide": ["candidate", "scope", "author", "verdict", "note"],
    "withdraw": ["record", "author", "reason"],
    "inspect-fit": ["candidate", "plan"],
    "where-used": ["part"],
    "compare": ["before", "after"],
    "coverage": ["candidate"],
    "why": ["candidate", "requirement"],
    "list": ["kind"],
    "show": ["handle"],
    "policy": [],
    "init": [],
    "trust": ["names"],
    "attest": ["edition"],
    "provenance": ["target"],
    "verify": ["edition"],
}
CORNERS = ("FL", "FR", "RL", "RR")


def shop(project, mcp):
    """Call the shop for one project through the CLI or the stdio MCP server.

    A call returns the operation's JSON. With fail=CODE it expects that
    error code and returns the error object instead.
    """
    binary = shop_binary()

    def call(op, *args, fail=None, **opts):
        command = [binary, "--project", str(project)]
        if mcp:
            arguments = dict(zip(POSITIONAL[op], args, strict=True), **opts)
            request = {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {"name": op, "arguments": arguments},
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
                assert body["isError"] and body["structuredContent"]["code"] == fail, body
                return body["structuredContent"]
            assert not body["isError"], body
            # Tables arrive as {"rows": [...]}, where --json prints the rows.
            content = body["structuredContent"]
            return content["rows"] if op in TABLES else content
        command += ["--json", op]
        for arg in args:
            command.extend(arg if isinstance(arg, list) else [arg])
        for key, value in opts.items():
            flag = "--" + key.replace("_", "-")
            if value is True:
                command.append(flag)
                continue
            for item in value if isinstance(value, list) else [value]:
                command.extend([flag, item])
        result = subprocess.run(command, text=True, capture_output=True)
        if fail:
            assert result.returncode, (command, result.stdout)
            error = json.loads(result.stdout)
            assert error["code"] == fail, (command, error)
            return error
        assert result.returncode == 0, result.stderr
        return json.loads(result.stdout)

    return call


def rally(project, call, capture):
    """Release Street v1, Rally v1 and Rally v2 with engine and fit evidence."""
    call("init")
    call("trust", [MAKER], role=["maker", "release-manager"])
    call("trust", list(INSPECTORS), role=["inspector"])
    call("trust", [PACKAGER], role=["packager"])
    refused = call("check", "rally", set=["Front=wheel.fl@1"], fail="preflight")
    assert {(v["code"], v["path"]) for v in refused["violations"]} == {("kind-mismatch", "Front")}
    street = call("propose", "street", name="street", intent="Retain the original street trim")
    stock = call("propose", "rally", name="stock", intent="Establish the stock rally edition")
    sport = call(
        "propose",
        "rally",
        name="sport-nose",
        set=["Front=nose.sport@2"],
        baseline="stock",
        preserve=["Body", "WheelRR"],
        intent="Fit the supplier's revised nose",
    )
    cases = {
        "street-v1": ("street", street),
        "rally-v1": ("stock", stock),
        "rally-v2": ("sport-nose", sport),
    }
    blocked = call("publish", "street", "early", fail="release-blocked")
    assert blocked["missing"] == ["WheelFL.fit", "car.engine"], blocked
    for name, (label, proposal) in cases.items():
        sha = proposal["bom"]["file"]["sha256"]
        staged = call("stage", label)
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
    shutil.copyfile(ROOT / "kit/inspection/rally-fit.json", project / "rally-fit.json")
    receipts = {}
    for name, (label, proposal) in cases.items():
        sha = proposal["bom"]["file"]["sha256"]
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
        call(
            "evidence",
            label,
            "car.engine",
            "engine rehearsal",
            "Both engines loaded the delivery and exercised four wheel bindings.",
            label="engine",
            attachment=attestation,
            method="import and wheel motion",
            engine="Godot "
            + godot["godot"]
            + " and Three.js "
            + three["dependencies"]["three"],
            camera="front-left",
            lighting="inspection studio",
        )
        call(
            "decide",
            label,
            "car.engine",
            "showcase maker",
            "accept",
            "Four bound wheels.",
            support=["engine"],
        )
        report = call("inspect-fit", label, "rally-fit.json")["report"]
        assert report["status"] == "pass", report
        call(
            "evidence",
            label,
            "WheelFL.fit",
            "fit inspector",
            "Front plan passes on the delivered GLB.",
            label="fit",
            fit_report=label,
            attachment="inspections/" + png,
            method="inspect-fit rally-front-v2",
            engine="Godot " + godot["godot"],
            camera="front-left",
            lighting="inspection studio",
        )
        call(
            "decide",
            label,
            "WheelFL.fit",
            "showcase maker",
            "accept",
            "Front wheel fits.",
            support=["fit"],
        )
        receipt = call("publish", label, name)
        assert digest(project / receipt["glb"]) == sha
        receipts[name] = receipt
        attested = call("attest", name)
        assert attested["subject"]["digest"]["sha256"] == sha, attested
    rebuilt = call("verify", "rally-v2", rebuild=True)
    assert rebuilt["rebuild"]["identical"] and rebuilt["attestation"]["verified"], rebuilt
    chain = call("provenance", receipts["rally-v2"]["glb"])
    assert chain["verified"] and chain["release"]["edition"] == "rally-v2", chain["problems"]
    editions = call("where-used", "nose.stock@1")["uses"]
    assert {(e["edition"], e["role"]) for e in editions} == {
        ("street-v1", "Front"),
        ("rally-v1", "Front"),
    }
    assert set(call("compare", "rally-v1", "rally-v2")["changed"]) == {"export", "part:Front"}
    return {name: label for name, (label, _) in cases.items()}, receipts


def van(project, call):
    """Reject the supplier's oversized tires on the Panel Van and release it on its stock tires."""
    prepare("panel-van", project)
    call("trust", [MAKER], role=["maker", "release-manager"])
    call("trust", list(INSPECTORS), role=["inspector"])
    call("trust", [PACKAGER], role=["packager"])
    assert call("policy", require=["car.clearance"])["required"] == ["car.clearance"]
    trial = call(
        "propose",
        "panel-van",
        name="oversize-trial",
        set=[f"Wheel{c}__Tire=tire.oversize@1" for c in CORNERS],
        intent="Trial the supplier's oversized tires",
    )
    failed = call("inspect-fit", "oversize-trial", "clearance.json")
    gaps = [f["value"] for f in failed["report"]["findings"]]
    assert failed["report"]["status"] == "fail" and all(abs(g + 0.070) < 5e-4 for g in gaps), gaps
    call(
        "evidence",
        "oversize-trial",
        "car.clearance",
        "fit inspector",
        "Each tire overlaps its arch by 70 mm.",
        label="clearance",
        fit_report="oversize-trial",
        method="inspect-fit panel-van-clearance@1",
    )
    call(
        "decide",
        "oversize-trial",
        "car.clearance",
        "showcase maker",
        "reject",
        "The oversized tires overlap the wheel arches.",
        support=["clearance"],
    )
    blocked = call("publish", "oversize-trial", "panel-van", fail="release-blocked")
    assert [b["status"] for b in blocked["blocking"]] == ["reject"], blocked
    assert call("list", "candidates", status="rejected")[0]["names"] == ["oversize-trial"]
    fixed = call(
        "propose",
        "panel-van",
        name="stock-tires",
        baseline="oversize-trial",
        intent="Return to the stock herringbone tires",
    )
    passed = call("inspect-fit", "stock-tires", "clearance.json")
    gaps = [f["value"] for f in passed["report"]["findings"]]
    assert passed["report"]["status"] == "pass" and all(abs(g - 0.068) < 5e-4 for g in gaps), gaps
    call(
        "evidence",
        "stock-tires",
        "car.clearance",
        "fit inspector",
        "Each tire clears its arch by 68 mm.",
        label="clearance",
        fit_report="stock-tires",
        method="inspect-fit panel-van-clearance@1",
    )
    call(
        "decide",
        "stock-tires",
        "car.clearance",
        "showcase maker",
        "accept",
        "The stock tires clear the wheel arches.",
        support=["clearance"],
    )
    receipt = call("publish", "stock-tires", "panel-van")
    assert digest(project / receipt["glb"]) == fixed["bom"]["file"]["sha256"]
    call("attest", "panel-van")
    assert call("provenance", "panel-van")["verified"]
    changed = set(call("compare", "oversize-trial", "stock-tires")["changed"])
    assert changed == {"export", *(f"part:Wheel{c}__Tire" for c in CORNERS)}, changed
    assert trial["candidate"] != fixed["candidate"]
    return {"oversize-trial": "oversize-trial", "panel-van": "stock-tires"}, {"panel-van": receipt}


def run(project, capture=False, record=False, mcp=False):
    shown = project
    project = project.resolve()
    if (project / ".botty-shop").exists():
        raise SystemExit("Choose a new project directory for the walkthrough")
    project.mkdir(exist_ok=True, parents=True)
    os.environ["BOTTY_SHOP_SIGNER"] = MAKER
    keys.ensure(MAKER, *INSPECTORS, PACKAGER)
    call = shop(project, mcp)
    cases, receipts = rally(project, call, capture)
    van_call = shop(project / "van", mcp)
    van_cases, van_receipts = van(project / "van", van_call)
    if record:
        trail = {name: call("history", label) for name, label in cases.items()}
        van_trail = {name: van_call("history", label) for name, label in van_cases.items()}
        (ROOT / "evidence/releases.json").write_text(
            json.dumps(
                dict(editions=receipts, history=trail, van=dict(editions=van_receipts, history=van_trail)),
                indent=2,
            )
            + "\n"
        )
    print(
        f"Released Street v1, Rally v1 and Rally v2 in {shown}.\n"
        f"Rejected the oversized tires on the Panel Van and released it on its stock tires in {shown / 'van'}:\n"
        f"  botty-shop --project {shown / 'van'} list candidates"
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
