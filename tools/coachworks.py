"""Prepare an editable project from the optional Coachworks parts library."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import tempfile

from fleet import release
import keys

KIT = Path(__file__).resolve().parents[1] / "kits/coachworks"
LIBRARY = json.loads((KIT / "library.json").read_text())
# The game client steers the front wheels by steer * 0.36 rad and has no suspension
# travel (demos/godot/track/track.gd); tests/fitmap.py keeps the two in step.
STEER_MAX_RAD = 0.36
MOTION_BASIS = "demos/godot/track/track.gd: front wheels steer up to 0.36 rad, no suspension travel"
DEFAULTS = dict(
    rim="pentagon",
    tire="three-rib",
    axle="wishbone",
    front="slat-grille",
    lamp="spot-pair",
    wing="ducktail",
    cargo="travel-case",
)


def prepare(name, project):
    body = LIBRARY["designs"][name]
    index = list(LIBRARY["designs"]).index(name)
    picks = {
        kind: [p["name"] for p in LIBRARY["parts"].values() if p["kind"] == kind][index]
        for kind in DEFAULTS
    }

    def use(kind, xyz, choice=None):
        revision = f"{kind}.{choice or picks[kind]}@1"
        if revision not in LIBRARY["parts"]:
            raise ValueError(f"Unknown part {revision}")
        return {
            "kind": kind,
            "part": revision,
            "frame": {"translation_m": xyz, "rotation_xyzw": [0, 0, 0, 1]},
        }

    assemblies = {}
    slots = {"Body": "body", "Equipment": "equipment"}
    base = {"Body": f"body.{name}@1", "Equipment": "equipment." + name + "@1"}
    half = body["wheelbase_m"] / 2
    equipment = {
        "Front": use("front", [0, 0.61, body["front_z_m"]]),
        "Lamp": use("lamp", [0, 0.91, body["front_z_m"] + 0.29]),
        "Wing": use("wing", [0, 0.91, body["rear_z_m"] - 0.24]),
        "Cargo": use("cargo", [0, body["cargo_y_m"], body["cargo_z_m"]]),
        "FrontAxle": use("axle", [0, 0.42, -half]),
        "RearAxle": use("axle", [0, 0.42, half]),
    }
    assemblies[base["Equipment"]] = {"kind": "equipment", "children": equipment}
    for end, z in [("F", -half), ("R", half)]:
        for side, x in [("L", -0.86), ("R", 0.86)]:
            role = "Wheel" + end + side
            slots[role] = "wheel"
            base[role] = f"wheel.{name}-{end.lower()}{side.lower()}@1"
            assemblies[base[role]] = {
                "kind": "wheel",
                "children": {
                    "Rim": use("rim", [x, 0.42, z]),
                    "Tire": use("tire", [x, 0.42, z]),
                },
            }
    project.mkdir(parents=True)
    shutil.copy2(KIT / "LICENSE.txt", project)
    parts, pins = {}, {}
    for revision, entry in LIBRARY["parts"].items():
        if entry["kind"] == "body" and revision != base["Body"]:
            continue
        path = entry["file"]
        data = (KIT / path).read_bytes()
        if hashlib.sha256(data).hexdigest() != entry["sha256"]:
            raise ValueError(f"Part digest differs for {revision}")
        (project / path).parent.mkdir(exist_ok=True)
        (project / path).write_bytes(data)
        parts[revision] = {
            "kind": entry["kind"],
            "source": {"type": "whole", "file": path},
        }
        if entry["kind"] in ("rim", "tire"):
            interface = (
                {"bead_diameter": 0.50, "seat_width": 0.20}
                if entry["kind"] == "rim"
                else {
                    "bead_diameter": 0.50,
                    "rim_width_min": 0.18,
                    "rim_width_max": 0.22,
                }
            )
            parts[revision.removesuffix("@1") + "@2"] = {
                **parts[revision],
                "interface_m": interface,
            }
        pins[path] = entry["sha256"]
    for revision, entry in LIBRARY["supplier"].items():
        path = entry["file"]
        data = (KIT / path).read_bytes()
        if hashlib.sha256(data).hexdigest() != entry["sha256"]:
            raise ValueError(f"Part digest differs for {revision}")
        (project / path).parent.mkdir(exist_ok=True)
        (project / path).write_bytes(data)
        parts[revision] = {"kind": entry["kind"], "source": {"type": "whole", "file": path}}
        pins[path] = entry["sha256"]
    cat = dict(
        schema_version=2,
        slots=slots,
        parts=parts,
        pins=pins,
        base=base,
        trims={name: {"select": {}}},
        finishes={
            "white-rims@1": {
                "material": "Alloy",
                "rgba": [0.92, 0.92, 0.88, 1],
                "roles": sorted(r + "__Rim" for r in slots if r.startswith("Wheel")),
            }
        },
        assemblies=assemblies,
        motion={
            "Wheel" + end + side: {
                "steer_max_rad": STEER_MAX_RAD if end == "F" else 0.0,
                "mates": ["Equipment__FrontAxle" if end == "F" else "Equipment__RearAxle"],
                "basis": MOTION_BASIS,
            }
            for end in "FR"
            for side in "LR"
        },
    )
    checks = [
        {
            "characteristic": "Front axle outer face span (m)",
            "measure": "lateral-extent",
            "role": "Equipment__FrontAxle",
            "min": 1.64,
            "max": 1.68,
        },
        {
            "characteristic": "Front rolling radius (m)",
            "measure": "rolling-radius",
            "role": "WheelFL__Tire",
            "min": 0.39,
            "max": 0.43,
        },
        {
            "characteristic": "Front-left joint to chassis datum (m)",
            "measure": "mount-distance",
            "role": "WheelFL__Rim",
            "datum_m": [-0.86, 0.42, -half],
            "min": 0,
            "max": 0.002,
        },
        {
            "characteristic": "Lateral half-envelope at 18 degrees lock (m)",
            "measure": "swept-half-width",
            "role": "WheelFL__Tire",
            "steer_deg": 18,
            "min": 0,
            "max": 0.27,
        },
        {
            "characteristic": "Height including 5 mm travel (m)",
            "measure": "swept-height",
            "role": "WheelFL__Tire",
            "travel_m": 0.005,
            "min": 0,
            "max": 0.432,
        },
        {
            "characteristic": "Bead seat mismatch (m)",
            "measure": "interface-difference",
            "role": "WheelFL__Rim",
            "field": "bead_diameter",
            "mate": "WheelFL__Tire",
            "mate_field": "bead_diameter",
            "min": 0,
            "max": 0.001,
        },
        {
            "characteristic": "Rim width margin to tire limits (m)",
            "measure": "interface-range",
            "role": "WheelFL__Rim",
            "field": "seat_width",
            "mate": "WheelFL__Tire",
            "minimum": "rim_width_min",
            "maximum": "rim_width_max",
            "min": 0,
            "max": 1,
        },
    ]
    (project / "front-fit.json").write_text(
        json.dumps(
            {
                "revision": name + "-front@1",
                "scope": "WheelFL__Rim.fit",
                "checks": checks,
            },
            indent=2,
        )
        + "\n"
    )
    corners = {"FL": "Front-left", "FR": "Front-right", "RL": "Rear-left", "RR": "Rear-right"}
    clearance = {
        "revision": name + "-clearance@1",
        "scope": "car.clearance",
        "checks": [
            {
                "characteristic": label + " arch clearance (m)",
                "measure": "arch-clearance",
                "wheel": "Wheel" + corner + "__Tire",
                "body": "Body",
                "min": 0.025,
                "max": 0.12,
            }
            for corner, label in corners.items()
        ],
    }
    (project / "clearance.json").write_text(json.dumps(clearance, indent=2) + "\n")
    (project / "botty.json").write_text(json.dumps(cat, indent=2, sort_keys=True) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    prep = commands.add_parser("prepare")
    prep.add_argument("body", choices=LIBRARY["designs"])
    prep.add_argument("project", type=Path)
    commands.add_parser("build")
    args = parser.parse_args()
    if args.command == "prepare":
        prepare(args.body, args.project)
        return
    out = KIT / "editions"
    out.mkdir(exist_ok=True)
    keys.isolate()
    with tempfile.TemporaryDirectory() as tmp:
        for name in LIBRARY["designs"]:
            project = Path(tmp) / name
            prepare(name, project)
            receipt = release(name, project, out)
            record = out / (name + ".json")
            if (
                record.exists()
                and json.loads(record.read_text())["candidate"] == receipt["candidate"]
            ):
                continue
            record.write_text(json.dumps(receipt, indent=2) + "\n")
            print(name, flush=True)


if __name__ == "__main__":
    main()
