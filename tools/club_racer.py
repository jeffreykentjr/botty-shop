"""Release the second supplier's car and independently inspect its embedded palette and hubs."""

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



def run(record=False):
    with tempfile.TemporaryDirectory() as tmp:
        project = Path(tmp) / "shop"
        shutil.copytree(
            ROOT / "kits/kenney", project, ignore=shutil.ignore_patterns(".botty-shop")
        )
        keys.isolate()
        keys.trust(project, binary=shop_binary())

        def cli(*args, ok=True):
            result = subprocess.run(
                [
                    shop_binary(),
                    "--project",
                    project,
                    "--json",
                    *args,
                ],
                capture_output=True,
                text=True,
            )
            if not ok:
                assert result.returncode, result.stdout
                return json.loads(result.stdout)
            assert result.returncode == 0, result.stderr
            return json.loads(result.stdout)

        texture = project / "Textures/colormap.png"
        palette = texture.read_bytes()
        texture.unlink()
        refused = cli("propose", "race", ok=False)
        assert refused["code"] == "preflight", refused
        assert refused["violations"][0]["path"] == "pins.Textures/colormap.png", refused
        texture.write_bytes(palette)
        cli(
            "propose",
            "race",
            "--intent",
            "Normalize supplier frame and deliver the club racer with its palette",
            "--name",
            "club-racer",
        )
        receipt = cli("publish", "club-racer")
        path = project / receipt["glb"]
        data = path.read_bytes()
        length = struct.unpack_from("<I", data, 12)[0]
        model = json.loads(data[20 : 20 + length])
        image = model["images"][0]
        assert "uri" not in image
        view = model["bufferViews"][image["bufferView"]]
        start = 28 + length + view.get("byteOffset", 0)
        assert data[start : start + view["byteLength"]] == palette
        nodes = {n["name"]: n for n in model["nodes"]}
        hubs = {
            name: nodes[name]["translation"]
            for name in ["WheelFL", "WheelFR", "WheelRL", "WheelRR"]
        }
        assert (
            hubs["WheelFL"][0] < hubs["WheelFR"][0]
            and hubs["WheelFL"][2] < hubs["WheelRL"][2]
        )
        texture.unlink()
        assert list(cli("inspect", receipt["glb"])["files"]) == [receipt["glb"]]
        if record:
            (ROOT / "evidence/cars/club-racer.glb").write_bytes(data)
            (ROOT / "evidence/kenney.json").write_text(
                json.dumps(
                    dict(
                        release=receipt,
                        hubs=hubs,
                        embedded_palette_sha256=hashlib.sha256(palette).hexdigest(),
                    ),
                    indent=2,
                )
                + "\n"
            )
        else:
            assert data == (ROOT / "evidence/cars/club-racer.glb").read_bytes()
        print("Club racer: four normalized hubs and a byte-identical embedded palette.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--record", action="store_true")
    run(parser.parse_args().record)
