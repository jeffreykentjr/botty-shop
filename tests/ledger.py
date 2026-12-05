"""Replay releases from their records, read the ledger as of earlier
transactions, and name records changed outside the transaction log."""

import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))
sys.path.insert(0, str(ROOT / "tools"))
from showcase import run  # noqa: E402 (local tools directory)

CLEARANCE = "Front-left arch clearance (m)"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def shop(project):
    """The CLI for one project. A failing call returns the report it printed, if any."""

    def cli(*args, fail=None):
        result = subprocess.run(
            [BIN, "--project", project, *args], capture_output=True, text=True
        )
        if fail:
            assert result.returncode and fail in result.stderr, (args, result.stderr)
            return json.loads(result.stdout) if result.stdout.strip() else None
        assert result.returncode == 0, (args, result.stderr)
        return json.loads(result.stdout)

    return cli


def mcp(project, tool, error=False, **arguments):
    request = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": tool, "arguments": arguments},
    }
    result = subprocess.run(
        [BIN, "--project", project, "mcp"],
        input=json.dumps(request) + "\n",
        text=True,
        capture_output=True,
        check=True,
    )
    reply = json.loads(result.stdout)["result"]
    assert reply["isError"] == error, reply
    return reply["structuredContent"]


def encode(record):
    """A record's bytes as the shop stores it: sorted, pretty-printed JSON."""
    return json.dumps(record, indent=2, sort_keys=True, ensure_ascii=False).encode()


def replay(project):
    """A policy edit and a withdrawal after release change why a decision
    stands now, but not why it stood at release, and verify still recomputes
    the release from its record."""
    cli = shop(project)
    before = cli("why", "rally-v2", "WheelFL.fit")
    assert before["covered"] and before["evidence_gate_open"]
    catalog = project / "botty.json"
    config = json.loads(catalog.read_text())
    config["policy"]["requirements"] = {"WheelFL.fit": {"revision": "fit-2", "camera": "side"}}
    catalog.write_text(json.dumps(config, indent=2) + "\n")
    withdrawal = cli(
        "withdraw", "rally-v2", "rally-v2-front", "fit inspector", "Capture came from another car"
    )["id"]
    now = cli("why", "rally-v2", "WheelFL.fit")
    assert not now["covered"] and [d["status"] for d in now["decisions"]] == ["needs-review"]

    frozen = cli("why", "rally-v2", "WheelFL.fit", "--at-release")
    assert frozen.pop("at_release")["edition"] == "rally-v2"
    assert frozen == before
    assert cli("why", "rally-v2", "WheelFL.fit", "--as-of", "rally-v2") == before
    cli("why", "rally-v2", "WheelFL.fit", "--at-release", "--as-of", "rally-v2", fail="not both")
    cli("why", "sport-nose", "WheelFL.fit", "--at-release", fail="explains an edition")

    report = cli("verify", "rally-v2")
    release = report["release"]
    assert report["ledger"]["chain"] == "intact" and release["evidence_gate_open"]
    assert [d["replayed"] for d in release["dispositions"]] == ["accept", "accept"]
    assert all(d["at_release"] == d["replayed"] for d in release["dispositions"])
    receipt = cli("history", "rally-v2")["at_release"]
    assert release["ledger_root"]["hash"] == receipt["ledger_root"]
    assert release["ledger_root"]["published_tx"] == receipt["ledger_seq"] + 1

    # The log shows the withdrawal, the first transaction under the edited catalog.
    (entry,) = cli("log", "--since", "rally-v2")
    edited = sha256(catalog.read_bytes())
    assert (entry["action"], entry["channel"], entry["catalog"]) == ("withdraw", "cli", edited)
    written = {(w["collection"], w["key"]) for w in entry["writes"]}
    assert {("catalogs", edited), ("events", withdrawal)} <= written

    # MCP takes the same fields and records its channel on the transactions it writes.
    assert mcp(project, "why", candidate="rally-v2", requirement="WheelFL.fit", at_release=True)["covered"]
    assert mcp(project, "log", since="rally-v2") == cli("log", "--since", "rally-v2")
    mcp(project, "evidence", candidate="rally-v2", scope="car.engine", observer="engine rehearsal", note="Reran both engines")
    assert cli("log", "--since", f"tx:{entry['tx']}")[0]["channel"] == "mcp"


def load(project, cli, edition, event):
    """Register a package load of a released edition, as the packaged game reports one."""
    release = cli("history", edition)["at_release"]
    folder = project / "loads" / event
    folder.mkdir(parents=True)
    glb = release["sha256"]
    recipe = json.dumps({"edition": edition, "candidate": release["candidate"], "glb_sha256": glb}).encode()
    package = b"track:" + (project / release["glb"]).read_bytes()
    (folder / "recipe.json").write_bytes(recipe)
    (folder / "track.pck").write_bytes(package)
    entries = {"recipe.json": sha256(recipe), "requested.car": glb}
    (folder / "manifest.json").write_text(json.dumps({"sha256": sha256(package), "entries": entries}))
    observed = {
        "edition": edition,
        "candidate": release["candidate"],
        "selected_resource": "requested.car",
        "package_sha256": sha256(package),
        "recipe_sha256": sha256(recipe),
        "requested_sha256": glb,
        "selected_sha256": glb,
        "fallback_reason": "",
    }
    (folder / "load.json").write_text(json.dumps(observed))
    cli("register-load", event, f"loads/{event}")


def parity(project):
    """Each read as of a transaction answers exactly as it did when that
    transaction was the newest: an NCR and its repair, a saved car's load and
    a withdrawal later, on the Panel Van."""
    cli = shop(project)
    reads = [
        ("history", "stock-tires"),
        ("history", "panel-van"),
        ("why", "panel-van", "car.clearance"),
        ("coverage", "stock-tires"),
        ("holds", "stock-tires"),
        ("where-used", "tire.herringbone@1"),
        ("impact", "tire.herringbone@1"),
        ("trace-back", "tour"),
    ]

    def snapshot():
        return cli("log")[-1], {read: cli(*read) for read in reads}

    seen = [snapshot()]
    cli("open-ncr", "arch-overlap", "oversize-fit", CLEARANCE, "Fit the stock tire size")
    seen.append(snapshot())
    load(project, cli, "panel-van", "tour-first")
    cli("service", "tour", "first", "tour-first", "New save")
    seen.append(snapshot())
    cli("reinspect", "arch-overlap", "stock-fit", "Refit the stock tires and measure")
    seen.append(snapshot())
    cli("withdraw", "stock-tires", "stock-clearance", "fit inspector", "Measured the wrong car")
    seen.append(snapshot())
    answers = [{read: answer for read, answer in a.items()} for _, a in seen]
    assert answers[1][("holds", "stock-tires")] and not answers[3][("holds", "stock-tires")]
    assert answers[2][("trace-back", "tour")]["history"] and not answers[1][("trace-back", "tour")]["history"]
    for tip, answer in seen:
        for read, expected in answer.items():
            assert cli(*read, "--as-of", f"tx:{tip['tx']}") == expected, (tip["tx"], read)

    # An edition names its publication and a time the newest transaction by then.
    assert cli("history", "panel-van", "--as-of", "panel-van") == answers[0][("history", "panel-van")]
    tip, answer = seen[2]
    assert cli("impact", "tire.herringbone@1", "--as-of", tip["recorded_at"]) == answer[("impact", "tire.herringbone@1")]
    # Names resolve as of the horizon too.
    cli("history", "panel-van", "--as-of", "tx:1", fail="Edition panel-van was not published as of tx:1")
    cli("coverage", "panel-van", "--as-of", "tx:1", fail="Edition panel-van was not published as of tx:1")
    cli("holds", "stock-tires", "--as-of", "tx:1", fail="Label stock-tires was not bound as of tx:1")
    cli("holds", "stock-tires", "--as-of", "tx:999", fail="No transaction 999")
    cli("holds", "stock-tires", "--as-of", "last tuesday", fail="Expected an edition")
    assert mcp(project, "holds", candidate="stock-tires", as_of=f"tx:{seen[1][0]['tx']}") == answers[1][("holds", "stock-tires")]
    assert cli("verify", "panel-van")["verified"]


def tampering(project):
    """verify names a release record inserted outside the log, whose review
    never opened the gate, an edited record, a deleted one and a rewritten
    transaction."""
    cli = shop(project)
    db = project / ".botty-shop/ledger.sqlite"
    assert cli("verify")["verified"]
    receipt = cli("history", "rally-v1")["at_release"]
    body = {k: v for k, v in receipt.items() if k != "receipt_id"}
    with sqlite3.connect(db) as conn:
        query = "SELECT value FROM records WHERE collection='releases' AND key=?"
        (stored,) = conn.execute(query, (receipt["receipt_id"],)).fetchone()
    assert encode(body) == stored
    forged = dict(body, edition="forged-v1", review_order=body["review_order"][:1])
    record = encode(forged)
    edition = encode(dict(forged, receipt_id=sha256(record)))
    with sqlite3.connect(db) as conn:
        conn.execute("INSERT INTO records VALUES ('releases', ?, ?)", (sha256(record), record))
        conn.execute("INSERT INTO records VALUES ('editions', 'forged-v1', ?)", (edition,))
    problems = cli("verify", "forged-v1", fail="Verification found")["problems"]
    assert "Record editions forged-v1 was written outside the transaction log" in problems
    assert any(p.startswith("The gate does not open on the frozen review") for p in problems)
    assert sum("was accept at release and replays as absent" in p for p in problems) == 2
    assert any(p.startswith("Edition forged-v1 was not written by tx:") for p in problems)

    with sqlite3.connect(db) as conn:
        conn.execute("DROP TRIGGER records_append_only_update")
        conn.execute(
            "UPDATE records SET value=CAST('0000' AS BLOB) WHERE collection='parts' AND key='nose.sport@2'"
        )
    report = cli("verify", fail="Verification found")
    assert report["ledger"]["altered"] == [{"collection": "parts", "key": "nose.sport@2"}]
    assert mcp(project, "verify", error=True)["ledger"] == report["ledger"]
    cli("propose", "rally", "--set", "Front=nose.sport@2", fail="parts nose.sport@2 differs from its logged digest")

    with sqlite3.connect(db) as conn:
        conn.execute("DROP TRIGGER records_append_only_delete")
        conn.execute("DELETE FROM records WHERE collection='labels' AND key='street'")
    missing = cli("verify", fail="Logged record labels street is missing")["ledger"]["missing"]
    assert missing == [{"collection": "labels", "key": "street"}]

    with sqlite3.connect(db) as conn:
        conn.execute("DROP TRIGGER tx_append_only_update")
        conn.execute("UPDATE tx SET channel='mcp' WHERE seq=3")
    assert cli("verify", fail="Verification found")["ledger"]["chain"] == "Transaction 3 differs from its hash"


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        garage = Path(tmp) / "garage"
        run(garage)
        parity(garage / "van")
        replay(garage)
        tampering(garage)
    print(
        "Verified release replay after a policy edit, as-of parity, and tampering caught by the log."
    )
