"""Offline tests for demos/godot/inspections/run.py.

The runner is copied into a scratch repository with stand-in GLBs and run
against a fake Godot that records each call and writes the files a real
import and inspection would. Set GODOT_RUNNER to test another copy of the
runner, for example ``GODOT_RUNNER=demos/godot/inspections/run.sh``.

    python3 tests/test_godot_inspections.py
"""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest

ROOT = Path(__file__).resolve().parents[1]
PROOF = "demos/godot/inspections"
ASSETS = ("street-v1", "rally-v1", "rally-v2")
SOURCE = "evidence/cars"
PNG_DEST = "evidence/inspections"
JSON_DEST = "evidence/inspections/godot.json"

FAKE_GODOT = textwrap.dedent(
    """\
    #!{python}
    import json, os, sys
    from pathlib import Path
    argv = sys.argv[1:]
    project = Path(argv[argv.index("--path") + 1])
    with open(os.environ["FAKE_GODOT_LOG"], "a") as log:
        log.write(json.dumps({{"argv": argv, "files": sorted(
            str(p.relative_to(project)) for p in project.rglob("*"))}}) + "\\n")
    if "--import" in argv:
        skip = os.environ.get("FAKE_GODOT_SKIP_IMPORT")
        for glb in (project / "assets").glob("*.glb"):
            if glb.stem != skip:
                Path(f"{{glb}}.import").write_text("[remap]\\n")
    else:
        out = Path(argv[argv.index("--out") + 1])
        if not os.environ.get("FAKE_GODOT_NO_EVIDENCE"):
            (out / "evidence.json").write_text('{{"errors": []}}\\n')
        for name in os.environ.get("FAKE_GODOT_PNGS", "godot-a.png godot-b.png").split():
            (out / name).write_bytes(b"png " + name.encode())
    sys.exit(int(os.environ.get("FAKE_GODOT_EXIT", "0")))
    """
)


class GodotInspectionTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        base = Path(self.tmp.name)
        self.repo = base / "repo"
        proof = self.repo / PROOF
        proof.mkdir(parents=True)
        runner = Path(os.environ.get("GODOT_RUNNER", ROOT / PROOF / "run.py"))
        if not runner.is_absolute():
            runner = ROOT / runner
        for name in ("project.godot", "proof.gd", "proof.tscn"):
            shutil.copyfile(ROOT / PROOF / name, proof / name)
        self.runner = proof / runner.name
        shutil.copyfile(runner, self.runner)
        (self.repo / SOURCE).mkdir(parents=True, exist_ok=True)
        for asset in ASSETS:
            (self.repo / SOURCE / f"{asset}.glb").write_bytes(b"glb " + asset.encode())
        (self.repo / PNG_DEST).mkdir(parents=True, exist_ok=True)
        godot = base / "godot"
        godot.write_text(FAKE_GODOT.format(python=sys.executable))
        godot.chmod(0o755)
        self.log = base / "godot.jsonl"
        self.env = {**os.environ, "GODOT_BIN": str(godot), "FAKE_GODOT_LOG": str(self.log)}
        self.env.pop("GODOT_DISPLAY_DRIVER", None)

    def tearDown(self):
        self.tmp.cleanup()

    def run_proof(self, **env):
        interpreter = "bash" if self.runner.suffix == ".sh" else sys.executable
        return subprocess.run([interpreter, str(self.runner)], cwd=self.repo,
                              env={**self.env, **env}, capture_output=True, text=True)

    def calls(self):
        return [json.loads(line) for line in self.log.read_text().splitlines()]

    def project_of(self, call):
        return Path(call["argv"][call["argv"].index("--path") + 1])

    def outputs(self):
        pngs = sorted(p.name for p in (self.repo / PNG_DEST).glob("godot-*.png"))
        return pngs, (self.repo / JSON_DEST).exists()

    def test_imports_then_inspects_and_copies_results(self):
        run = self.run_proof()
        self.assertEqual(run.returncode, 0, run.stderr)
        first, second = self.calls()
        project = self.project_of(first)
        self.assertEqual(first["argv"], ["--headless", "--audio-driver", "Dummy",
                                         "--path", str(project), "--import"])
        self.assertEqual(first["files"], sorted(
            ["assets", "project.godot", "proof.gd", "proof.tscn",
             *(f"assets/{a}.glb" for a in ASSETS)]))
        self.assertEqual(second["argv"], ["--audio-driver", "Dummy", "--path", str(project),
                                          "--", "--out", str(project.parent / "results")])
        self.assertEqual(self.outputs(), (["godot-a.png", "godot-b.png"], True))
        self.assertEqual((self.repo / JSON_DEST).read_text(), '{"errors": []}\n')
        self.assertFalse(project.parent.exists(), "scratch directory left behind")

    def test_display_driver_is_passed_to_the_inspection_only(self):
        self.run_proof(GODOT_DISPLAY_DRIVER="wayland")
        first, second = self.calls()
        self.assertNotIn("--display-driver", first["argv"])
        self.assertEqual(second["argv"][:4], ["--display-driver", "wayland", "--audio-driver", "Dummy"])

    def test_missing_import_stops_before_inspection(self):
        run = self.run_proof(FAKE_GODOT_SKIP_IMPORT=ASSETS[-1])
        self.assertNotEqual(run.returncode, 0)
        self.assertEqual(len(self.calls()), 1)
        self.assertEqual(self.outputs(), ([], False))

    def test_godot_failure_exit_code_is_returned(self):
        run = self.run_proof(FAKE_GODOT_EXIT="3")
        self.assertEqual(run.returncode, 3)
        self.assertEqual(len(self.calls()), 1)
        self.assertEqual(self.outputs(), ([], False))

    def test_missing_evidence_copies_nothing(self):
        run = self.run_proof(FAKE_GODOT_NO_EVIDENCE="1")
        self.assertNotEqual(run.returncode, 0)
        self.assertEqual(self.outputs(), ([], False))

    def test_no_screenshots_fails_without_writing_evidence(self):
        run = self.run_proof(FAKE_GODOT_PNGS="")
        self.assertNotEqual(run.returncode, 0)
        self.assertEqual(self.outputs(), ([], False))

    def test_missing_asset_fails_before_godot_runs(self):
        (self.repo / SOURCE / f"{ASSETS[0]}.glb").unlink()
        run = self.run_proof()
        self.assertNotEqual(run.returncode, 0)
        self.assertFalse(self.log.exists())


if __name__ == "__main__":
    unittest.main()
