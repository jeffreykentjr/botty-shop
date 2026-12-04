"""Exercise exported game loads, including stale bytes and fallbacks."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from drive import deliveries
from package_car import build
from showcase import run

with tempfile.TemporaryDirectory() as tmp:
    project = Path(tmp) / "garage"
    run(project)
    binary = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))
    engine = os.environ.get("GODOT_BIN", "godot")
    rows = deliveries()

    def cli(*args, ok=True):
        p = subprocess.run(
            [binary, "--project", project, *args], capture_output=True, text=True
        )
        assert (p.returncode == 0) == ok, (args, p.stderr)
        return json.loads(p.stdout) if ok else p.stderr

    loads = {}
    for name in ("correct", "old", "missing", "variant"):
        build(
            engine,
            rows,
            "rally-v2",
            "rally-v1",
            project / name,
            name if name in ("old", "missing") else None,
            name == "variant",
        )
        loads[name] = cli("register-load", name, name)
        assert cli("register-load", name, name) == loads[name]
    assert loads["correct"]["selected_sha256"] == loads["correct"]["requested_sha256"]
    assert loads["old"]["selected_sha256"] != loads["correct"]["selected_sha256"]
    assert loads["old"]["selected_sha256"] == loads["missing"]["selected_sha256"]
    assert loads["missing"]["fallback_reason"] and not loads["old"]["fallback_reason"]
    assert loads["correct"]["recipe_sha256"] != loads["variant"]["recipe_sha256"]
    assert len(cli("loads", "rally-v2")) == 4
    cli("register-load", "correct", "missing", ok=False)
    baseline = cli("history", "rally-v1")["at_release"]["candidate"]
    cli(
        "request",
        "winter",
        baseline,
        "Try new nose",
        "--alternative",
        "fleet",
        "--alternative",
        "rally",
    )
    args = (
        "propose",
        "rally",
        "--baseline",
        baseline,
        "--request",
        "winter",
        "--set",
        "Front=nose.sport@2",
    )
    candidate = cli(*args)["candidate"]
    cli("resolve-request", "winter", "fleet", "maker", "reject", "family")
    decision = (
        "resolve-request",
        "winter",
        "rally",
        "maker",
        "accept",
        "winter-pack",
        "--candidate",
        candidate,
    )
    assert cli(*decision) == cli(*decision)
    assert len(cli("show-request", "winter")["decisions"]) == 2
    print(
        "Recovered requested, stale and fallback loads; request and event retries are stable."
    )
    target = ("--pack", "winter", "--platform", "console")
    window = (*target, "--first", "1042", "--last", "1099")
    fixed = cli("history", "rally-v2")["at_release"]["candidate"]
    change = ("schedule", "new-nose", baseline, fixed, "maker", "New grille", *window)
    assert cli(*change) == cli(*change)
    for pack, platform, build_number in [
        ("winter", "console", "1041"),
        ("winter", "desktop", "1042"),
        ("summer", "console", "1042"),
    ]:
        assert not cli("orders", "rally", pack, platform, build_number)
    assert cli("orders", "rally", "winter", "console", "1099")[0]["name"] == "new-nose"
    assert "different selection" in cli(
        "publish", baseline, "wrong", *target, "--build", "1042", ok=False
    )
    assert (
        cli("publish", fixed, "corrected", *target, "--build", "1042")["orders"][0][
            "name"
        ]
        == "new-nose"
    )
    rollback = (
        "schedule",
        "restore",
        fixed,
        baseline,
        "maker",
        "Restore old grille",
        *target,
        "--first",
        "1080",
        "--last",
        "1099",
    )
    assert "Conflicting order" in cli(*rollback, ok=False)
    cli("queue-package", "pending-console", fixed, "winter", "console", "1081")
    cli("queue-package", "pending-desktop", fixed, "winter", "desktop", "1081")
    cli(*rollback, "--supersedes", "new-nose")
    cli(
        "schedule",
        "parallel-restore",
        fixed,
        baseline,
        "maker",
        "Second pack stream",
        *target,
        "--first",
        "1083",
        "--last",
        "1084",
    )
    queued = cli("package-queue", "--order", "restore")
    assert len(queued) == 1 and queued[0]["job"] == "pending-console"
    assert (
        queued[0]["status"] == "requires restaging"
        and queued[0]["conflicts"][0]["position"] == "Front"
    )
    assert (
        next(j["status"] for j in cli("package-queue") if j["job"] == "pending-desktop")
        == "selection current"
    )
    assert cli("orders", "rally", "winter", "console", "1080")[0]["name"] == "restore"
    for instance in ("tour", "league"):
        cli("service", instance, instance + "-start", "old", "Original installation")
    update = (
        "service",
        "tour",
        "upgrade",
        "correct",
        "Fit revised grille",
        "--previous",
        "tour-start",
    )
    assert cli(*update) == cli(*update)
    assert "Save changed" in cli(
        "service",
        "tour",
        "late",
        "missing",
        "Stale writer",
        "--previous",
        "tour-start",
        ok=False,
    )
    cli(
        "service",
        "tour",
        "return",
        "missing",
        "Restore original",
        "--previous",
        "upgrade",
    )
    assert len(cli("garage-history", "tour")) == 3
    impacted = cli("impact", "nose.stock@1")
    by_save = {s["instance"]: s for s in impacted["saves"]}
    assert [e["status"] for e in by_save["tour"]["history"]] == [
        "affected",
        "unaffected",
        "affected",
    ]
    assert by_save["league"]["current"]["status"] == "affected"
    assert any(
        e["edition"] == "street-v1" and e["installation"] == "unknown"
        for e in impacted["editions"]
    )
    print(
        "Target bounds, rollback, stale writers, actual and unknown installations verified."
    )
    review = cli("history", "rally-v2")
    ruling = next(
        r for r in review["at_release"]["dispositions"] if r["scope"] == "car.engine"
    )
    ground = review["records"][ruling["id"]]["support"][0]
    cli("withdraw", fixed, ground, "reviewer", "Recheck exported car")
    audit = cli("trace-forward", ground)
    assert audit["withdrawn"]
    at = next(e for e in audit["editions"] if e["edition"] == "rally-v2")["decisions"][
        0
    ]
    assert (
        at["at_release"]["status"] == "accept"
        and at["current"]["status"] == "needs-review"
    )
    traced = {x["load"]: x for x in audit["installations"]}
    assert (
        traced["correct"]["status"] == "affected"
        and traced["old"]["status"] == "unaffected"
    )
    saved = cli("trace-back", "tour")["history"]
    assert saved[1]["possible_releases"][0]["edition"] == "rally-v2"
    assert all(r["edition"] != "rally-v2" for r in saved[0]["possible_releases"])
    config = project / "botty.json"
    cat = json.loads(config.read_text())
    cat["policy"] = {
        "required": [],
        "requirements": {"car.engine": {"revision": "pack@1", "loaded": True}},
    }
    config.write_text(json.dumps(cat))
    new = cli("propose", "street", "--finish", "ochre")["candidate"]
    assert cli("coverage", new)["scopes"][0]["status"] == "uncovered"
    assert "Required inspections" in cli("publish", new, "first-article-pack", ok=False)
    subprocess.run(
        [
            sys.executable,
            ROOT / "tools/package_car.py",
            "first-article-pack",
            project / "stage-pack",
            "--project",
            project,
            "--candidate",
            new,
        ],
        check=True,
    )
    obs = cli("register-load", "stage-pass", "stage-pack")
    assert (
        obs["edition"] is None
        and obs["subject"] == "staged"
        and obs["candidate"] == new
    )
    assert cli("loads", new)[0]["event"] == "stage-pass"
    ev = cli(
        "evidence",
        new,
        "car.engine",
        "inspector",
        "Pack loaded staged car",
        "--load-event",
        "stage-pass",
        "--requirement",
        "pack@1",
    )["id"]
    cli(
        "decide",
        new,
        "car.engine",
        "reviewer",
        "accept",
        "Observed packaged car",
        "--support",
        ev,
    )
    assert cli("coverage", new)["scopes"][0]["grounds"][0]["status"] == "applicable"
    cli("publish", new, "first-article-pack")
    cat["policy"]["requirements"]["car.engine"]["revision"] = "pack@2"
    config.write_text(json.dumps(cat))
    assert (
        cli("coverage", new)["scopes"][0]["grounds"][0]["status"]
        == "outside requirement"
    )
