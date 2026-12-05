"""Handles, names, labels, field selection and CLI/MCP parity on the showcase project."""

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
sys.path.insert(0, str(ROOT / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
from showcase import run

BIN = os.getenv("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def shop(project, *args, fail=None):
    """Run one command with --json; return its result or, with fail=CODE, its error object."""
    p = subprocess.run(
        [BIN, "--project", project, "--json", *args], capture_output=True, text=True
    )
    assert bool(p.returncode) == bool(fail), (args, p.stderr)
    result = json.loads(p.stdout)
    if fail:
        assert result["code"] == fail, (args, result)
    return result


def human(project, *args):
    """The default output of one command, which must succeed."""
    p = subprocess.run([BIN, "--project", project, *args], capture_output=True, text=True)
    assert p.returncode == 0, (args, p.stderr)
    return p.stdout


def conforms(value, schema):
    """Whether a JSON value satisfies the subset of JSON Schema the tools'
    output schemas use: type, properties, required and additionalProperties."""
    kinds = {"object": dict, "array": list, "string": str}
    if "type" in schema and not isinstance(value, kinds[schema["type"]]):
        return False
    if isinstance(value, dict):
        properties = schema.get("properties", {})
        if any(key not in value for key in schema.get("required", [])):
            return False
        if schema.get("additionalProperties") is False and set(value) - set(properties):
            return False
        return all(conforms(value[k], s) for k, s in properties.items() if k in value)
    return True


def mcp(project, calls):
    """Send tools/call requests in one MCP session and return each reply's result."""
    lines = [
        json.dumps({"jsonrpc": "2.0", "id": i, "method": "tools/call",
                    "params": {"name": name, "arguments": arguments}})
        for i, (name, arguments) in enumerate(calls)
    ]
    lines.insert(0, json.dumps({"jsonrpc": "2.0", "id": "list", "method": "tools/list"}))
    out = subprocess.run(
        [BIN, "--project", project, "mcp"],
        input="\n".join(lines) + "\n",
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    replies = {r["id"]: r["result"] for r in map(json.loads, out.splitlines())}
    return replies.pop("list")["tools"], [replies[i] for i in range(len(calls))]


with tempfile.TemporaryDirectory() as tmp:
    project = Path(tmp) / "garage"
    run(project)
    keys.trust(project, "tester", "reviewer", "maker", "x")
    van = project / "van"

    # Candidate handles: edition, name, prefix of six or more, full digest.
    sport = shop(project, "coverage", "rally-v2")["candidate"]
    for handle in ("sport-nose", sport[:6], sport[:9], sport):
        assert shop(project, "coverage", handle)["candidate"] == sport, handle
    short = shop(project, "coverage", sport[:5], fail="unknown-handle")
    assert short["kind"] == "candidate"
    assert shop(project, "show", "sport-nos", fail="unknown-handle")["suggestions"] == ["sport-nose"]

    # Record handles: CAND/LABEL, CAND/N, CAND:SCOPE, prefix, digest.
    chain = shop(project, "history", "rally-v2")["chain"]
    fit, ruling = chain[3]["id"], chain[4]["id"]
    assert (chain[3]["label"], chain[3]["handle"], chain[4]["handle"]) == ("fit", "rally-v2/fit", "rally-v2/5")
    for handle in ("rally-v2/fit", "sport-nose/fit", "rally-v2/4", fit[:8], fit):
        assert shop(project, "show", handle)["id"] == fit, handle
    assert shop(project, "show", "rally-v2:WheelFL.fit")["id"] == ruling
    assert shop(project, "show", "rally-v2/fitt", fail="unknown-handle")["suggestions"] == ["fit"]
    shop(project, "show", "rally-v2:car.paint", fail="unknown-handle")

    # Report handles: a candidate stands for its one report that fits the command.
    plan = json.loads((project / "rally-fit.json").read_text())
    plan["revision"] = "rally-front-v3"
    (project / "fit2.json").write_text(json.dumps(plan))
    reused = shop(project, "inspect-fit", "rally-v2", "fit2.json", "--reuse", "rally-v2")
    assert reused["reused"] and reused["report"]["status"] == "pass"
    two = shop(project, "evidence", "rally-v2", "WheelFL.fit", "tester", "Either plan",
               "--fit-report", "rally-v2", fail="ambiguous-handle")
    assert len(two["matches"]) == 2, two
    cited = shop(project, "evidence", "rally-v2", "WheelFL.fit", "tester", "Revised plan",
                 "--fit-report", reused["id"][:8], "--label", "revised")
    assert cited["record"]["fit_report"] == reused["id"]
    assert cited["handle"] == "rally-v2/revised"

    # Names: write-once, distinct from digests, shared with an edition only by its candidate.
    shop(project, "propose", "rally", "--name", "beef", fail="invalid-name")
    shop(project, "propose", "street", "--name", "stock", fail="name-taken")
    shop(project, "check", "rally", "--name", "draft", fail="nothing-to-name")
    stock = shop(project, "coverage", "stock")["candidate"]
    again = shop(project, "propose", "rally", "--intent", "Establish the stock rally edition",
                 "--name", "stock-again")
    assert again["candidate"] == stock
    row = next(r for r in shop(project, "list", "candidates") if r["candidate"] == stock)
    assert row["names"] == ["stock", "stock-again"] and row["editions"] == ["rally-v1"]
    assert shop(project, "publish", "stock")["edition"] == "stock"
    shop(project, "publish", "stock", "sport-nose", fail="name-taken")

    # Labels: unique within a chain, never `current` or a hex string.
    shop(project, "evidence", "stock", "car.engine", "x", "y", "--label", "engine", fail="name-taken")
    shop(project, "evidence", "stock", "car.engine", "x", "y", "--label", "current", fail="invalid-name")
    shop(project, "evidence", "stock", "car.engine", "x", "y", "--label", "abc123", fail="invalid-name")

    # Handles become digests before anything is stored, so spelling never changes an ID.
    order = ["--set", "Front=nose.sport@2", "--preserve", "Body", "--preserve", "WheelRR",
             "--intent", "Fit the supplier's revised nose"]
    for baseline in ("rally-v1", "stock-again", stock):
        assert shop(project, "propose", "rally", "--baseline", baseline, *order)["candidate"] == sport
    window = ["maker", "Revised grille", "--pack", "winter", "--platform", "console",
              "--first", "1042", "--last", "1099"]
    first = shop(project, "schedule", "winter-nose", "rally-v1", "rally-v2", *window)
    assert first["baseline"] == stock and first["candidate"] == sport
    assert shop(project, "schedule", "winter-nose", stock, sport[:7], *window) == first
    current = shop(project, "decide", "sport-nose", "WheelFL.fit", "reviewer", "accept",
                   "Revised plan passes", "--support", "revised", "--supersedes", "current")
    assert current["record"]["supersedes"] == ruling
    shop(project, "decide", "sport-nose", "WheelFL.fit", "reviewer", "accept", "Stale writer",
         "--support", "revised", "--supersedes", ruling[:8], fail="stale-supersedes")

    # An alternative with two proposals is never resolved by guessing: accepting
    # it without --candidate is refused with both, and show-request lists both.
    shop(project, "request", "nose", "rally-v1", "Pick a nose", "--alternative", "sport")
    proposal = ["--request", "nose", "--alternative", "sport", "--baseline", "rally-v1"]
    a = shop(project, "propose", "rally", "--set", "Front=nose.sport@2", *proposal,
             "--intent", "Sport nose")["candidate"]
    b = shop(project, "propose", "rally", "--set", "Front=nose.sport@2", *proposal,
             "--intent", "Sport nose, second look")["candidate"]
    assert a != b
    assert shop(project, "propose", "rally", "--set", "Front=nose.sport@2", *proposal,
                "--intent", "Sport nose", "--name", "chosen")["candidate"] == a
    both = shop(project, "resolve-request", "nose", "sport", "maker", "accept", "rally",
                fail="ambiguous-handle")
    assert [(m["candidate"], m["names"]) for m in both["matches"]] == [(a, ["chosen"]), (b, [])]
    rows = shop(project, "show-request", "nose")["proposals"]
    assert [(r["alternative"], r["candidate"]) for r in rows] == [("sport", a), ("sport", b)]
    # REQUEST:ALTERNATIVE names the one candidate proposed for it, wherever a
    # candidate handle goes, and is refused with both when there are two.
    shop(project, "request", "trim-pick", "rally-v1", "Pick a trim", "--alternative", "stock",
         "--alternative", "sport")
    pick = ["--request", "trim-pick", "--baseline", "rally-v1"]
    stock_pick = shop(project, "propose", "rally", *pick, "--alternative", "stock",
                      "--intent", "Keep the stock nose", "--name", "pick-stock")["candidate"]
    sport_pick = shop(project, "propose", "rally", "--set", "Front=nose.sport@2", *pick,
                      "--alternative", "sport", "--intent", "Sport nose",
                      "--name", "pick-sport")["candidate"]
    assert shop(project, "compare", "trim-pick:stock", "trim-pick:sport") == shop(
        project, "compare", "pick-stock", "pick-sport")
    assert human(project, "compare", "trim-pick:stock", "trim-pick:sport") == human(
        project, "compare", "pick-stock", "pick-sport")
    assert shop(project, "coverage", "trim-pick:sport")["candidate"] == sport_pick
    shop(project, "evidence", "trim-pick:sport", "car.engine", "tester", "Idles", "--label", "idle")
    assert shop(project, "show", "trim-pick:sport/idle")["candidate"] == sport_pick
    twice = shop(project, "compare", "nose:sport", "pick-stock", fail="ambiguous-handle")
    assert twice["handle"] == "nose:sport"
    assert [m["candidate"] for m in twice["matches"]] == [a, b], twice
    assert "nose has 2 candidates for sport" in twice["message"]
    assert shop(project, "compare", "nose:touring", "pick-stock",
                fail="unknown-handle")["suggestions"] == []
    shop(project, "compare", "trim-pick:sporty", "pick-stock", fail="unknown-handle")
    shop(project, "compare", "no-such:sport", "pick-stock", fail="unknown-handle")
    assert stock_pick != sport_pick

    accepted = shop(project, "resolve-request", "nose", "sport", "maker", "accept", "rally",
                    "--candidate", "chosen")
    assert accepted["candidate"] == a
    rows = shop(project, "show-request", "nose")["proposals"]
    assert [r["chosen"] for r in rows] == [True, False]

    # A prefix two records share is ambiguous, within one kind or across kinds.
    # Build records whose digests share six digits in a ledger kept before the
    # log, whose records are read as stored.
    seen = {}
    for i in range(200000):
        body = json.dumps({"trim": "rally", "work_order": {"intent": f"probe {i}"}}).encode()
        sha = hashlib.sha256(body).hexdigest()
        if sha[:6] in seen:
            pair = (seen[sha[:6]], (sha, body))
            break
        seen[sha[:6]] = (sha, body)
    def probe(name, rows):
        """A project whose ledger, kept before the log, holds just these records."""
        path = Path(tmp) / name
        shop(path, "init")
        shutil.rmtree(path / ".botty-shop")
        (path / ".botty-shop").mkdir()
        with sqlite3.connect(path / ".botty-shop/ledger.sqlite") as db:
            db.execute("CREATE TABLE records (collection TEXT NOT NULL, key TEXT NOT NULL, "
                       "value BLOB NOT NULL, PRIMARY KEY (collection, key)) WITHOUT ROWID")
            db.executemany("INSERT INTO records VALUES (?, ?, ?)", rows)
        return path

    prefix = pair[0][0][:6]
    same = probe("probe", [("candidates", sha, body) for sha, body in pair])
    matches = shop(same, "coverage", prefix, fail="ambiguous-handle")["matches"]
    assert {m["candidate"] for m in matches} == {pair[0][0], pair[1][0]}
    assert {m["intent"] for m in matches} == {json.loads(b)["work_order"]["intent"] for _, b in pair}
    mixed = probe("mixed", [("candidates", *pair[0]), ("fit-reports", *pair[1])])
    for args in (("show", prefix), ("open-ncr", "probe", prefix, "x", "y")):
        across = shop(mixed, *args, fail="ambiguous-handle")["matches"]
        assert sorted(m["kind"] for m in across) == ["candidate", "report"], args

    # --fields and --status pick the same data in every mode and over MCP.
    reads = [
        ("list", {"kind": "candidates"}, ["list", "candidates"]),
        ("list", {"kind": "editions"}, ["list", "editions"]),
        ("list", {"kind": "reports", "candidate": "rally-v2"}, ["list", "reports", "--candidate", "rally-v2"]),
        ("show", {"handle": "rally-v2"}, ["show", "rally-v2"]),
        ("show", {"handle": "rally-v2/fit"}, ["show", "rally-v2/fit"]),
        ("history", {"candidate": "rally-v2"}, ["history", "rally-v2"]),
        ("why", {"candidate": "rally-v2", "requirement": "car.engine"}, ["why", "rally-v2", "car.engine"]),
        ("coverage", {"candidate": "stock"}, ["coverage", "stock"]),
        ("where-used", {"part": "nose.stock@1"}, ["where-used", "nose.stock@1"]),
        ("compare", {"before": "rally-v1", "after": "rally-v2"}, ["compare", "rally-v1", "rally-v2"]),
        ("policy", {}, ["policy"]),
        ("impact", {"part": "nose.stock@1"}, ["impact", "nose.stock@1"]),
        ("holds", {"candidate": "rally-v2"}, ["holds", "rally-v2"]),
        ("orders", {"trim": "rally", "pack": "winter", "platform": "console", "build": 1050},
         ["orders", "rally", "winter", "console", "1050"]),
        ("trace", {"candidate": "rally-v2", "requirement": "car.engine"}, ["trace", "rally-v2", "car.engine"]),
        ("verify", {"edition": "rally-v2"}, ["verify", "rally-v2"]),
    ]
    picks = [
        ("show", {"handle": "rally-v2", "fields": ["release.bom.trim", "published_at"]},
         ["show", "rally-v2", "--fields", "release.bom.trim,published_at"]),
        ("where-used", {"part": "nose.stock@1", "fields": ["edition", "path", "source.file"]},
         ["where-used", "nose.stock@1", "--fields", "edition,path,source.file"]),
        ("show", {"handle": "rally-v2", "fields": ["sha256"]}, ["show", "rally-v2", "--fields", "sha256"]),
        ("list", {"kind": "candidates", "status": "unreleased", "fields": ["names"]},
         ["list", "candidates", "--status", "unreleased", "--fields", "names"]),
        ("history", {"candidate": "rally-v2", "fields": ["n", "handle", "parent"]},
         ["history", "rally-v2", "--fields", "n,handle,parent"]),
        ("impact", {"part": "nose.stock@1", "status": "affected"}, ["impact", "nose.stock@1", "--status", "affected"]),
        ("coverage", {"candidate": "stock", "status": "covered"}, ["coverage", "stock", "--status", "covered"]),
    ]
    tools, replies = mcp(project, [(name, arguments) for name, arguments, _ in reads + picks])
    schemas = {t["name"]: t["outputSchema"] for t in tools}
    for (name, _, args), reply in zip(reads + picks, replies, strict=True):
        assert not reply["isError"], (name, reply)
        # structuredContent is always an object that meets the tool's output
        # schema; a table arrives under rows, and --json prints it bare.
        content, printed = reply["structuredContent"], shop(project, *args)
        assert conforms(content, schemas[name]), (name, content)
        assert content == (printed if isinstance(printed, dict) else {"rows": printed}), args
        assert json.loads(reply["content"][0]["text"]) == content
        human(project, *args)
    tables = {name for name, schema in schemas.items() if schema.get("required") == ["rows"]}
    assert tables == {"list", "loads", "holds", "orders", "package-queue", "garage-history", "log"}, tables
    for name, _, args in reads:
        assert isinstance(shop(project, *args), list) == (name in tables), name
    unreleased = ["list", "candidates", "--status", "unreleased", "--fields", "names"]
    assert shop(van, *unreleased) == [{"names": ["oversize-trial"]}]
    _, (reply,) = mcp(van, [("list", {"kind": "candidates", "status": "unreleased", "fields": ["names"]})])
    assert reply["structuredContent"] == {"rows": [{"names": ["oversize-trial"]}]}
    assert human(van, *unreleased).split() == ["oversize-trial"]
    slots = shop(project, "show", "rally-v2", "--fields", "release.bom.slots")["release.bom.slots"]
    assert slots["Front"]["id"] == "nose.sport@2"
    assert "nose.sport@2" in human(project, "show", "rally-v2", "--fields", "release.bom.slots")
    assert human(project, "show", "rally-v2", "--fields", "sha256").strip() == shop(project, "show", "rally-v2")["sha256"]
    assert human(van, "list", "candidates", "--status", "rejected", "--fields", "names").split() == ["oversize-trial"]
    shop(project, "history", "rally-v2", "--status", "accept", fail="unsupported-filter")
    shop(project, "show", "rally-v2", "--fields", "nonsense", fail="unknown-field")

    # Every tool takes fields and status, and the new commands are tools.
    names = {t["name"] for t in tools}
    assert {"list", "show", "policy", "add-part"} <= names, names
    for tool in tools:
        properties = tool["inputSchema"]["properties"]
        assert {"fields", "status"} <= properties.keys(), tool["name"]

    # MCP failures carry the same code and details as --json.
    _, (refused,) = mcp(project, [("show", {"handle": "sport-nos"})])
    assert refused["isError"] and refused["structuredContent"] == shop(project, "show", "sport-nos", fail="unknown-handle")

print("Handles, names, labels, field selection and MCP parity verified.")
