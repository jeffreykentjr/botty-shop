"""Replay the weakened race model's counterexample, then race two real clients for an edition."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import tempfile
from threading import Barrier

ROOT = Path(__file__).resolve().parents[1]
BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))
receipt = json.loads((ROOT / "evidence/weakened-race.json").read_text())
assert receipt["outcome"] == "refuted", receipt["outcome"]
assert receipt["trace"]["ending"]["name"] == "Safe"
trace = receipt["trace"]["states"]


def project(p):
    """A fresh project whose two writers hold accepted, live engine inspections."""
    command = [BIN, "--project", p]

    def cli(*args, ok=True):
        q = subprocess.run([*command, *args], text=True, capture_output=True)
        assert (q.returncode == 0) == ok, (args, q.stderr)
        return json.loads(q.stdout) if ok else q.stderr

    def publish(candidate, name, mcp):
        if not mcp:
            q = subprocess.run(
                [*command, "publish", candidate, name], capture_output=True, text=True
            )
            return q.returncode == 0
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
        return not json.loads(q)["result"]["isError"]

    cli("init")
    f = p / "botty.json"
    c = json.loads(f.read_text())
    c["policy"] = {"required": ["car.engine"]}
    f.write_text(json.dumps(c))
    writers = {}
    for writer, trim in (("first", "rally"), ("second", "street")):
        cand = cli("propose", trim)["candidate"]
        obs = cli("evidence", cand, "car.engine", "tester", "Loaded both bindings")[
            "id"
        ]
        cli(
            "decide",
            cand,
            "car.engine",
            "reviewer",
            "accept",
            "Drive OK",
            "--support",
            obs,
        )
        writers[writer] = (cand, obs)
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
            for cand, obs in writers.values():
                cli("withdraw", cand, obs, "reviewer", "Source capture withdrawn")
        elif action == "Commit":
            w = a["winner"]
            guard = b["live"] and b["preview"] and b["waiver"]
            published = publish(writers[w][0], "series", w == "second")
            assert published == guard, (w, b)
            refused += not published
        else:
            raise AssertionError(f"unmapped model action {action}")
    assert refused == 1
    assert not (p / ".botty-shop/exports/series.glb").exists()
    cli("history", "series", ok=False)


def race(p):
    cli, publish, writers = project(p)
    candidates = list(writers.values())
    gate = Barrier(2)

    def attempt(i):
        gate.wait()
        return publish(candidates[i][0], "series", i == 1)

    with ThreadPoolExecutor(2) as pool:
        results = list(pool.map(attempt, range(2)))
    assert sum(results) == 1
    winner = candidates[results.index(True)]
    assert cli("history", "series")["at_release"]["candidate"] == winner[0]
    for i, (cand, obs) in enumerate(candidates):
        cli("withdraw", cand, obs, "reviewer", "Source capture withdrawn")
        assert not publish(cand, "late-" + str(i), bool(i))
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
