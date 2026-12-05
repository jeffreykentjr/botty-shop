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
    f = p / "botty.json"
    c = json.loads(f.read_text())
    c.update(
        schema_version=2,
        policy={"required": []},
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
    c["rules"] = {
        "sport-arch@1": {
            "when": {"FrontAxle__Left": "wide@1"},
            "requires": {"Front": "nose.sport@2"},
        }
    }
    f.write_text(json.dumps(c))
    a = cli("propose", "street", "--name", "stock")
    cli("publish", "stock")
    assert cli("where-used", "axle@1")["uses"][0]["path"] == ["FrontAxle"]
    assert cli("where-used", "wheel.fl@1")["uses"][0]["path"] == ["FrontAxle", "Left"]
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
        "Nested fit, option conflict, where-used, cycle and revision binding verified."
    )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as d:
        run(Path(d))
