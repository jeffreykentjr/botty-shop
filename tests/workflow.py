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
from showcase import run  # noqa: E402

BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def exercise(project):
    cases, releases = run(project)
    db = project / ".botty-shop/ledger.sqlite"

    def cli(*args, fail=None):
        result = subprocess.run(
            [BIN, "--project", project, *args], capture_output=True, text=True
        )
        if fail:
            assert result.returncode and fail in result.stderr, (args, result.stderr)
            return
        assert result.returncode == 0, (args, result.stderr)
        return json.loads(result.stdout)

    stock = cli("history", cases["rally-v1"])["candidate"]
    fixed = cli("history", cases["rally-v2"])["candidate"]
    receipt = releases["rally-v2"]

    # Labels resolve to digests before a command runs and bind once, to one record of one kind.
    assert cli("history", "sport-nose")["candidate"] == fixed
    again = cli("propose", "rally", "--name", "stock", "--intent", "Establish the stock rally edition")
    assert again["candidate"] == stock
    cli("propose", "rally", "--name", "stock", fail="Label stock already names another record")
    cli("propose", "street", "--name", "rally-v1", fail="Label rally-v1 is an edition of another candidate")
    cli("publish", "street", "stock", fail="Edition name is a label of another record")
    cli(
        "decide", "sport-nose", "WheelFL.fit", "reviewer", "accept", "Fit report as ground",
        "--support", "rally-v2-fit", fail="Label rally-v2-fit names a fit report, not an observation",
    )
    cli("stage", "no-such-label", fail="No digest or label no-such-label")
    cli("check", "rally", "--name", "draft", fail="Only propose stores a candidate to label")
    staged = cli("stage", "rally-v2", "--output", "exports/rally-v2.glb")
    assert (project / staged["output"]).read_bytes() == (project / staged["glb"]).read_bytes()
    cli("stage", "rally-v2", "--output", "../outside.glb", fail="Path outside project")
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
    cli("publish", stock, "rally-v2", fail="immutable")

    # A later ruling needs one live ground. Compare at the scope used by the measurement.
    def observe(note):
        return cli(
            "evidence",
            stock,
            "WheelFL.pivot",
            "mechanic",
            note,
            "--depends-on",
            "part:WheelFL",
        )["id"]

    first, second = observe("Bench inspection"), observe("Second hub measurement")
    cli(
        "decide",
        stock,
        "WheelFL.pivot",
        "inspector",
        "accept",
        "Independent measurements",
        "--support",
        first,
        "--support",
        second,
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
    for key in (first, second):
        cli("withdraw", stock, key, "mechanic", "Measurement setup withdrawn")
        state = next(
            r["status"]
            for r in cli("history", stock)["current"]
            if r["scope"] == "WheelFL.pivot"
        )
        assert state == ("accept" if key == first else "needs-review")
    cli("publish", stock, "late", fail="Release blocked")
    historical = cli("history", "rally-v1")
    assert historical["at_release"] == releases["rally-v1"]
    assert historical["at_release"]["review_order"] != historical["order"]

    # A new policy applies to new editions, while the earlier edition remains recoverable.
    catalog = project / "botty.json"
    original = catalog.read_bytes()
    updated = json.loads(original)
    updated["policy"]["required"].append("car.lighting")
    catalog.write_text(json.dumps(updated))
    cli("publish", fixed, "after-policy", fail="car.lighting")
    assert cli("publish", fixed, "rally-v2") == receipt
    catalog.write_bytes(original)
    cli(
        "check",
        "rally",
        "--baseline",
        fixed,
        "--preserve",
        "Front",
        fail="[preserved-changed] Front",
    )
    updated = json.loads(original)
    updated["parts"]["nose.stock@1"] = updated["parts"]["nose.sport@2"]
    catalog.write_text(json.dumps(updated))
    cli("propose", "rally", fail="[source-rebind] parts.nose.stock@1")
    updated = json.loads(original)
    updated["pins"]["parts/rally-v1.glb"] = "0" * 64
    catalog.write_text(json.dumps(updated))
    cli("propose", "rally", fail="[stale-pin] pins.parts/rally-v1.glb")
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
    cli("history", fixed, fail="attachment digest mismatch")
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
    cli("where-used", "wheel.fl@1", fail="Release record digest mismatch")
    cli("publish", fixed, "rally-v2", fail="Release record digest mismatch")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        exercise(Path(tmp) / "cli")
        run(Path(tmp) / "agent", mcp=True)
    print(
        "Verified rollback, concurrent writers, historical releases, preservation, corruption and stdio parity."
    )
