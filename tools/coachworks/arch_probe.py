"""Measure actual tire/body triangle intersections at steering lock in Blender.

blender -b --factory-startup -P arch_probe.py -- CAR.glb [RESULT.json [CLOSEUP.png [LOCATOR.png]]]

Prints the front-left tire's intersections with the body at 18 degrees of lock and the
section directly above the hub. The optional paths save the full section and renders.
"""

import json
from pathlib import Path
import sys

import bpy
from bpy_extras.object_utils import world_to_camera_view
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree
from math import hypot, radians

source, *outputs = [Path(a).resolve() for a in sys.argv[sys.argv.index("--") + 1 :]]
dest, closeup, *locator = outputs + [None] * max(0, 2 - len(outputs))
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=str(source))


def triangles(role, transform):
    root = bpy.context.scene.objects[role]
    v = []
    f = []
    for obj in [root, *root.children_recursive]:
        if obj.type != "MESH":
            continue
        mesh = obj.data
        mesh.calc_loop_triangles()
        base = len(v)
        v.extend(transform @ obj.matrix_world @ p.co for p in mesh.vertices)
        f.extend(tuple(base + i for i in tri.vertices) for tri in mesh.loop_triangles)
    return v, f


pivot = bpy.context.scene.objects["WheelFL__Tire"].matrix_world.translation.copy()
turn = (
    Matrix.Translation(pivot)
    @ Matrix.Rotation(radians(18), 4, "Z")
    @ Matrix.Translation(-pivot)
)
bv, bf = triangles("Body", Matrix.Identity(4))
tire_vertices, tf = triangles("WheelFL__Tire", Matrix.Identity(4))
inner_radius = min(hypot(v.y - pivot.y, v.z - pivot.z) for v in tire_vertices)
tv = [turn @ v for v in tire_vertices]
body = BVHTree.FromPolygons(bv, bf, all_triangles=True)
tire = BVHTree.FromPolygons(tv, tf, all_triangles=True)
pairs = body.overlap(tire)

# Cut a vertical plane through the hub. At each station find the first
# underside of the body going up and the outer tread surface going down.
profile = []
for along_mm in range(-250, 251, 2):
    station = pivot + Vector((0, along_mm / 1000, 0))
    lower_body = body.ray_cast(station, (0, 0, 1))[0]
    upper_tire = tire.ray_cast(station + Vector((0, 0, 1)), (0, 0, -1))[0]
    if lower_body is None or upper_tire is None:
        raise ValueError(f"Section missed the body or tire at {along_mm} mm")
    profile.append(
        [along_mm, (lower_body.z - pivot.z) * 1000, (upper_tire.z - pivot.z) * 1000]
    )

result = {"intersections": len(pairs), "profile": profile, "inner_radius": inner_radius}
_, arch, crown = next(row for row in profile if row[0] == 0)
gap = "clearance" if arch > crown else "overlap"
print(
    f"{source.name}: {len(pairs)} intersecting triangle pairs at 18° lock; "
    f"arch {arch:.0f} mm, tire {crown:.0f} mm above the hub: {abs(arch - crown):.0f} mm {gap}"
)
if dest is None:
    sys.exit(0)
scene = bpy.context.scene
for role in ("WheelFL__Tire", "WheelFL__Rim"):
    root = scene.objects[role]
    root.matrix_world = turn @ root.matrix_world
bpy.context.view_layer.update()
bounds = [
    obj.matrix_world @ Vector(corner)
    for obj in scene.objects
    if obj.type == "MESH"
    for corner in obj.bound_box
]
center = Vector(
    [(min(v[i] for v in bounds) + max(v[i] for v in bounds)) / 2 for i in range(3)]
)
camera = bpy.data.cameras.new("Inspection camera")
scene.camera = bpy.data.objects.new(camera.name, camera)
scene.collection.objects.link(scene.camera)
eye = Vector((-1, 0.78, 0.50)).normalized()
scene.camera.location = center + eye * 10
scene.camera.rotation_euler = (-eye).to_track_quat("-Z", "Y").to_euler()
camera.type = "ORTHO"
camera.ortho_scale = 5.2
for material in bpy.data.materials:
    if material.node_tree:
        shader = next(
            (n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None
        )
        if shader:
            material.diffuse_color = shader.inputs["Base Color"].default_value
scene.render.engine = "BLENDER_WORKBENCH"
style = scene.display.shading
style.light = "STUDIO"
style.color_type = "MATERIAL"
style.show_shadows = True
style.show_cavity = True
style.cavity_type = "WORLD"
scene.render.film_transparent = True
scene.render.resolution_x, scene.render.resolution_y = 800, 510
scene.render.resolution_percentage = 100
scene.view_settings.exposure = 0.9
if locator:
    scene.render.filepath = str(locator[0])
    bpy.context.view_layer.update()
    hit = world_to_camera_view(scene, scene.camera, pivot)
    result["hub_uv"] = list(hit[:2])
    bpy.ops.render.render(write_still=True)
eye = Vector((-1, 0.24, 0.12)).normalized()
scene.camera.location = pivot + Vector((0, 0, 0.08)) + eye * 10
scene.camera.rotation_euler = (-eye).to_track_quat("-Z", "Y").to_euler()
camera.ortho_scale = 2.60
scene.render.resolution_x, scene.render.resolution_y = 900, 480
scene.render.filepath = str(closeup)
bpy.ops.render.render(write_still=True)
Path(dest).write_text(json.dumps(result))
