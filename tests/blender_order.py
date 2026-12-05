"""Round-trip a renamed Blender occurrence and render two staged alternatives."""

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
from coachworks import prepare
from fleet import release

SCRIPT = ROOT / "tools/blender_order.py"
BLENDER = os.getenv("BLENDER_BIN", "blender")
BIN = os.getenv("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def blender(*args):
    call = subprocess.run(
        [
            BLENDER,
            "-b",
            "--factory-startup",
            "--threads",
            "2",
            "--python-exit-code",
            "1",
            *args,
        ],
        capture_output=True,
        text=True,
    )
    assert call.returncode == 0, call.stdout[-2500:] + call.stderr[-1300:]
    return call.stdout


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    project = root / "project"
    out = root / "editions"
    out.mkdir()
    prepare("panel-van", project)
    keys.trust(project)
    baseline = release("panel-van", project, out)
    scene = root / "work.blend"
    blender("-P", SCRIPT, "--", "checkout", project, "panel-van", scene)
    expr = """import bpy
o=next(o for o in bpy.context.scene.objects if o.get('shop_occurrence')=='Equipment__Cargo')
o.name='Long ladder for the weekend'
o['shop_select']='cargo.extension-ladder@1'
bpy.context.scene['shop_finish']='white-rims@1'
bpy.ops.wm.save_as_mainfile(filepath=bpy.data.filepath)
"""
    blender(scene, "--python-expr", expr)
    brief = "Try the longer ladder on the panel van for the touring stage"
    blender(scene, "-P", SCRIPT, "--", "submit", project, "touring", brief)

    def cli(*args):
        return json.loads(subprocess.check_output([BIN, "--project", project, "--json", *args]))

    choices = {p["alternative"]: p for p in cli("show-request", "touring")["proposals"]}
    assert (
        choices["retain"]["sha256"] == baseline["sha256"] != choices["scene"]["sha256"]
    )
    assert (project / "touring-scene.glb").exists()
    change = cli("compare", "panel-van", "touring-scene")
    assert (
        "part:WheelRL__Rim" in change["changed"]
        and "part:WheelRL__Tire" not in change["changed"]
    )
    assert "part:Equipment__FrontAxle" not in change["changed"]
    blender("-P", SCRIPT, "--", "compare", "--lighting", "dusk", root / "views", project, "touring")
    assert (root / "views/retain.png").read_bytes() != (
        root / "views/scene.png"
    ).read_bytes()
    accepted = cli("resolve-request", "touring", "scene", "maker", "accept", "touring-stage")
    assert accepted["candidate"] == choices["scene"]["candidate"]

    def handoff(scope):
        return cli("handoff", scope)["choices"]

    assert not handoff("family")
    choice = handoff("touring-stage")[0]
    assert choice["brief"] == brief and choice["finish"]["to"]["material"] == "Alloy"
    assert choice["selected_parts"][0]["role"] == "Equipment__Cargo"
    print(
        "Renamed Blender object kept its occurrence. Both staged alternatives rendered under a shared camera."
    )
