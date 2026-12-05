"""Fit two supplier wheel sets to every fleet body and remeasure each installed hub."""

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
from fleet import car_names, prepare, WHEELS, KIT

BIN = os.getenv("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def measure(file):
    return json.loads(
        subprocess.check_output(
            ["node", ROOT / "geometry/worker.mjs"],
            input=json.dumps({"measure": str(file)}).encode(),
        )
    )["occurrences"]


with tempfile.TemporaryDirectory() as tmp:
    for name in car_names():
        p = Path(tmp) / name
        prepare(name, p, wheel_sets=True)
        keys.trust(p)
        reference = measure(KIT / "editions" / (name + ".glb"))
        digests = set()
        for design in ("racing", "truck"):
            args = [
                v
                for role in WHEELS.values()
                for v in ("--set", f"{role}={name}.{design}-{role.lower()}@1")
            ]
            cand = json.loads(
                subprocess.check_output([BIN, "--project", p, "--json", "propose", name, *args])
            )
            staged = json.loads(
                subprocess.check_output(
                    [BIN, "--project", p, "--json", "stage", cand["candidate"]]
                )
            )
            digests.add(staged["sha256"])
            actual = measure(p / staged["glb"])
            for role in WHEELS.values():
                for key in ("pivot_m", "min_m", "max_m"):
                    assert (
                        max(
                            abs(a - b)
                            for a, b in zip(
                                reference[role][key], actual[role][key], strict=True
                            )
                        )
                        < 0.001
                    ), (name, design, role, key)
        assert len(digests) == 2
    print(
        f"Both alternative wheel sets fitted and measured at four hubs on all {len(car_names())} supplier editions."
    )
