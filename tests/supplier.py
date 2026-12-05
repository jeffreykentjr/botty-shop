"""Qualify a rear rim using a delivered measurement and an actual engine run."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from coachworks import prepare

BIN = os.getenv("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))
ENGINE = os.getenv("GODOT_BIN", "godot")
with tempfile.TemporaryDirectory() as tmp:
    p = Path(tmp) / "garage"
    prepare("panel-van", p)

    def cli(*args, ok=True):
        q = subprocess.run([BIN, "--project", p, *args], capture_output=True, text=True)
        assert (q.returncode == 0) == ok, (args, q.stderr)
        return json.loads(q.stdout) if ok else q.stderr

    catalog = p / "botty.json"
    c = json.loads(catalog.read_text())
    c["finishes"] = {
        key: {"material": "BodyPaint", "rgba": color}
        for key, color in [
            ("mint@1", [0.1, 0.6, 0.5, 1]),
            ("blue@2", [0.1, 0.2, 0.7, 1]),
        ]
    }
    catalog.write_text(json.dumps(c))
    base = cli("propose", "panel-van", "--finish", "mint@1")["candidate"]
    trial = cli(
        "propose",
        "panel-van",
        "--baseline",
        base,
        "--set",
        "WheelRL__Rim=rim.turbine@1",
        "--finish",
        "mint@1",
    )["candidate"]

    def plan(role, checks):
        (p / "fit.json").write_text(
            json.dumps(
                {"scope": role + ".fit", "revision": "rear-mount@1", "checks": checks}
            )
        )

    plan(
        "WheelRL__Rim",
        [
            {
                "characteristic": "Rim outer radius (m)",
                "measure": "rolling-radius",
                "role": "WheelRL__Rim",
                "min": 0.25,
                "max": 0.27,
            },
            {
                "characteristic": "Hub to rear datum (m)",
                "measure": "mount-distance",
                "role": "WheelRL__Rim",
                "datum_m": [-0.86, 0.42, 1.27],
                "min": 0,
                "max": 0.001,
            },
            {
                "characteristic": "Axle axis (deg)",
                "measure": "axis-error",
                "role": "WheelRL__Rim",
                "axis": [1, 0, 0],
                "min": 0,
                "max": 0.1,
            },
        ],
    )
    fit = cli("inspect-fit", trial, "fit.json")
    staged = cli("stage", trial)
    subprocess.run(
        [
            ENGINE,
            "--headless",
            "--fixed-fps",
            "60",
            "--path",
            ROOT / "demos/godot/track",
            "--",
            p / staged["glb"],
            p / "drive.json",
        ],
        check=True,
        timeout=40,
    )
    run = json.loads((p / "drive.json").read_text())
    assert run["glb_sha256"] == staged["sha256"] and run["wheel_count"] == 4
    ground = cli(
        "evidence",
        trial,
        "car.engine",
        "driver",
        "Imported staged car and exercised four wheels",
        "--attachment",
        "drive.json",
        "--engine",
        "Godot " + run["godot"],
    )["id"]
    review = cli(
        "decide",
        trial,
        "car.engine",
        "inspector",
        "accept",
        "Rear binding works",
        "--support",
        ground,
    )["id"]
    cli("first-article", "rear-turbine", "WheelRL__Rim", fit["id"], review, "maker")
    assert len(cli("substitutes", base, "WheelRL__Rim")["approved"]) == 1
    assert not cli("substitutes", base, "WheelFL__Rim")["approved"]
    # A lowered stance raises every hub 20 mm in the body frame, so the rear mount
    # the approval was qualified at no longer holds.
    lowered = []
    for corner, x, z in (("FL", -0.86, -1.27), ("FR", 0.86, -1.27), ("RL", -0.86, 1.27), ("RR", 0.86, 1.27)):
        for part in ("Rim", "Tire"):
            lowered += ["--mount", f"Wheel{corner}__{part}={x},0.44,{z}"]
    moved = cli("propose", "panel-van", *lowered)["candidate"]
    assert not cli("substitutes", moved, "WheelRL__Rim")["approved"]
    cli("withdraw", trial, ground, "inspector", "Recheck binding")
    assert not cli("substitutes", base, "WheelRL__Rim")["approved"]
    original = cli("publish", base, "winter")
    cli("supersede", "finish:mint@1", "finish:blue@2", "Summer palette")
    assert cli("successor", "finish:mint@1")["successor"] == "finish:blue@2"
    assert "Cyclic" in cli(
        "supersede", "finish:blue@2", "finish:mint@1", "Reverse", ok=False
    )
    plan(
        "Body",
        [
            {
                "characteristic": "Body origin (m)",
                "measure": "mount-distance",
                "role": "Body",
                "datum_m": [0, 0, 0],
                "min": 0,
                "max": 0.001,
            }
        ],
    )
    measured = cli("inspect-fit", base, "fit.json")
    blue = cli("propose", "panel-van", "--finish", "blue@2")["candidate"]
    assert (
        cli("inspect-fit", blue, "fit.json", "--reuse", measured["report"]["sample"])[
            "report"
        ]["status"]
        == "pass"
    )
    assert cli("publish", base, "winter")["sha256"] == original["sha256"]
    print(
        "Qualification follows the inspected rear hub and live engine evidence. Repaint reused the dimensional sample."
    )
    trimmed = cli(
        "propose",
        "panel-van",
        "--set",
        "WheelFL__Rim=rim.turbine@2",
        "--set",
        "WheelFL__Tire=tire.slick@2",
    )["candidate"]
    measured = cli("inspect-fit", trimmed, "front-fit.json")["report"]
    assert measured["status"] == "pass", measured["findings"]
    assert (
        cli("inspect-fit", base, "front-fit.json")["report"]["status"] == "unmeasured"
    )
    import struct, hashlib

    original_axle = c["parts"][
        c["assemblies"][c["base"]["Equipment"]]["children"]["FrontAxle"]["part"]
    ]
    for label, factor in [("short", 0.75), ("long", 1.30)]:
        data = (p / original_axle["source"]["file"]).read_bytes()
        n = struct.unpack_from("<I", data, 12)[0]
        doc = json.loads(data[20 : 20 + n])
        doc["nodes"][0]["scale"] = [factor, 1, 1]
        header = json.dumps(doc, separators=(",", ":")).encode()
        header += b" " * (-len(header) % 4)
        suffix = data[20 + n :]
        data = (
            struct.pack(
                "<4sIII4s",
                b"glTF",
                2,
                20 + len(header) + len(suffix),
                len(header),
                b"JSON",
            )
            + header
            + suffix
        )
        filename = label + ".glb"
        (p / filename).write_bytes(data)
        c["parts"][label + "@1"] = {
            "kind": "axle",
            "source": {"type": "whole", "file": filename},
        }
        c["pins"][filename] = hashlib.sha256(data).hexdigest()
        catalog.write_text(json.dumps(c))
        cand = cli(
            "propose", "panel-van", "--set", "Equipment__FrontAxle=" + label + "@1"
        )["candidate"]
        result = cli("inspect-fit", cand, "front-fit.json")["report"]["findings"][0]
        assert result["status"] == "fail" and (
            result["value"] < result["min"]
            if label == "short"
            else result["value"] > result["max"]
        )

    import sqlite3

    # A frozen interface cannot be removed to make room for a different one.
    with sqlite3.connect(p / ".botty-shop/ledger.sqlite") as db:
        try:
            db.execute(
                "DELETE FROM records WHERE collection='part-interfaces' AND key='rim.turbine@2'"
            )
        except sqlite3.IntegrityError as e:
            assert "append-only ledger" in str(e), e
        else:
            raise AssertionError("ledger allowed a deletion")
    c["parts"]["rim.turbine@2"]["interface_m"]["seat_width"] += 0.04
    catalog.write_text(json.dumps(c))
    assert "[revision-rebind] part-interfaces.rim.turbine@2" in cli(
        "propose", "panel-van", "--set", "WheelFL__Rim=rim.turbine@2", ok=False
    )
