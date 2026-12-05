"""Inspect real rescaled wheel meshes, arch clearance and a chassis datum in isolated projects."""

import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def main(project):
    def cli(*args, fail=None):
        result = subprocess.run(
            [BIN, "--project", project, "--json", *args], capture_output=True, text=True
        )
        assert bool(result.returncode) == bool(fail), (args, result.stderr)
        value = json.loads(result.stdout)
        if fail:
            assert value["code"] == fail, (args, value)
        return value

    cli("init")
    data = (project / "parts/rally-v1.glb").read_bytes()
    n = struct.unpack_from("<I", data, 12)[0]
    for label, factor in (("large", 1.30), ("small", 0.75)):
        doc = json.loads(data[20 : 20 + n])
        wheel = next(x for x in doc["nodes"] if x.get("name") == "WheelFL")
        wheel["scale"] = [factor] * 3
        j = json.dumps(doc, separators=(",", ":")).encode()
        j += b" " * (-len(j) % 4)
        tail = data[20 + n :]
        out = (
            struct.pack(
                "<4sIII4s", b"glTF", 2, 20 + len(j) + len(tail), len(j), b"JSON"
            )
            + j
            + tail
        )
        name = "parts/" + label + ".glb"
        (project / name).write_bytes(out)
        added = cli("add-part", label + "@1", "--like", "wheel.fl@1", "--file", name, "--node", "WheelFL")
        assert added["added"] and added["pinned"] == [name]
        assert added["files"][name] == hashlib.sha256(out).hexdigest()
        assert not cli("add-part", label + "@1", "--like", "wheel.fl@1", "--file", name, "--node", "WheelFL")["added"]
    redefined = cli("add-part", "large@1", "--kind", "front", "--file", "parts/large.glb", "--node", "WheelFL", fail="part-redefined")
    assert redefined["part"] == "large@1"
    catalog = json.loads((project / "botty.json").read_text())
    assert catalog["parts"]["large@1"] == {
        "kind": "wheel",
        "source": {"type": "subtree", "file": "parts/large.glb", "node": "WheelFL"},
    }
    plan = json.loads((ROOT / "kit/inspection/rally-fit.json").read_text())

    def inspect(c, p, *args):
        (project / "plan.json").write_text(json.dumps(p))
        return cli("inspect-fit", c, "plan.json", *args)["report"]

    c = cli("propose", "rally", "--name", "stock")["candidate"]
    base = inspect(c, plan)
    assert base["status"] == "pass"
    for label in ("large", "small"):
        v = cli("propose", "rally", "--set", "WheelFL=" + label + "@1", "--name", label)["candidate"]
        report = inspect(v, plan)
        assert report["status"] == "fail"
        assert report["findings"][0]["status"] == "fail"
        refused = cli("inspect-fit", label, "plan.json", "--reuse", "stock", fail="new-measurement-required")
        assert refused["input"] == "mount:WheelFL", refused
    limit = base["findings"][0]["value"]
    check = plan["checks"][0]
    check["min"] = check["max"] = limit
    reused = cli("inspect-fit", "stock", "plan.json", "--reuse", "stock")
    assert reused["reused"] and reused["report"]["sample"] == base["sample"]
    assert reused["report"]["status"] == "pass"
    check["min"] = 0
    check["max"] = limit - 0.00001
    assert inspect(c, plan, "--reuse", base["sample"])["status"] == "fail"
    # The kit wheel's own node gives the chassis datum the stock hub must sit on.
    hub = next(x for x in json.loads(data[20 : 20 + n])["nodes"] if x.get("name") == "WheelFL")
    plan["checks"] = [
        {
            "characteristic": "Front-left joint to chassis datum",
            "measure": "mount-distance",
            "role": "WheelFL",
            "datum_m": hub["translation"],
            "min": 0,
            "max": 0.001,
        }
    ]
    assert inspect(c, plan)["status"] == "pass"
    # The stock tire meets the arch above the hub; a larger wheel cuts into it and a
    # smaller one leaves a gap.
    plan["checks"] = [
        {
            "characteristic": "Front-left arch clearance (m)",
            "measure": "arch-clearance",
            "wheel": "WheelFL",
            "body": "Body",
            "min": -0.001,
            "max": 0.001,
        }
    ]
    gaps = {}
    for label, car in (("stock", c), ("large", "large"), ("small", "small")):
        finding = inspect(car, plan)["findings"][0]
        gaps[label] = finding["value"]
        assert (finding["status"] == "pass") == (label == "stock"), (label, finding)
    radius = 0.42
    assert abs(gaps["stock"]) < 0.001
    assert abs(gaps["large"] + 0.30 * radius) < 0.002 and abs(gaps["small"] - 0.25 * radius) < 0.002, gaps
    plan["checks"] = [
        {
            "characteristic": "Bore to spigot",
            "measure": "interface-difference",
            "role": "WheelFL",
            "field": "bore",
            "mate": "Body",
            "mate_field": "spigot",
            "min": 0,
            "max": 0.001,
        }
    ]
    assert inspect(c, plan)["status"] == "unmeasured"
    print(
        "Fit: measured stock, oversize and undersize wheels, arch clearance, inclusive boundary, chassis datum and stale part."
    )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        main(Path(tmp))
