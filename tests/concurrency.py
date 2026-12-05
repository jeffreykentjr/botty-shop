"""Parallel writers and readers on one project: eight proposals at once, and reads while a writer holds the lock."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
from threading import Barrier
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def cli(project, *args, timeout=None):
    q = subprocess.run(
        [BIN, "--project", project, "--json", *args],
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    assert q.returncode == 0, (args, q.stderr)
    return json.loads(q.stdout)


def proposals(project):
    """Eight agents propose at once. Each composes its GLB before taking the
    write lock, so all eight are stored."""
    gate = Barrier(8)

    def propose(i):
        gate.wait()
        return cli(project, "propose", "rally", "--set", "Front=nose.sport@2",
                   "--intent", f"Sport nose, look {i}", "--name", f"look-{i}")

    with ThreadPoolExecutor(8) as pool:
        stored = list(pool.map(propose, range(8)))
    assert all(s["stored"] for s in stored)
    listed = {c["candidate"] for c in cli(project, "list", "candidates")}
    assert {s["candidate"] for s in stored} <= listed and len(listed) == 8, listed
    # Every proposal composed the same bytes.
    assert len({s["bom"]["file"]["sha256"] for s in stored}) == 1


def reads_under_lock(project):
    """A query returns while another writer holds the write lock, and sees
    the ledger as it was before that writer's transaction."""
    reads = [("where-used", "nose.sport@2"), ("list", "candidates"), ("verify",)]
    before = {read: cli(project, *read) for read in reads}
    writer = sqlite3.connect(project / ".botty-shop/ledger.sqlite", isolation_level=None)
    writer.execute("BEGIN EXCLUSIVE")
    writer.execute("INSERT INTO records VALUES ('probe', 'held', x'00')")
    try:
        for read in reads:
            start = time.monotonic()
            assert cli(project, *read, timeout=10) == before[read], read
            assert time.monotonic() - start < 10
    finally:
        writer.execute("ROLLBACK")
        writer.close()


with tempfile.TemporaryDirectory() as tmp:
    project = Path(tmp) / "shop"
    cli(project, "init")
    proposals(project)
    reads_under_lock(project)
    print("Eight concurrent proposals stored; reads answered while a writer held the lock.")
