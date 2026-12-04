"""Build the four bounded study fixtures. See README.md for the Blender command."""

import argparse
import csv
import hashlib
import json
import sys
from dataclasses import dataclass
from pathlib import Path

import bpy
from mathutils import Vector


HERE = Path(__file__).resolve().parent
OUTPUT = HERE / "prepared"
SOURCE = {
    "v1": ("cars.blend", "1cecb9747ad08f8e1addae5cc4349977ce7d83aea604b3efab6946adac3891b7"),
    "v2": ("cars_0.blend", "6bbf9ed866bd08b4020e50b09c11a77c5c64a44e95f2746bf8105cd6faba1e2e"),
}
# Physical identities for this study. The front interface is shared across both trims.
PARTS = {
    "front/stock": ("front", "v1", ["front.001"]),
    "front/replacement": ("front", "v2", ["front.006"]),
    "body/street": ("body", "v1", ["car_base.001", "mid.002", "back.002"]),
    "body/rally": ("body", "v1", ["car_base.003", "mid.001", "back.001"]),
}
WHEELS = {
    "WheelFL": "wheel_front_left", "WheelFR": "wheel_front_right",
    "WheelRL": "wheel_back_left", "WheelRR": "wheel_back_right",
}
for role, source_name in WHEELS.items():
    PARTS["wheel/" + role] = ("wheel", "v1", [source_name])

SCALE = 0.42
TRIM_PAINT = {"street": (0.025, 0.34, 0.42), "rally": (0.91, 0.22, 0.035)}
SURFACES = {
    "FrontEnamel": ((0.17, 0.23, 0.26), 0.53, 0.33),
    "Trim": ((0.032, 0.045, 0.057), 0.28, 0.44),
    "Alloy": ((0.52, 0.61, 0.65), 0.72, 0.29),
    "Glass": ((0.045, 0.15, 0.22), 0.36, 0.17),
    "Tyre": ((0.018, 0.021, 0.026), 0.0, 0.86),
    "Headlamp": ((0.92, 0.93, 0.82), 0.15, 0.17),
    "Indicator": ((0.98, 0.37, 0.023), 0.1, 0.23),
    "Taillamp": ((0.65, 0.023, 0.014), 0.12, 0.2),
}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


@dataclass
class Piece:
    points: list
    faces: list
    slots: list
    smooth: list


def read_piece(obj):
    """Evaluate authored mirrors/subdivision and bake the source object transform."""
    obj.hide_set(False)
    depsgraph = bpy.context.evaluated_depsgraph_get()
    evaluated = obj.evaluated_get(depsgraph)
    mesh = evaluated.to_mesh()
    matrix = evaluated.matrix_world
    coords = [matrix @ v.co for v in mesh.vertices]
    # Turn the source car around Z, center its 7-unit wheelbase, lift tires to ground.
    points = [Vector((-p.x, 3.5 - p.y, p.z + 1)) * SCALE for p in coords]
    faces = [list(p.vertices) for p in mesh.polygons]
    if matrix.to_3x3().determinant() < 0:
        faces = [list(reversed(face)) for face in faces]
    slots = [mesh.materials[p.material_index].name.split(".")[0] for p in mesh.polygons]
    smooth = [p.use_smooth for p in mesh.polygons]
    evaluated.to_mesh_clear()
    return Piece(points, faces, slots, smooth)


def read_sources(source_dir):
    pieces = {}
    for revision, (filename, expected) in SOURCE.items():
        path = source_dir / filename
        if digest(path) != expected:
            raise ValueError("Source hash mismatch for " + filename)
        bpy.ops.wm.open_mainfile(filepath=str(path))
        for collection in bpy.data.collections:
            collection.hide_viewport = False
        for kind, source_revision, names in PARTS.values():
            if revision != source_revision:
                continue
            for name in names:
                obj = bpy.data.objects[name]
                pieces[revision, name] = read_piece(obj)
    return pieces


def material_for(role, name):
    if name == "wheel":
        return "Tyre" if role.startswith("Wheel") else ("FrontEnamel" if role == "Front" else "BodyPaint")
    if name == "alt":
        return "Alloy" if role.startswith("Wheel") else "Trim"
    return {"alt2": "Alloy", "lights": "Headlamp", "lights_direction": "Indicator",
            "lights_back": "Taillamp", "window": "Glass"}[name]


def material(name, trim):
    if mat := bpy.data.materials.get(name):
        return mat
    color, metallic, roughness = ((TRIM_PAINT[trim], 0.53, 0.32)
                                   if name == "BodyPaint" else SURFACES[name])
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    mat.diffuse_color = (*color, 1)
    shader = mat.node_tree.nodes.get("Principled BSDF")
    shader.inputs["Base Color"].default_value = (*color, 1)
    shader.inputs["Metallic"].default_value = metallic
    shader.inputs["Roughness"].default_value = roughness
    return mat


def validate(parts):
    expected = {"Body": "body", "Front": "front", **dict.fromkeys(WHEELS, "wheel")}
    if set(parts) != set(expected):
        raise ValueError("Unexpected occurrence set")
    for role, kind in expected.items():
        actual = PARTS[parts[role]][0]
        if actual != kind:
            raise ValueError(f"{role} requires {kind}, received {actual} ({parts[role]})")


def make_occurrence(role, part, pieces, trim, offset):
    kind, rev, names = PARTS[part]
    points, faces, slots, smooth = [], [], [], []
    for name in names:
        piece = pieces[rev, name]
        faces.extend([[len(points) + i for i in face] for face in piece.faces])
        points.extend(piece.points)
        slots.extend(material_for(role, label) for label in piece.slots)
        smooth.extend(piece.smooth)
    origin = Vector((0, 0, 0))
    if kind == "wheel":
        # The stock four demo wheels are already mounted. Centre the pivot on geometry.
        origin = Vector([(min(v[i] for v in points) + max(v[i] for v in points)) / 2 for i in range(3)])
    mesh = bpy.data.meshes.new(role)
    mesh.from_pydata([v - origin for v in points], [], faces)
    labels = list(dict.fromkeys(slots))
    for label in labels:
        mesh.materials.append(material(label, trim))
    for poly, slot, shade in zip(mesh.polygons, slots, smooth, strict=True):
        poly.material_index = labels.index(slot)
        poly.use_smooth = shade
    mesh.update()
    obj = bpy.data.objects.new(role, mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj.location = origin
    if role == "WheelFL":
        obj.location.x += offset
    x, y, z = obj.location
    return {"role": role, "part": part, "translation_m": [round(v, 6) for v in (x, z, -y)]}


def sheet_cases(rows):
    cases = []
    for row in rows:
        label, trim, front = row["fixture"], row["trim"], row["front_part"]
        offset = float(row["front_left_offset_m"])
        parts = {"Body": "body/" + trim, "Front": front, **{role: "wheel/" + role for role in WHEELS}}
        validate(parts)
        if Path(label).name != label or not label:
            raise ValueError("Fixture must be a filename")
        cases.append((label, trim, parts, offset))
    return cases


def build(pieces, target, cases):
    records = []
    for label, trim, parts, offset in cases:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        occurrences = [make_occurrence(role, part, pieces, trim, offset) for role, part in parts.items()]
        path = target / (label + ".glb")
        bpy.ops.export_scene.gltf(filepath=str(path), export_format="GLB", export_yup=True,
                                  export_cameras=False, export_lights=False, export_animations=False)
        records.append({"fixture": label, "sha256": digest(path), "occurrences": occurrences,
                        "status": "rejected synthetic candidate" if offset else "synthetic baseline",
                        "paint_role": {"node": "Body", "material": "BodyPaint"}})
    return records


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("source_dir", type=Path)
    parser.add_argument("--out", type=Path, default=OUTPUT)
    parser.add_argument("--sheet", type=Path, default=HERE / "trims.csv")
    parser.add_argument("--record", type=Path, default=HERE / "assemblies.json")
    opts = parser.parse_args(sys.argv[sys.argv.index("--") + 1:])
    bad = {"Body": "body/street", "Front": "wheel/WheelFL", **{role: "wheel/" + role for role in WHEELS}}
    try:
        validate(bad)
    except ValueError as exc:
        rejection = str(exc)
    else:
        raise AssertionError("Wrong-kind front should have failed before export")
    with opts.sheet.open(newline="") as sheet:
        cases = sheet_cases(csv.DictReader(sheet))
    pieces = read_sources(opts.source_dir)
    opts.out.mkdir(parents=True, exist_ok=True)
    assemblies = build(pieces, opts.out, cases)
    report = {
        "study": "Synthetic fits and paint bindings derived from DemonioPuerto's Modular car pack",
        "source": "https://opengameart.org/content/modular-car", "license": "CC0-1.0",
        "blender": bpy.app.version_string,
        "sources": {r: {"url": "https://opengameart.org/sites/default/files/" + n, "sha256": h}
                    for r, (n, h) in SOURCE.items()},
        "parts": {p: {"kind": k, "source_revision": r, "objects": n} for p, (k, r, n) in PARTS.items()},
        "coordinates": "glTF metres, +Y up, -Z forward, -X left; wheel hubs rotate about local X",
        "negative_check_before_export": rejection, "assemblies": assemblies,
    }
    opts.record.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
