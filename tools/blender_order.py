"""Load an edition in Blender and send edited occurrence properties back to the shop.

blender -b -P tools/blender_order.py -- checkout PROJECT EDITION FILE.blend
blender -b FILE.blend -P tools/blender_order.py -- submit PROJECT REQUEST BRIEF
blender -b -P tools/blender_order.py -- compare OUTPUT PROJECT REQUEST
"""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

import bpy
from mathutils import Vector

ROOT = Path(__file__).resolve().parents[1]

def shop_binary():
    """BOTTY_SHOP_BIN, else the checkout's debug build, else botty-shop on PATH."""
    built = ROOT / "target/debug/botty-shop"
    if os.environ.get("BOTTY_SHOP_BIN"):
        return os.environ["BOTTY_SHOP_BIN"]
    return str(built) if built.exists() else shutil.which("botty-shop") or str(built)



def cli(project, *args):
    binary = shop_binary()
    return json.loads(subprocess.check_output([binary, "--project", project, "--json", *args]))


def checkout(args):
    if args.file.exists():
        raise ValueError("Choose a new scene file")
    edition = cli(args.project, "show", args.edition)["release"]
    cli(args.project, "stage", args.edition)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(args.project.resolve() / edition["glb"]))
    scene = bpy.context.scene
    scene["shop_candidate"] = edition["candidate"]
    scene["shop_edition"] = args.edition
    scene["shop_trim"] = edition["bom"]["trim"]
    scene["shop_finish"] = next(
        (
            k
            for k, v in json.loads((args.project / "botty.json").read_text())[
                "finishes"
            ].items()
            if v == edition["bom"]["finish"]
        ),
        "",
    )
    for role, selection in edition["bom"]["slots"].items():
        obj = scene.objects.get(role)
        if obj is None:
            raise ValueError("Missing imported occurrence " + role)
        obj["shop_occurrence"] = role
        obj["shop_fitted"] = selection["id"]
        obj["shop_select"] = selection["id"]
        obj["shop_origin"] = list(obj.matrix_world.translation)
        obj["shop_basis"] = list(v for row in obj.matrix_world.to_3x3() for v in row)
    bpy.ops.wm.save_as_mainfile(filepath=str(args.file.resolve()))


def submit(args):
    scene = bpy.context.scene
    baseline = scene["shop_candidate"]
    receipt = cli(args.project, "show", scene["shop_edition"])["release"]
    if receipt["candidate"] != baseline:
        raise ValueError("Scene belongs to a different edition")
    bom = receipt["bom"]
    objs = {}
    for obj in scene.objects:
        if "shop_occurrence" not in obj:
            continue
        role = obj["shop_occurrence"]
        if (
            role in objs
            or role not in bom["slots"]
            or obj["shop_fitted"] != bom["slots"][role]["id"]
        ):
            raise ValueError("Stale or duplicate occurrence: " + role)
        objs[role] = obj
    if objs.keys() != bom["slots"].keys():
        raise ValueError("A fitted occurrence is missing")
    catalog = json.loads((args.project / "botty.json").read_text())
    common = []
    for role, revision in bom.get("assemblies", {}).items():
        common += ["--set", role + "=" + revision]
    original = []
    proposed = []
    if bom["finish"] is not None:
        name = next(
            (k for k, v in catalog["finishes"].items() if v == bom["finish"]), None
        )
        if name is None:
            raise ValueError("The baseline finish is unavailable")
        original += ["--finish", name]
    picked = scene.get("shop_finish", None)
    if picked is None:
        proposed += original
    elif picked:
        if picked not in catalog["finishes"]:
            raise ValueError("Unknown scene finish")
        proposed += ["--finish", picked]
    target_finish = (
        catalog["finishes"].get(picked) if picked is not None else bom["finish"]
    )
    paint_changes = set()
    if target_finish != bom["finish"]:
        for finish in (target_finish, bom["finish"]):
            if finish:
                paint_changes.update(finish.get("roles", objs.keys()))
    for role, obj in sorted(objs.items()):
        selection = bom["slots"][role]
        revision = selection["id"]
        position = obj.matrix_world.translation
        delta = position - Vector(obj["shop_origin"])
        basis = [v for row in obj.matrix_world.to_3x3() for v in row]
        if any(
            abs(a - b) > 1e-5 for a, b in zip(basis, obj["shop_basis"], strict=True)
        ):
            raise ValueError(
                "Prepare rotated or scaled parts as supplier revisions: " + role
            )
        chosen = obj["shop_select"]
        original += ["--set", role + "=" + revision]
        proposed += ["--set", role + "=" + chosen]
        mount = selection.get("mount_m")
        if mount:
            original += ["--mount", role + "=" + ",".join(map(str, mount))]
        if delta.length > 1e-5:
            mount = [position.x, position.z, -position.y]
        if mount:
            proposed += ["--mount", role + "=" + ",".join(map(str, mount))]
        if chosen == revision and delta.length <= 1e-5 and role not in paint_changes:
            proposed += ["--preserve", role]
    cli(
        args.project,
        "request",
        args.request,
        baseline,
        args.brief,
        "--alternative",
        "retain",
        "--alternative",
        "scene",
    )
    for alternative, settings in [("retain", original), ("scene", proposed)]:
        name = args.request + "-" + alternative
        cli(
            args.project,
            "propose",
            bom["trim"],
            "--request",
            args.request,
            "--alternative",
            alternative,
            "--baseline",
            baseline,
            "--intent",
            args.brief,
            "--name",
            name,
            *common,
            *settings,
        )
        cli(args.project, "stage", name, "--to", name + ".glb")
    print(
        f"Proposed {args.request}-retain and {args.request}-scene for request {args.request}; "
        f"staged {args.request}-retain.glb and {args.request}-scene.glb in {args.project}"
    )


def compare(args):
    # Stage the newest candidate proposed for each alternative of the request.
    proposals = {
        p["alternative"]: p["candidate"]
        for p in cli(args.project, "show-request", args.request)["proposals"]
    }
    files = [
        args.project / cli(args.project, "stage", proposals[alternative])["glb"]
        for alternative in ("retain", "scene")
    ]
    # Same studio, canvas and camera for both inputs, framed on their union.
    points = []
    for glb in files:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=str(glb.resolve()))
        points.extend(
            obj.matrix_world @ Vector(p)
            for obj in bpy.context.scene.objects
            if obj.type == "MESH"
            for p in obj.bound_box
        )
    lo = Vector(tuple(min(v[k] for v in points) for k in range(3)))
    hi = Vector(tuple(max(v[k] for v in points) for k in range(3)))
    center = (lo + hi) / 2
    args.output.mkdir(parents=True)
    for label, glb in zip(("retain", "scene"), files, strict=True):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=str(glb.resolve()))
        sc = bpy.context.scene
        sc.render.engine = "CYCLES"
        sc.cycles.samples = 4
        sc.cycles.device = "CPU"
        world = bpy.data.worlds.new("Inspection studio")
        world.use_nodes = True
        world.node_tree.nodes.get("Background").inputs["Color"].default_value = (
            0.72,
            0.77,
            0.82,
            1,
        )
        world.node_tree.nodes.get("Background").inputs["Strength"].default_value = 0.60
        if args.lighting == "dusk":
            world.node_tree.nodes.get("Background").inputs["Color"].default_value = (
                0.32,
                0.22,
                0.37,
                1,
            )
            world.node_tree.nodes.get("Background").inputs[
                "Strength"
            ].default_value = 0.35
        sc.world = world
        for direction, energy in [((2, 1, 4), 420), ((-2, -1, 2), 160)]:
            bpy.ops.object.light_add(type="AREA", location=center + Vector(direction))
            lamp = bpy.context.object
            lamp.data.energy = energy * (0.52 if args.lighting == "dusk" else 1.0)
            if args.lighting == "dusk":
                lamp.data.color = (
                    (1.0, 0.60, 0.38) if direction[0] > 0 else (0.52, 0.66, 1.0)
                )
            lamp.data.shape = "DISK"
            lamp.data.size = 3
            lamp.rotation_euler = (
                (center - lamp.location).to_track_quat("-Z", "Y").to_euler()
            )
        bpy.ops.object.camera_add(location=center + Vector((4, 6, 3)))
        cam = bpy.context.object
        cam.rotation_euler = (center - cam.location).to_track_quat("-Z", "Y").to_euler()
        cam.data.type = "ORTHO"
        cam.data.ortho_scale = (hi - lo).length * 1.10
        sc.camera = cam
        sc.render.resolution_x = 720
        sc.render.resolution_y = 520
        sc.render.resolution_percentage = 100
        sc.render.filepath = str(args.output.resolve() / (label + ".png"))
        bpy.ops.render.render(write_still=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="action", required=True)
    load = sub.add_parser("checkout")
    load.add_argument("project", type=Path)
    load.add_argument("edition")
    load.add_argument("file", type=Path)
    send = sub.add_parser("submit")
    send.add_argument("project", type=Path)
    send.add_argument("request")
    send.add_argument("brief")
    images = sub.add_parser("compare")
    images.add_argument("--lighting", choices=("studio", "dusk"), default="studio")
    images.add_argument("output", type=Path)
    images.add_argument("project", type=Path)
    images.add_argument("request")
    args = p.parse_args(sys.argv[sys.argv.index("--") + 1 :])
    {"checkout": checkout, "submit": submit, "compare": compare}[args.action](args)
