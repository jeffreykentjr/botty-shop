#!/usr/bin/env python3
"""Inspect the released cars in Godot and copy the results into evidence/inspections.

    GODOT_BIN=/path/to/godot python3 demos/godot/inspections/run.py

The project and the GLBs are copied into a scratch directory, so Godot's
import database never touches the repository. Godot imports them headless,
then runs proof.tscn, which writes godot-*.png and evidence.json. Only a
completed run is copied back: the PNGs to evidence/inspections/ and
evidence.json to evidence/inspections/godot.json. Set GODOT_DISPLAY_DRIVER
(for example ``wayland``) to choose the inspection's display driver. A failed
Godot call exits with Godot's status; a missing output exits 1.
"""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

PROOF = Path(__file__).resolve().parent
ROOT = PROOF.parents[2]
ASSETS = ("street-v1", "rally-v1", "rally-v2")
SOURCE = ROOT / "evidence" / "cars"
DEST = ROOT / "evidence" / "inspections"


class Failed(Exception):
    def __init__(self, status: int, message: str = "") -> None:
        super().__init__(message)
        self.status = status


def godot(*args: str) -> None:
    status = subprocess.run([os.environ.get("GODOT_BIN") or "godot", *args]).returncode
    if status:
        raise Failed(status)


def nonempty(path: Path) -> None:
    if not path.is_file() or path.stat().st_size == 0:
        raise Failed(1, f"run.py: {path.name} is missing or empty")


def inspect(work: Path) -> None:
    project, results = work / "project", work / "results"
    (project / "assets").mkdir(parents=True)
    results.mkdir()
    for name in ("project.godot", "proof.gd", "proof.tscn"):
        shutil.copy(PROOF / name, project)
    for asset in ASSETS:
        shutil.copy(SOURCE / f"{asset}.glb", project / "assets")
    godot("--headless", "--audio-driver", "Dummy", "--path", str(project), "--import")
    for asset in ASSETS:
        nonempty(project / "assets" / f"{asset}.glb.import")
    driver = os.environ.get("GODOT_DISPLAY_DRIVER")
    display = ["--display-driver", driver] if driver else []
    godot(*display, "--audio-driver", "Dummy", "--path", str(project), "--", "--out", str(results))
    nonempty(results / "evidence.json")
    shots = sorted(results.glob("godot-*.png"))
    if not shots:
        raise Failed(1, "run.py: Godot wrote no godot-*.png")
    for shot in shots:
        shutil.copy(shot, DEST)
    shutil.copy(results / "evidence.json", DEST / "godot.json")


def main(argv: list[str]) -> int:
    argparse.ArgumentParser(
        description=__doc__.split("\n\n")[0],
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=__doc__.split("\n\n", 1)[1],
    ).parse_args(argv)
    try:
        with tempfile.TemporaryDirectory() as work:
            inspect(Path(work))
    except Failed as failure:
        if str(failure):
            print(failure, file=sys.stderr)
        return failure.status
    except OSError as error:
        print(f"run.py: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
