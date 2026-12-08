"""Check nested mounts, revision binding, a local override and incompatible options."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def run(p):
    def cli(*args, fail=None):
        q = subprocess.run([BIN, "--project", p, "--json", *args], capture_output=True, text=True)
        assert bool(q.returncode) == bool(fail), (q.stderr, args)
        result = json.loads(q.stdout)
        if fail:
            assert result["code"] == fail, (args, result)
        return result

    def violations(*args):
        return {(v["code"], v["path"]) for v in cli(*args, fail="preflight")["violations"]}

    cli("init")
    cli("policy", "--unrequire", "WheelFL.fit", "--unrequire", "car.engine")
    f = p / "botty.json"
    c = json.loads(f.read_text())
    c.update(
        schema_version=2,
        assemblies={
            "axle@1": {
                "kind": "axle",
                "children": {
                    "Left": {
                        "kind": "wheel",
                        "part": "wheel.fl@1",
                        "frame": {
                            "translation_m": [0, 0.025, 0],
                            "rotation_xyzw": [0, 0, 0, 1],
                        },
                    },
                    "Right": {"kind": "wheel", "part": "wheel.fr@1"},
                },
            }
        },
    )
    for k in ("WheelFL", "WheelFR"):
        del c["slots"][k], c["base"][k]
    c["slots"]["FrontAxle"] = "axle"
    c["base"]["FrontAxle"] = "axle@1"
    c["parts"]["wide@1"] = c["parts"]["wheel.fl@1"]
    c["parts"]["spoiler@1"] = {**c["parts"]["wheel.fl@1"], "kind": "spoiler"}
    c["rules"] = {
        "sport-arch@1": {
            "when": {"FrontAxle__Left": "wide@1"},
            "requires": {"Front": "nose.sport@2"},
        }
    }
    f.write_text(json.dumps(c))
    a = cli("propose", "street", "--name", "stock")
    cli("publish", "stock")
    # --set-all fills every wheel position, nested or not; a --set for one
    # position wins, and a kind no position takes is refused.
    def wheels(*flags):
        # The rule wants the sport nose with a wide front-left wheel, and the
        # rear hubs move so the front-left geometry doesn't sit on itself.
        apart = ["--set", "Front=nose.sport@2",
                 "--mount", "WheelRL=0.8,0.3,1.2", "--mount", "WheelRR=-0.8,0.3,1.2"]
        slots = cli("check", "street", *apart, *flags)["bom"]["slots"]
        return {k: v["id"] for k, v in slots.items() if v["part"]["kind"] == "wheel"}

    assert wheels("--set-all", "wide@1") == dict.fromkeys(
        ["FrontAxle__Left", "FrontAxle__Right", "WheelRL", "WheelRR"], "wide@1")
    assert wheels("--set-all", "wide@1", "--set", "FrontAxle__Right=wheel.fr@1") == {
        "FrontAxle__Left": "wide@1", "FrontAxle__Right": "wheel.fr@1",
        "WheelRL": "wide@1", "WheelRR": "wide@1"}
    assert violations("check", "street", "--set-all", "spoiler@1") == {
        ("set-all-unmatched", "--set-all spoiler@1")}
    assert violations("check", "street", "--set-all", "nope@1") == {
        ("unknown-part", "--set-all nope@1")}

    def levels(part, *flags):
        return [(u["status"], u["level"], "/".join(u["path"]), u["item"])
                for u in cli("where-used", part, *flags)["uses"]]

    assert levels("axle@1") == [("released", 1, "FrontAxle", "axle@1")]
    # The wheel is found at both levels: the axle assembly that holds it, then
    # its own occurrence.
    assert levels("wheel.fl@1") == [
        ("released", 1, "FrontAxle", "axle@1"),
        ("released", 2, "FrontAxle/Left", "wheel.fl@1"),
    ]
    assert ("missing-required", "rules.sport-arch@1") in violations(
        "propose", "rally", "--set", "FrontAxle__Left=wide@1"
    )
    b = cli(
        "propose",
        "rally",
        "--set",
        "Front=nose.sport@2",
        "--set",
        "FrontAxle__Left=wide@1",
    )
    assert (
        b["bom"]["slots"]["FrontAxle__Right"] == a["bom"]["slots"]["FrontAxle__Right"]
    )
    (p / "plan.json").write_text(
        json.dumps(
            {
                "revision": "raised",
                "scope": "FrontAxle__Left.fit",
                "checks": [
                    {
                        "characteristic": "raised wheel",
                        "measure": "mount-distance",
                        "role": "FrontAxle__Left",
                        "datum_m": [-0.987, 0.445, -1.47],
                        "min": 0,
                        "max": 0.001,
                    }
                ],
            }
        )
    )
    assert cli("inspect-fit", b["candidate"], "plan.json")["report"]["status"] == "pass"

    # Multi-level where-used: a wheel inside a hub assembly inside the axle is
    # found at all three levels on the candidate in review (ready, as the
    # policy requires nothing), and the answer as
    # of an earlier transaction is the one given then.
    before = cli("log")[-1]["tx"]
    answered = cli("where-used", "wheel.fl@1")
    c["assemblies"]["hub@1"] = {
        "kind": "wheel",
        "children": {"Wheel": {"kind": "wheel", "part": "wheel.fl@1"}},
    }
    f.write_text(json.dumps(c))
    hub = cli("propose", "street", "--set", "FrontAxle__Left=hub@1", "--name", "hubbed")
    assert levels("wheel.fl@1") == [
        ("released", 1, "FrontAxle", "axle@1"),
        ("released", 2, "FrontAxle/Left", "wheel.fl@1"),
        ("ready", 1, "FrontAxle", "axle@1"),
        ("ready", 2, "FrontAxle/Left", "hub@1"),
        ("ready", 3, "FrontAxle/Left/Wheel", "wheel.fl@1"),
    ]
    assert levels("hub@1") == [("ready", 1, "FrontAxle", "axle@1"), ("ready", 2, "FrontAxle/Left", "hub@1")]
    assert {u["candidate"] for u in cli("where-used", "hub@1")["uses"]} == {hub["candidate"]}
    assert levels("wheel.fl@1", "--status", "unreleased") == levels("hub@1") + [
        ("ready", 3, "FrontAxle/Left/Wheel", "wheel.fl@1")]
    assert cli("where-used", "wheel.fl@1", "--as-of", f"tx:{before}") == answered
    c["assemblies"]["loop@1"] = {
        "kind": "axle",
        "children": {"Loop": {"kind": "axle", "part": "loop@1"}},
    }
    f.write_text(json.dumps(c))
    found = violations("propose", "rally", "--set", "FrontAxle=loop@1")
    assert any(code == "cycle" and path.startswith("FrontAxle") for code, path in found), found
    c["assemblies"]["axle@1"]["children"]["Left"]["frame"]["translation_m"][1] = 0.5
    f.write_text(json.dumps(c))
    assert ("revision-rebind", "assembly-revisions.axle@1") in violations("propose", "rally")
    print(
        "Nested fit, --set-all, option conflict, where-used, cycle and revision binding verified."
    )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as d:
        run(Path(d))
