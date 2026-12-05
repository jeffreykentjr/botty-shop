"""Exercise storage recovery, review history, exact-byte export and the CLI/MCP contract."""

import concurrent.futures
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
from showcase import run  # noqa: E402

BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def exercise(project):
    cases, releases = run(project)
    keys.trust(project, "reviewer", "mechanic", "inspector")
    db = project / ".botty-shop/ledger.sqlite"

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

    def violations(error):
        return {(v["code"], v["path"]) for v in error["violations"]}

    stock = cli("history", cases["rally-v1"])["candidate"]
    fixed = cli("history", cases["rally-v2"])["candidate"]
    receipt = releases["rally-v2"]

    # Names resolve to digests before a command runs and bind once, to one candidate.
    assert cli("history", "sport-nose")["candidate"] == fixed
    again = cli("propose", "rally", "--name", "stock", "--intent", "Establish the stock rally edition")
    assert again["candidate"] == stock and again["names"] == ["stock"]
    assert cli("propose", "rally", "--name", "stock", fail="name-taken")["name"] == "stock"
    cli("propose", "street", "--name", "rally-v1", fail="name-taken")
    cli("publish", "street", "stock", fail="name-taken")
    cli(
        "decide", "sport-nose", "WheelFL.fit", "reviewer", "accept", "Engine evidence as ground",
        "--support", "engine", fail="invalid-support",
    )
    assert cli("stage", "sport-nose-v9", fail="unknown-handle")["suggestions"] == ["sport-nose"]
    cli("check", "rally", "--name", "draft", fail="nothing-to-name")
    staged = cli("stage", "rally-v2", "--to", "exports/rally-v2.glb")
    assert staged["edition"] == "rally-v2" and staged["candidate"] == fixed
    assert (project / staged["output"]).read_bytes() == (project / staged["glb"]).read_bytes()
    cli("stage", "rally-v2", "--to", "../outside.glb", fail="path-outside-project")
    # A refused path creates nothing, wherever it points.
    outside = project.parent / "outside-stage"
    for to in (outside / "deep/car.glb", "../outside-stage/deep/car.glb", "exports/../../outside-stage/car.glb"):
        cli("stage", "rally-v2", "--to", str(to), fail="path-outside-project")
    assert not outside.exists()
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        assert all(
            r == receipt
            for r in pool.map(lambda _: cli("publish", fixed, "rally-v2"), range(4))
        )
        results = list(
            pool.map(
                lambda _: cli("propose", "street", "--intent", "Parallel order"),
                range(4),
            )
        )
        orders = {r["candidate"] for r in results}
        assert len(orders) == 1 and len(cli("history", orders.pop())["order"]) == 1

    # After a crash the transaction rolls back. A missing projection can be rebuilt.
    subprocess.run(
        [
            sys.executable,
            "-c",
            "import sqlite3,os,sys; c=sqlite3.connect(sys.argv[1]); c.execute('BEGIN IMMEDIATE'); "
            "c.execute(\"INSERT INTO records VALUES ('editions','crashed',x'00')\"); os._exit(0)",
            str(db),
        ],
        check=True,
    )
    assert "crashed" not in {e["edition"] for e in cli("where-used", "nose.stock@1")["uses"]}
    export = project / receipt["glb"]
    export.unlink()
    assert cli("publish", fixed, "rally-v2") == receipt
    assert hashlib.sha256(export.read_bytes()).hexdigest() == receipt["sha256"]
    assert cli("publish", stock, "rally-v2", fail="edition-immutable")["candidate"] == fixed

    # A later ruling needs one live ground. Compare at the scope used by the measurement.
    def observe(note, label):
        return cli(
            "evidence",
            "stock",
            "WheelFL.pivot",
            "mechanic",
            note,
            "--depends-on",
            "part:WheelFL",
            "--label",
            label,
        )["id"]

    first, second = observe("Bench inspection", "bench"), observe("Second hub measurement", "hub")
    cli("evidence", "stock", "WheelFL.pivot", "mechanic", "Again", "--label", "hub", fail="name-taken")
    cli(
        "decide",
        "stock",
        "WheelFL.pivot",
        "inspector",
        "accept",
        "Independent measurements",
        "--support",
        "bench",
        "--support",
        "hub",
    )
    compare = cli("compare", stock, fixed)
    assert compare["selections"] == [
        dict(role="Front", before="nose.stock@1", after="nose.sport@2")
    ]
    assert all(
        r["asset_inputs_match"]
        for r in compare["observations"]
        if r["id"] in (first, second)
    )
    for label in ("bench", "hub"):
        effects = cli("withdraw", "stock/" + label, "mechanic", "Measurement setup withdrawn")["effects"]
        moved = [(d["scope"], d["from"], d["to"]) for d in effects["decisions"]]
        assert moved == ([] if label == "bench" else [("WheelFL.pivot", "accept", "needs-review")])
        assert effects["editions"] == []
    cli("withdraw", "stock/hub", "mechanic", "Twice", fail="already-withdrawn")
    blocked = cli("publish", stock, "late", fail="release-blocked")
    assert [b["scope"] for b in blocked["blocking"]] == ["WheelFL.pivot"]
    historical = cli("history", "rally-v1")
    assert historical["at_release"] == releases["rally-v1"]
    assert historical["at_release"]["review_order"] != historical["order"]

    # A new policy applies to new editions, while the earlier edition remains recoverable.
    catalog = project / "botty.json"
    original = catalog.read_bytes()
    assert "car.lighting" in cli("policy", "--require", "car.lighting")["required"]
    assert cli("publish", fixed, "after-policy", fail="release-blocked")["missing"] == ["car.lighting"]
    assert cli("publish", fixed, "rally-v2") == receipt
    cli("policy", "--unrequire", "car.lighting")
    assert catalog.read_bytes() == original
    # Malformed policy edits are refused before botty.json changes.
    for edit in (["--condition", "car.lighting.mood=dark"], ["--condition", "car.lighting.loaded=maybe"],
                 ["--condition", "lighting=night"], ["--concession", "car.lighting"]):
        assert cli("policy", *edit, fail="invalid-policy-edit")["option"] == edit[0][2:], edit
    assert catalog.read_bytes() == original
    refused = cli("check", "rally", "--baseline", "rally-v2", "--preserve", "Front", fail="preflight")
    assert violations(refused) == {("preserved-changed", "Front")}
    updated = json.loads(original)
    updated["parts"]["nose.stock@1"] = updated["parts"]["nose.sport@2"]
    catalog.write_text(json.dumps(updated))
    assert ("source-rebind", "parts.nose.stock@1") in violations(cli("propose", "rally", fail="preflight"))
    updated = json.loads(original)
    updated["pins"]["parts/rally-v1.glb"] = "0" * 64
    catalog.write_text(json.dumps(updated))
    assert ("stale-pin", "pins.parts/rally-v1.glb") in violations(cli("propose", "rally", fail="preflight"))
    catalog.write_bytes(original)
    assert cli("schema")["catalog"] == json.loads(
        (ROOT / "docs/catalog.schema.json").read_text()
    )

    # Interrupted attachment copies and corrupt receipts must be visible to the reader.
    attached = next(
        e["attachment"]["sha256"]
        for e in cli("history", fixed)["records"].values()
        if e.get("attachment")
    )
    blob = project / ".botty-shop/attachments" / attached
    old = blob.read_bytes()
    blob.write_bytes(b"incomplete")
    assert cli("history", fixed, fail="digest-mismatch")["collection"] == "attachments"
    blob.write_bytes(old)
    # The ledger refuses in-place edits at write time, even through raw SQL,
    # and a review head cannot be rewound past later events.
    tampered = dict(receipt, dispositions=[])
    rewrite = "UPDATE records SET value=? WHERE collection='editions' AND key='rally-v2'"
    first = cli("history", fixed)["order"][0]
    rewind = "UPDATE records SET value=? WHERE collection='heads' AND key=?"
    with sqlite3.connect(db) as conn:
        for sql, params in [
            (rewrite, (json.dumps(tampered).encode(),)),
            ("DELETE FROM records WHERE collection='releases'", ()),
            (rewind, (first.encode(), fixed)),
            ("DELETE FROM records WHERE collection='heads'", ()),
        ]:
            try:
                conn.execute(sql, params)
            except sqlite3.IntegrityError as e:
                assert "append-only ledger" in str(e), e
            else:
                raise AssertionError("ledger accepted " + sql)
    assert cli("publish", fixed, "rally-v2") == receipt
    # Removing the guard needs schema access. Readers still detect the edited receipt.
    with sqlite3.connect(db) as conn:
        conn.execute("DROP TRIGGER records_append_only_update")
        conn.execute(rewrite, (json.dumps(tampered).encode(),))
    cli("where-used", "wheel.fl@1", fail="digest-mismatch")
    cli("publish", fixed, "rally-v2", fail="digest-mismatch")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        exercise(Path(tmp) / "cli")
        run(Path(tmp) / "agent", mcp=True)
    print(
        "Verified rollback, concurrent writers, historical releases, preservation, corruption and stdio parity."
    )
