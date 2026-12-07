#!/usr/bin/env python3
"""A stand-in for Godot's driving rehearsal, so engine-free runs still cover
the ledger side of tests/supplier.py.

    GODOT_BIN=tools/stub_godot.py python3 tests/supplier.py

It answers only the call demos/godot/track/track.gd serves in a test,
`--headless ... --path TRACK -- CAR.glb RECEIPT.json`, and checks what that
scene checks before it drives: the GLB parses, it has a Body and four wheel
occurrences (WheelFL or WheelFL__Rim plus WheelFL__Tire, and so on). It then
writes a receipt in the same shape, with "godot" set to "stub". It does not
load, drive or render anything; tools/check.py only uses it when Godot is
missing and labels the result.
"""

import hashlib
import json
from pathlib import Path
import struct
import sys

ROLES = ("WheelFL", "WheelFR", "WheelRL", "WheelRR")


def gltf(data):
    magic, version, _ = struct.unpack_from("<4sII", data)
    length, kind = struct.unpack_from("<I4s", data, 12)
    if magic != b"glTF" or version != 2 or kind != b"JSON":
        sys.exit("stub godot: not a glTF 2.0 binary")
    return json.loads(data[20 : 20 + length])


def main(argv):
    if argv == ["--version"]:
        print("stub")
        return
    if "--" not in argv or "--path" not in argv:
        sys.exit(f"stub godot: only the track rehearsal is stubbed, not {argv}")
    car, receipt = (Path(a) for a in argv[argv.index("--") + 1 :][:2])
    data = car.read_bytes()
    names = {node.get("name") for node in gltf(data).get("nodes", [])}
    missing = [
        role
        for role in ROLES
        if role not in names and not {role + "__Rim", role + "__Tire"} <= names
    ]
    if missing or "Body" not in names:
        sys.exit(f"stub godot: missing occurrences {missing + ['Body'] * ('Body' not in names)}")
    out = receipt.with_suffix(".json")
    out.write_text(
        json.dumps(
            {
                "edition": car.stem,
                "glb_sha256": hashlib.sha256(data).hexdigest(),
                "godot": "stub",
                "wheel_count": len(ROLES),
            },
            indent=2,
        )
        + "\n"
    )
    print(f"stub godot: {car.name} has a body and four wheel occurrences")


if __name__ == "__main__":
    main(sys.argv[1:])
