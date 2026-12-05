"""Replay the weakened race model's counterexample, then race two real clients for an edition."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from threading import Barrier

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))
design = json.loads((ROOT / "evidence/verification/design.json").read_text())
receipt = design["EditionRace"]["without_guard"]
assert receipt["verdict"] == "fails", receipt["verdict"]
assert receipt["trace"]["ending"]["name"] == "Safe"
trace = receipt["trace"]["states"]


def project(p):
    """A fresh project whose two writers hold accepted, live engine inspections."""
    command = [BIN, "--project", p]

    def cli(*args, fail=None):
        q = subprocess.run([*command, "--json", *args], text=True, capture_output=True)
        assert bool(q.returncode) == bool(fail), (args, q.stderr)
        result = json.loads(q.stdout)
        if fail:
            assert result["code"] == fail, (args, result)
        return result

    def publish(candidate, name, mcp):
        """Publish over the CLI or MCP: None on success, else the error code."""
        if not mcp:
            q = subprocess.run(
                [*command, "--json", "publish", candidate, name], capture_output=True, text=True
            )
            return json.loads(q.stdout)["code"] if q.returncode else None
        msg = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "publish",
                "arguments": {"candidate": candidate, "edition": name},
            },
        }
        q = subprocess.check_output(
            [*command, "mcp"], text=True, input=json.dumps(msg) + "\n"
        )
        result = json.loads(q)["result"]
        return result["structuredContent"]["code"] if result["isError"] else None

    cli("init")
    keys.trust(p, "tester", "reviewer")
    assert cli("policy", "--unrequire", "WheelFL.fit")["required"] == ["car.engine"]
    writers = {}
    for writer, trim in (("first", "rally"), ("second", "street")):
        cli("propose", trim, "--name", writer)
        cli("evidence", writer, "car.engine", "tester", "Loaded both bindings", "--label", "drive")
        cli("decide", writer, "car.engine", "reviewer", "accept", "Drive OK", "--support", "drive")
        writers[writer] = (writer, writer + "/drive")
    return cli, publish, writers


def replay(p):
    """Map each model action to the service call it abstracts.

    Claim reads coverage as a writer preparing to publish, Withdraw withdraws
    the inspection both writers prepared from, and Commit publishes. A Commit
    must succeed exactly when the real guard (live, preview, waiver) holds in
    the state before it, so the commit that broke Safe in the weakened model is
    refused here.
    """
    cli, publish, writers = project(p)
    refused = 0
    for before, after in zip(trace, trace[1:]):
        action = after["action"]["name"]
        b, a = before["values"], after["values"]
        if action == "Claim":
            for w in set(a["waiting"]["set"]) - set(b["waiting"]["set"]):
                scopes = cli("coverage", writers[w][0])["scopes"]
                assert [s["status"] for s in scopes] == ["covered"], scopes
        elif action == "Withdraw":
            for _, obs in writers.values():
                cli("withdraw", obs, "reviewer", "Source capture withdrawn")
        elif action == "Commit":
            w = a["winner"]
            guard = b["live"] and b["preview"] and b["waiver"]
            code = publish(writers[w][0], "series", w == "second")
            assert (code is None) == guard, (w, b, code)
            assert code in (None, "release-blocked"), code
            refused += code is not None
        else:
            raise AssertionError(f"unmapped model action {action}")
    assert refused == 1
    assert not (p / ".botty-shop/exports/series.glb").exists()
    cli("history", "series", fail="unknown-handle")


def race(p):
    cli, publish, writers = project(p)
    candidates = list(writers.values())
    gate = Barrier(2)

    def attempt(i):
        gate.wait()
        return publish(candidates[i][0], "series", i == 1)

    with ThreadPoolExecutor(2) as pool:
        results = list(pool.map(attempt, range(2)))
    assert sorted(results, key=str) == [None, "edition-immutable"], results
    winner = candidates[results.index(None)]
    assert cli("history", "series")["at_release"]["candidate"] == cli("show", winner[0])["candidate"]
    for i, (cand, obs) in enumerate(candidates):
        cli("withdraw", obs, "reviewer", "Source capture withdrawn")
        assert publish(cand, "late-" + str(i), bool(i)) == "release-blocked"
    assert cli("history", "series")["current"][0]["status"] == "needs-review"
    assert (
        cli("history", "series")["at_release"]["dispositions"][0]["status"] == "accept"
    )


with tempfile.TemporaryDirectory() as tmp:
    replay(Path(tmp) / "replay")
    race(Path(tmp) / "race")
    print(
        "The weakened race counterexample is refused on replay. CLI and MCP publication races preserve one winner."
    )
