"""Resolve the entire optional shelf on nine cars and inspect actual exported vertices."""

import hashlib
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
from coachworks import KIT, LIBRARY, prepare

BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))
paths = {
    "rim": "WheelFL__Rim",
    "tire": "WheelFL__Tire",
    "axle": "Equipment__FrontAxle",
    "front": "Equipment__Front",
    "lamp": "Equipment__Lamp",
    "wing": "Equipment__Wing",
    "cargo": "Equipment__Cargo",
}


def command(p, *args):
    return json.loads(subprocess.check_output([BIN, "--project", p, "--json", *args]))


def geometry_signature(file):
    import struct

    raw = file.read_bytes()
    size = struct.unpack_from("<I", raw, 12)[0]
    doc = json.loads(raw[20 : 20 + size])
    data = raw[28 + size :]
    points = set()
    for mesh in doc["meshes"]:
        for prim in mesh["primitives"]:
            a = doc["accessors"][prim["attributes"]["POSITION"]]
            v = doc["bufferViews"][a["bufferView"]]
            start = v.get("byteOffset", 0) + a.get("byteOffset", 0)
            for i in range(a["count"]):
                xyz = struct.unpack_from(
                    "<fff", data, start + i * v.get("byteStride", 12)
                )
                points.add(tuple(round(n, 5) for n in xyz))
    return tuple(sorted(points))


if __name__ == "__main__":
    options = {
        k: [id for id, p in LIBRARY["parts"].items() if p["kind"] == k] for k in paths
    }
    assert [len(v) for v in options.values()] == [12, 12, 16, 20, 16, 16, 28]
    distinct = set()
    for part in LIBRARY["parts"].values():
        geo = geometry_signature(KIT / part["file"])
        assert geo not in distinct, part["name"]
        distinct.add(geo)
    families = json.loads((ROOT / "kits/body-families.json").read_text())
    groups = [editions for family in families.values() for editions in family.values()]
    assert len(groups) >= 24 and all(len(family) >= 3 for family in families.values())
    from drive import deliveries

    editions = deliveries()
    classified = [n for group in groups for n in group]
    assert set(editions) == set(classified) and len(editions) == len(classified)
    names = list(LIBRARY["designs"])
    used = set()
    with tempfile.TemporaryDirectory() as tmp:
        for name in names:
            p = Path(tmp) / name
            prepare(name, p)
            keys.trust(p)
            current = command(p, "propose", name)
            release = json.loads((KIT / "editions" / (name + ".json")).read_text())
            assert (current["candidate"], current["bom"]["file"]["sha256"]) == (
                release["candidate"],
                release["sha256"],
            )
            assert (
                hashlib.sha256(
                    (KIT / "editions" / (name + ".glb")).read_bytes()
                ).hexdigest()
                == release["sha256"]
            )
        for i in range(max(len(v) for v in options.values())):
            name = names[i % len(names)]
            selected = {paths[k]: ids[i % len(ids)] for k, ids in options.items()}
            args = [
                arg
                for role, id in selected.items()
                for arg in ("--set", role + "=" + id)
            ]
            result = command(Path(tmp) / name, "propose", name, *args)
            for role, id in selected.items():
                assert result["bom"]["slots"][role]["id"] == id
                used.add(id)
        assert used == set().union(*options.values())
    print(
        f"{len(used)} separate components exported; {len(names)} original car releases reproduced."
    )
