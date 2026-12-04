"""Decode the modular delivery primitives with the Python standard library."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import struct

ROOT = Path(__file__).resolve().parents[1]
COMPONENTS = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
WIDTHS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def inspect(path):
    data = path.read_bytes()
    assert struct.unpack_from("<4sII", data) == (b"glTF", 2, len(data))
    length = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20 : 20 + length])
    binary = memoryview(data)[28 + length :]

    def accessor(index):
        a = doc["accessors"][index]
        view = doc["bufferViews"][a["bufferView"]]
        fmt = struct.Struct("<" + COMPONENTS[a["componentType"]] * WIDTHS[a["type"]])
        stride = view.get("byteStride", fmt.size)
        start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
        for i in range(a["count"]):
            yield fmt.unpack_from(binary, start + i * stride)

    low = [math.inf] * 3
    high = [-math.inf] * 3
    triangles = 0
    mounts, parts = {}, {}
    for idx in doc["scenes"][doc["scene"]]["nodes"]:
        node = doc["nodes"][idx]
        assert "children" not in node and "matrix" not in node
        assert node.get("rotation", [0, 0, 0, 1]) == [0, 0, 0, 1] and node.get(
            "scale", [1, 1, 1]
        ) == [1, 1, 1]
        role = node["name"]
        mounts[role] = node.get("translation", [0, 0, 0])
        signature = hashlib.sha256()
        for primitive in doc["meshes"][node["mesh"]]["primitives"]:
            assert primitive.get("mode", 4) == 4
            for xyz in accessor(primitive["attributes"]["POSITION"]):
                for axis, x in enumerate(xyz):
                    world = x + mounts[role][axis]
                    low[axis] = min(low[axis], world)
                    high[axis] = max(high[axis], world)
            triangles += doc["accessors"][primitive["indices"]]["count"] // 3
            fields = dict(primitive["attributes"], indices=primitive["indices"])
            for name, index in sorted(fields.items()):
                signature.update(name.encode())
                for row in accessor(index):
                    signature.update(struct.pack("<" + "d" * len(row), *row))
            signature.update(
                json.dumps(
                    doc["materials"][primitive["material"]], sort_keys=True
                ).encode()
            )
        parts[role] = signature.hexdigest()
    return dict(
        sha256=hashlib.sha256(data).hexdigest(),
        triangles=triangles,
        dimensions_m=[round(b - a, 6) for a, b in zip(low, high, strict=True)],
        parts=parts,
        mounts=mounts,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--record", action="store_true")
    record = parser.parse_args().record
    cars = {
        name: inspect(ROOT / "evidence/cars" / f"{name}.glb")
        for name in ("street-v1", "rally-v1", "rally-v2", "rally-offset")
    }

    def changed(a, b, field):
        return {
            role
            for role, value in cars[a][field].items()
            if cars[b][field][role] != value
        }

    assert changed("street-v1", "rally-v1", "parts") == {"Body"}
    assert changed("rally-v1", "rally-v2", "parts") == {"Front"}
    assert changed("rally-v1", "rally-v2", "mounts") == set()
    assert changed("rally-v2", "rally-offset", "parts") == set()
    assert changed("rally-v2", "rally-offset", "mounts") == {"WheelFL"}
    assert math.isclose(
        cars["rally-v2"]["mounts"]["WheelFL"][0]
        - cars["rally-offset"]["mounts"]["WheelFL"][0],
        0.55,
        abs_tol=0.00001,
    )
    path = ROOT / "evidence/geometry.json"
    if record:
        path.write_text(json.dumps(cars, indent=2) + "\n")
    else:
        assert json.loads(path.read_text()) == cars
    for name, car in cars.items():
        print(name, car["triangles"], "triangles", car["dimensions_m"], "meters")


if __name__ == "__main__":
    main()
