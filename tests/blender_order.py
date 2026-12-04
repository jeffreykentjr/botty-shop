"""Round-trip a renamed Blender occurrence and render two staged alternatives."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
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
    result = blender(scene, "-P", SCRIPT, "--", "submit", project, "touring", brief)
    choices = json.loads(
        next(s[6:] for s in result.splitlines() if s.startswith("ORDER "))
    )
    assert (
        choices["retain"]["sha256"] == baseline["sha256"] != choices["scene"]["sha256"]
    )
    change = json.loads(
        subprocess.check_output(
            [
                BIN,
                "--project",
                project,
                "compare",
                baseline["candidate"],
                choices["scene"]["candidate"],
            ]
        )
    )
    assert (
        "part:WheelRL__Rim" in change["changed"]
        and "part:WheelRL__Tire" not in change["changed"]
    )
    assert "part:Equipment__FrontAxle" not in change["changed"]
    files = [project / choices[n]["glb"] for n in ("retain", "scene")]
    blender("-P", SCRIPT, "--", "compare", "--lighting", "dusk", root / "views", *files)
    assert (root / "views/retain.png").read_bytes() != (
        root / "views/scene.png"
    ).read_bytes()
    subprocess.run(
        [
            BIN,
            "--project",
            project,
            "resolve-request",
            "touring",
            "scene",
            "maker",
            "accept",
            "touring-stage",
            "--candidate",
            choices["scene"]["candidate"],
        ],
        check=True,
        capture_output=True,
    )

    def handoff(scope):
        return json.loads(
            subprocess.check_output([BIN, "--project", project, "handoff", scope])
        )["choices"]

    assert not handoff("family")
    choice = handoff("touring-stage")[0]
    assert choice["brief"] == brief and choice["finish"]["to"]["material"] == "Alloy"
    assert choice["selected_parts"][0]["role"] == "Equipment__Cargo"
    print(
        "Renamed Blender object kept its occurrence. Both staged alternatives rendered under a shared camera."
    )
