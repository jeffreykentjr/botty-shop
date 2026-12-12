"""Offline tests for the tracked pre-commit hook (.githooks/pre-commit).

Fake ``uv`` and ``python3`` commands on PATH record how the hook calls the
staged spelling and prose checks. The hook itself runs under this Python (or
``sh`` for a shell hook), so the fake ``python3`` sees only the hook's call.

    python3 tests/test_pre_commit.py
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import textwrap
import unittest

ROOT = Path(__file__).resolve().parents[1]
HOOK = Path(os.environ.get("PRE_COMMIT_HOOK", ROOT / ".githooks" / "pre-commit"))

FAKE = textwrap.dedent(
    """\
    #!{python}
    import json, os, sys
    name = os.path.basename(sys.argv[0])
    with open(os.environ["FAKE_LOG"], "a") as log:
        log.write(json.dumps({{"command": name, "argv": sys.argv[1:], "cwd": os.getcwd()}}) + "\\n")
    print(name + " ran")
    sys.exit(int(os.environ.get("FAKE_EXIT_" + name.upper(), "0")))
    """
)


class PreCommitTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        base = Path(self.tmp.name)
        bindir = base / "bin"
        bindir.mkdir()
        for name in ("uv", "python3"):
            fake = bindir / name
            fake.write_text(FAKE.format(python=sys.executable))
            fake.chmod(0o755)
        self.work = base / "work"
        self.work.mkdir()
        self.log = base / "log.jsonl"
        self.env = {**os.environ, "PATH": f"{bindir}{os.pathsep}{os.environ['PATH']}",
                    "FAKE_LOG": str(self.log)}

    def tearDown(self):
        self.tmp.cleanup()

    def hook(self, **env):
        shebang = HOOK.read_text().splitlines()[0]
        interpreter = sys.executable if "python" in shebang else "sh"
        return subprocess.run([interpreter, str(HOOK)], cwd=self.work, env={**self.env, **env},
                              capture_output=True, text=True)

    def calls(self):
        if not self.log.exists():
            return []
        return [(c["command"], c["argv"], os.path.realpath(c["cwd"]))
                for c in map(json.loads, self.log.read_text().splitlines())]

    def test_runs_spelling_then_prose_on_staged_files(self):
        run = self.hook()
        self.assertEqual(run.returncode, 0, run.stderr)
        here = os.path.realpath(self.work)
        self.assertEqual(self.calls(), [
            ("uv", ["run", "tools/check_english.py", "--staged"], here),
            ("python3", ["tools/check_prose.py", "--staged", "--quiet"], here),
        ])
        self.assertEqual(run.stdout, "uv ran\npython3 ran\n")

    def test_spelling_failure_stops_the_hook(self):
        run = self.hook(FAKE_EXIT_UV="4")
        self.assertEqual(run.returncode, 4)
        self.assertEqual([c[0] for c in self.calls()], ["uv"])

    def test_prose_failure_is_the_hook_status(self):
        run = self.hook(FAKE_EXIT_PYTHON3="5")
        self.assertEqual(run.returncode, 5)
        self.assertEqual([c[0] for c in self.calls()], ["uv", "python3"])


if __name__ == "__main__":
    unittest.main()
