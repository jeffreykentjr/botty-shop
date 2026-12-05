"""Prepare a supplier car project or reproduce the driveable fleet from source."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile

import keys

ROOT = Path(__file__).resolve().parents[1]

def shop_binary():
    """BOTTY_SHOP_BIN, else the checkout's debug build, else botty-shop on PATH."""
    built = ROOT / "target/debug/botty-shop"
    if os.environ.get("BOTTY_SHOP_BIN"):
        return os.environ["BOTTY_SHOP_BIN"]
    return str(built) if built.exists() else shutil.which("botty-shop") or str(built)

KIT = ROOT / "kits/fleet"
SOURCE = KIT / "source"
WHEELS = {
    "wheel-front-left": "WheelFL",
    "wheel-front-right": "WheelFR",
    "wheel-back-left": "WheelRL",
    "wheel-back-right": "WheelRR",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def glb(data):
    size = struct.unpack_from("<I", data, 12)[0]
    return json.loads(data[20 : 20 + size]), data[20 + size :]


def flatten_kart(doc, tail):
    # Supplier karts have an identity chassis root with hubs and driver as children.
    root = doc["nodes"][doc["scenes"][0]["nodes"][0]]
    if any(k in root for k in ("matrix", "scale", "translation", "rotation")):
        raise ValueError("Expected an identity kart root")
    doc["scenes"][0]["nodes"].extend(root.pop("children"))
    encoded = json.dumps(doc, separators=(",", ":")).encode()
    encoded += b" " * (-len(encoded) % 4)
    return (
        struct.pack(
            "<4sIII4s", b"glTF", 2, 20 + len(encoded) + len(tail), len(encoded), b"JSON"
        )
        + encoded
        + tail
    )


def family(name):
    if name.startswith("kart"):
        return "Karts"
    if name.startswith(("suv", "tractor")):
        return "Off-road"
    if name in {"sedan", "taxi", "police", "sedan-sports"}:
        return "Saloons"
    if name.startswith("race"):
        return "Competition"
    if name == "hatchback-sports":
        return "Compacts"
    return "Utility"


def fit_wheel_sets(name, project, catalog):
    """Retain each hub pivot and fit a loose supplier wheel inside its stock envelope."""
    measurements = json.loads(
        subprocess.check_output(
            ["node", ROOT / "geometry/worker.mjs"],
            cwd=ROOT,
            input=json.dumps(
                {"measure": str(KIT / "editions" / (name + ".glb"))}
            ).encode(),
        )
    )["occurrences"]
    for design in ("racing", "truck"):
        doc, tail = glb((SOURCE / f"wheel-{design}.glb").read_bytes())
        source = doc["nodes"][0]
        if set(source) != {"name", "mesh"}:
            raise ValueError("Expected a hub-local wheel")
        position = [
            doc["accessors"][p["attributes"]["POSITION"]]
            for p in doc["meshes"][source["mesh"]]["primitives"]
        ]
        width = max(a["max"][0] for a in position) - min(a["min"][0] for a in position)
        radius = max(a["max"][1] for a in position)
        doc["nodes"] = []
        roots = []
        filename = f"fit-{name}-{design}.glb"
        for role in WHEELS.values():
            measurement = measurements[role]
            pivot = measurement["pivot_m"]
            low, high = measurement["min_m"][0], measurement["max_m"][0]
            root = len(doc["nodes"])
            roots.append(root)
            doc["nodes"].append(
                {"name": role, "translation": pivot, "children": [root + 1]}
            )
            doc["nodes"].append(
                {
                    "name": role + "Wheel",
                    "mesh": source["mesh"],
                    "translation": [(low + high) / 2 - pivot[0], 0, 0],
                    "rotation": [0, 1, 0, 0] if role.endswith("L") else [0, 0, 0, 1],
                    "scale": [
                        (high - low) / width,
                        measurement["radius_m"] / radius,
                        measurement["radius_m"] / radius,
                    ],
                }
            )
            revision = f"{name}.{design}-{role.lower()}@1"
            catalog["parts"][revision] = {
                "kind": "wheel",
                "source": {"type": "subtree", "file": filename, "node": role},
            }
        doc["scenes"][doc.get("scene", 0)]["nodes"] = roots
        header = json.dumps(doc, separators=(",", ":")).encode()
        header += b" " * (-len(header) % 4)
        fitted = (
            struct.pack(
                "<4sIII4s",
                b"glTF",
                2,
                20 + len(header) + len(tail),
                len(header),
                b"JSON",
            )
            + header
            + tail
        )
        (project / filename).write_bytes(fitted)
        catalog["pins"][filename] = digest(fitted)


def prepare(name, project, wheel_sets=False):
    src = SOURCE / (name + ".glb")
    data = src.read_bytes()
    doc, tail = glb(data)
    if name.startswith("kart-"):
        data = flatten_kart(doc, tail)
    (project / "Textures").mkdir(parents=True)
    (project / src.name).write_bytes(data)
    shutil.copy2(SOURCE / "Textures/colormap.png", project / "Textures")
    shutil.copy2(KIT / "LICENSE.txt", project)
    slots, parts, base = {}, {}, {}
    for i in doc["scenes"][0]["nodes"]:
        node = doc["nodes"][i]["name"]
        role = WHEELS.get(
            node, "Body" if node in ("body", name) else node.title().replace("-", "")
        )
        kind = "wheel" if node in WHEELS else role.lower()
        part = f"{name}.{node}@1"
        slots[role] = kind
        base[role] = part
        parts[part] = {
            "kind": kind,
            "source": {"type": "subtree", "file": src.name, "node": node},
            "forward": "+Z",
        }
    if not {"Body", *WHEELS.values()} <= slots.keys():
        raise ValueError(f"Missing drive bindings on {name}")
    pins = {
        src.name: digest(data),
        "Textures/colormap.png": digest(
            (project / "Textures/colormap.png").read_bytes()
        ),
    }
    catalog = dict(
        schema_version=1,
        slots=slots,
        parts=parts,
        pins=pins,
        base=base,
        trims={name: {"select": {}}},
        finishes={},
    )
    if wheel_sets:
        fit_wheel_sets(name, project, catalog)
    (project / "botty.json").write_text(json.dumps(catalog, indent=2, sort_keys=True) + "\n")


def release(name, project, dest):
    binary = shop_binary()

    def cli(*args):
        return json.loads(
            subprocess.check_output([binary, "--project", project, "--json", *args])
        )

    keys.trust(project, binary=binary)
    cli("propose", name, "--name", name)
    receipt = cli("publish", name)
    path = project / receipt["glb"]
    data = path.read_bytes()
    if digest(data) != receipt["sha256"]:
        raise ValueError(f"Invalid published file for {name}")
    (dest / (name + ".glb")).write_bytes(data)
    return receipt


def car_names():
    return sorted(
        p.stem for p in SOURCE.glob("*.glb") if not p.stem.startswith("wheel-")
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    prep = commands.add_parser("prepare")
    prep.add_argument("edition", choices=car_names())
    prep.add_argument("project", type=Path)
    prep.add_argument(
        "--wheel-sets",
        action="store_true",
        help="Fit two interchangeable loose supplier wheels at each original hub",
    )
    commands.add_parser("build")
    args = parser.parse_args()
    if args.command == "prepare":
        if args.project.exists():
            parser.error("Choose a new project directory")
        prepare(args.edition, args.project, args.wheel_sets)
        return
    out = KIT / "editions"
    out.mkdir(exist_ok=True)
    keys.isolate()
    with tempfile.TemporaryDirectory() as tmp:
        for name in car_names():
            project = Path(tmp) / name
            prepare(name, project)
            receipt = release(name, project, out)
            # Preserve release time and review identity when rebuilding an identical edition.
            record = out / (name + ".json")
            if record.exists():
                old = json.loads(record.read_text())
                if (old["candidate"], old["sha256"]) == (
                    receipt["candidate"],
                    receipt["sha256"],
                ):
                    continue
            record.write_text(json.dumps(receipt, indent=2) + "\n")
            print(name, receipt["sha256"][:12], flush=True)


if __name__ == "__main__":
    main()
