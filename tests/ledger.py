"""Replay releases from their records, read the ledger as of earlier
transactions, and name records changed outside the transaction log."""

import hashlib
import json
import os
import shutil
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))
sys.path.insert(0, str(ROOT / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
from showcase import run  # noqa: E402 (local tools directory)

CLEARANCE = "Front-left arch clearance (m)"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def shop(project):
    """The CLI for one project. A call expected to fail with code `fail`
    returns the error object it printed."""

    def cli(*args, fail=None):
        result = subprocess.run(
            [BIN, "--project", project, "--json", *args], capture_output=True, text=True
        )
        if fail:
            assert result.returncode, (args, result.stdout)
            error = json.loads(result.stdout)
            assert error["code"] == fail, (args, error)
            return error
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
    cli("policy", "--condition", "WheelFL.fit.revision=fit-2", "--condition", "WheelFL.fit.camera=side")
    withdrawal = cli("withdraw", "rally-v2/fit", "fit inspector", "Capture came from another car")["id"]
    now = cli("why", "rally-v2", "WheelFL.fit")
    assert not now["covered"] and [d["status"] for d in now["decisions"]] == ["needs-review"]

    frozen = cli("why", "rally-v2", "WheelFL.fit", "--at-release")
    assert frozen.pop("at_release")["edition"] == "rally-v2"
    assert frozen == before
    assert cli("why", "rally-v2", "WheelFL.fit", "--as-of", "rally-v2") == before
    cli("why", "rally-v2", "WheelFL.fit", "--at-release", "--as-of", "rally-v2", fail="conflicting-options")
    cli("why", "sport-nose", "WheelFL.fit", "--at-release", fail="not-released")

    report = cli("verify", "rally-v2")
    release = report["release"]
    assert report["ledger"]["chain"] == "intact" and release["evidence_gate_open"]
    assert [d["replayed"] for d in release["dispositions"]] == ["accept", "accept"]
    assert all(d["at_release"] == d["replayed"] for d in release["dispositions"])
    receipt = cli("history", "rally-v2")["at_release"]
    assert release["ledger_root"]["hash"] == receipt["ledger_root"]
    assert release["ledger_root"]["published_tx"] == receipt["ledger_seq"] + 1

    # The log shows Rally v2's attestation, the policy edit, which stored the
    # new catalog, then the withdrawal under it.
    attest, edit, entry = cli("log", "--since", "rally-v2")
    assert [(w["kind"], w["handle"]) for w in attest["writes"]] == [("attestation", "rally-v2")]
    edited = sha256(catalog.read_bytes())
    assert (edit["action"], edit["catalog"]) == ("policy", edited)
    assert [(w["collection"], w["key"], w["kind"]) for w in edit["writes"]] == [("catalogs", edited, "catalog")]
    assert (entry["action"], entry["channel"], entry["catalog"]) == ("withdraw", "cli", edited)
    written = {w["key"]: w for w in entry["writes"]}
    assert (written[withdrawal]["kind"], written[withdrawal]["handle"]) == ("withdrawal", "rally-v2/6")
    assert written[withdrawal]["summary"] == "withdrawal rally-v2/6 of rally-v2/fit"

    # MCP takes the same fields and records its channel on the transactions it writes.
    assert mcp(project, "why", candidate="rally-v2", requirement="WheelFL.fit", at_release=True)["covered"]
    assert mcp(project, "log", since="rally-v2") == {"rows": cli("log", "--since", "rally-v2")}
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
    signed = subprocess.run(
        [BIN, "key", "sign", "track packager", str(folder / "load.json"), "--type", "application/vnd.botty-shop.load+json"],
        capture_output=True,
        text=True,
        check=True,
    )
    (folder / "load.dsse.json").write_text(signed.stdout)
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
    cli("open-ncr", "arch-overlap", "oversize-trial", CLEARANCE, "Fit the stock tire size")
    seen.append(snapshot())
    load(project, cli, "panel-van", "tour-first")
    cli("service", "tour", "first", "tour-first", "New save")
    seen.append(snapshot())
    cli("reinspect", "arch-overlap", "stock-tires", "Refit the stock tires and measure")
    seen.append(snapshot())
    cli("withdraw", "stock-tires/clearance", "fit inspector", "Measured the wrong car")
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
    for read in (("history", "panel-van"), ("coverage", "panel-van"), ("holds", "stock-tires")):
        refused = cli(*read, "--as-of", "tx:1", fail="unknown-handle")
        assert (refused["handle"], refused["as_of"]) == (read[1], "tx:1"), refused
    assert cli("holds", "stock-tires", "--as-of", "tx:999", fail="unknown-transaction")["reference"] == "tx:999"
    cli("holds", "stock-tires", "--as-of", "last tuesday", fail="invalid-reference")
    holds = mcp(project, "holds", candidate="stock-tires", as_of=f"tx:{seen[1][0]['tx']}")
    assert holds == {"rows": answers[1][("holds", "stock-tires")]}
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
    # Reads refuse records no transaction logged; only verify reports on them.
    cli("show", "forged-v1", fail="unlogged-record")
    assert "forged-v1" not in {r["edition"] for r in cli("list", "editions")}
    stock = cli("show", "stock")["candidate"]
    with sqlite3.connect(db) as conn:
        conn.execute("INSERT INTO records VALUES ('names', 'approved', ?)", (encode({"candidate": stock}),))
    refused = cli("show", "approved", fail="unlogged-record")
    assert (refused["collection"], refused["key"]) == ("names", "approved")
    assert next(r for r in cli("list", "candidates") if r["candidate"] == stock)["names"] == ["stock"]
    report = cli("verify", "forged-v1", fail="verification-failed")
    assert {"collection": "names", "key": "approved"} in report["ledger"]["unstamped"]
    assert {"collection": "editions", "key": "forged-v1"} in report["ledger"]["unstamped"]
    release = report["release"]
    assert not release["evidence_gate_open"]
    assert [(d["at_release"], d["replayed"]) for d in release["dispositions"]] == [("accept", None)] * 2
    assert release["ledger_root"]["published_tx"] is None

    # A record that claims Rally v2's fit decision still stood accepted on a
    # review in which its only observation is withdrawn fails the replay.
    receipt = cli("history", "rally-v2")["at_release"]
    chain = cli("history", "rally-v2")["order"]
    body = {k: v for k, v in receipt.items() if k != "receipt_id"}
    forged = dict(body, edition="forged-v2", review_order=chain)
    record = encode(forged)
    with sqlite3.connect(db) as conn:
        conn.execute("INSERT INTO records VALUES ('releases', ?, ?)", (sha256(record), record))
        conn.execute(
            "INSERT INTO records VALUES ('editions', 'forged-v2', ?)",
            (encode(dict(forged, receipt_id=sha256(record))),),
        )
    release = cli("verify", "forged-v2", fail="verification-failed")["release"]
    assert not release["replays"]
    claimed = {d["scope"]: (d["at_release"], d["replayed"]) for d in release["dispositions"]}
    assert claimed == {"car.engine": ("accept", "accept"), "WheelFL.fit": ("accept", "needs-review")}

    # Every review record reads as its type and writes back to its bytes;
    # a record with a field its type lacks is named.
    with sqlite3.connect(db) as conn:
        query = "SELECT count(*) FROM records WHERE collection IN ('events','heads','editions','releases')"
        (count,) = conn.execute(query).fetchone()
        (key, value) = conn.execute("SELECT key, value FROM records WHERE collection='events' LIMIT 1").fetchone()
    report = cli("verify", fail="verification-failed")
    assert report["ledger"]["typed"] == count, (report["ledger"]["typed"], count)
    odd = json.loads(value)
    odd["mood"] = "sunny"
    odd = encode(odd)
    with sqlite3.connect(db) as conn:
        conn.execute("INSERT INTO records VALUES ('events', ?, ?)", (sha256(odd), odd))
    report = cli("verify", fail="verification-failed")
    assert report["ledger"]["typed"] == count
    assert any(p.startswith(f"Malformed events record {sha256(odd)}: unknown field `mood`") for p in report["problems"]), report["problems"]

    with sqlite3.connect(db) as conn:
        conn.execute("DROP TRIGGER records_append_only_update")
        conn.execute(
            "UPDATE records SET value=CAST('0000' AS BLOB) WHERE collection='parts' AND key='nose.sport@2'"
        )
    report = cli("verify", fail="verification-failed")
    assert report["ledger"]["altered"] == [{"collection": "parts", "key": "nose.sport@2"}]
    refused = mcp(project, "verify", error=True)
    assert refused["code"] == "verification-failed" and refused["ledger"] == report["ledger"]
    refused = cli("propose", "rally", "--set", "Front=nose.sport@2", fail="digest-mismatch")
    assert (refused["collection"], refused["key"]) == ("parts", "nose.sport@2")

    with sqlite3.connect(db) as conn:
        conn.execute("DROP TRIGGER records_append_only_delete")
        conn.execute("DELETE FROM records WHERE collection='names' AND key='street'")
    missing = cli("verify", fail="verification-failed")["ledger"]["missing"]
    assert missing == [{"collection": "names", "key": "street"}]

    with sqlite3.connect(db) as conn:
        conn.execute("DROP TRIGGER tx_append_only_update")
        conn.execute("UPDATE tx SET channel='mcp' WHERE seq=3")
    assert cli("verify", fail="verification-failed")["ledger"]["chain"] == "Transaction 3 differs from its hash"


def imported(project):
    """A ledger kept before the transaction log is logged as one import by
    its next write. Reads cannot be held to a moment inside that import."""
    cli = shop(project)
    with sqlite3.connect(project / ".botty-shop/ledger.sqlite") as conn:
        conn.executescript("DROP TABLE writes; DROP TABLE tx;")
    cli("where-used", "nose.sport@2", "--as-of", "rally-v1", fail="predates-log")
    cli("evidence", "rally-v2", "car.engine", "engine rehearsal", "Reran both engines")
    first, second = cli("log")
    assert (first["action"], second["action"]) == ("import", "evidence")
    for read in (("where-used", "nose.sport@2", "--as-of", "rally-v1"),
                 ("history", "rally-v2", "--as-of", "tx:1"),
                 ("log", "--since", "rally-v1")):
        refused = cli(*read, fail="predates-log")
        assert refused["import"] == "tx:1", refused
    assert [t["tx"] for t in cli("log", "--since", "tx:1")] == [2]
    assert cli("history", "rally-v2", "--as-of", "tx:2")["chain"]
    assert cli("verify")["verified"]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        garage = Path(tmp) / "garage"
        run(garage)
        copy = Path(tmp) / "imported"
        shutil.copytree(garage, copy, ignore=shutil.ignore_patterns("van"))
        imported(copy)
        parity(garage / "van")
        replay(garage)
        tampering(garage)
    print(
        "Verified release replay after a policy edit, as-of parity, and tampering caught by the log."
    )
