"""Verify nonconformance inheritance, scoped exceptions, and evidence withdrawal."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))
sys.path.insert(0, str(ROOT / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
from coachworks import prepare  # noqa: E402 (local tools directory)

CLEARANCE = "Front-left arch clearance (m)"


def run(project):
    def cli(*args, fail=None):
        p = subprocess.run(
            [BIN, "--project", project, "--json", *args], text=True, capture_output=True
        )
        assert bool(p.returncode) == bool(fail), (args, p.stdout, p.stderr)
        result = json.loads(p.stdout)
        if fail:
            assert result["code"] == fail, (args, result)
        return result

    def tires(part):
        return sum((["--set", f"Wheel{c}__Tire={part}"] for c in ("FL", "FR", "RL", "RR")), [])

    prepare("panel-van", project)
    keys.trust(project, "tester", "reviewer", "artist", "one", "two", "captioner", "second camera")
    keys.trust(project, "lea", roles=["quality"])
    cli("policy", "--require", "car.clearance", "--concession", "car.clearance=quality")

    # Oversized tires overlap the arches. The NCR holds the trial and its repair
    # until a fresh passing report on the repair closes it.
    cli("propose", "panel-van", *tires("tire.oversize@1"), "--name", "oversize")
    failed = cli("inspect-fit", "oversize", "clearance.json")
    assert failed["report"]["status"] == "fail"
    opened = cli("open-ncr", "oversize-tires", "oversize", CLEARANCE, "Fit the stock tire size")
    assert opened["report"] == failed["id"]
    assert cli("publish", "oversize", "retail", fail="open-nonconformance")["ncrs"] == ["oversize-tires"]
    cli("propose", "panel-van", "--baseline", "oversize", "--name", "repair")
    cli("publish", "repair", "corrected", fail="open-nonconformance")
    # The repair's report does not fail the characteristic, so it cannot open one.
    cli("open-ncr", "repair-tires", "repair", CLEARANCE, "Nothing to hold", fail="unknown-handle")
    cli("inspect-fit", "repair", "clearance.json")
    cli("reinspect", "oversize-tires", "repair", "Refit the stock tires and measure")
    assert not cli("holds", "repair") and cli("holds", "oversize")
    assert cli("publish", "repair", "corrected", fail="release-blocked")["missing"] == ["car.clearance"]
    cli("evidence", "repair", "car.clearance", "tester", "Clears", "--fit-report", "repair", "--label", "cleared")
    cli("decide", "repair", "car.clearance", "reviewer", "accept", "Clears", "--support", "cleared")
    cli("publish", "repair", "corrected")
    fixed = "repair"

    # Plus-size tires clear the arches at rest by less than the plan keeps for
    # travel. A concession ships them to a static preview build range only.
    cli("propose", "panel-van", *tires("tire.plus-size@1"), "--name", "plus")
    short = cli("inspect-fit", "plus", "clearance.json")["report"]
    assert all(f["status"] == "fail" and abs(f["value"] - 0.015) < 0.0005 for f in short["findings"])
    cli("open-ncr", "plus-size", "plus", CLEARANCE, "Fit tires that keep 25 mm of clearance")
    cli("evidence", "plus", "car.clearance", "tester", "Failed plan", "--fit-report", "plus", "--label", "short")
    cli("decide", "plus", "car.clearance", "reviewer", "reject", CLEARANCE, "--support", "short")
    cli("publish", "plus", "retail", fail="open-nonconformance")
    grant = (
        "Static garage preview only",
        "--pack",
        "preview",
        "--platform",
        "desktop",
        "--first",
        "4",
        "--last",
        "5",
    )
    refused = cli("concession", "plus-size", "maker", *grant, fail="lacks-authority")
    assert refused["role"] == "quality"
    assert cli("concession", "plus-size", "lea", *grant)["candidate"] == cli("show", "plus")["candidate"]

    def publish(edition, pack, build, fail=None):
        return cli(
            "publish",
            "plus",
            edition,
            "--pack",
            pack,
            "--platform",
            "desktop",
            "--build",
            str(build),
            fail=fail,
        )

    assert publish("preview4", "preview", 4)["concessions"][0]["ncr"] == "plus-size"
    # verify replays the release with its concession waiving the rejection,
    # against the holds in force at publication.
    replayed = cli("verify", "preview4")["release"]
    assert replayed["evidence_gate_open"] and replayed["holds"] == ["plus-size"]
    publish("preview6", "preview", 6, "open-nonconformance")
    publish("retail4", "retail", 4, "open-nonconformance")
    cli(
        "policy",
        *("--condition", "car.dusk.revision=night-1"),
        *("--condition", "car.dusk.camera=chase"),
        *("--condition", "car.dusk.lighting=dusk"),
        *("--condition", "car.dusk.approver_role=quality"),
        *("--condition", "car.dusk.independent=true"),
    )

    def photo(observer, label, camera="chase", source=None):
        extra = ("--source-observation", source) if source else ()
        return cli(
            "evidence",
            fixed,
            "car.dusk",
            observer,
            "Car is readable",
            "--camera",
            camera,
            "--lighting",
            "dusk",
            "--requirement",
            "night-1",
            "--label",
            label,
            *extra,
        )["handle"].split("/")[-1]

    def approve(grounds, who="lea", fail=None):
        return cli(
            "decide",
            fixed,
            "car.dusk",
            who,
            "accept",
            "Dusk review",
            *sum((["--support", g] for g in grounds), []),
            fail=fail,
        )

    garage = photo("artist", "garage", "garage")
    approve([garage], fail="acceptance-lacks-evidence")
    approve([photo("captioner", "caption", source=garage)], fail="acceptance-lacks-evidence")
    approve([photo("lea", "self")], fail="acceptance-lacks-evidence")
    original = photo("artist", "chase")
    approve([original], who="artist", fail="acceptance-lacks-evidence")
    a, b = photo("one", "one", source=original), photo("two", "two", source=original)
    approved = approve([a, b])
    cli("publish", fixed, "night-release")
    withdrawn = cli("withdraw", f"{fixed}/{original}", "artist", "Capture was from another run")
    assert [(d["scope"], d["to"]) for d in withdrawn["effects"]["decisions"]] == [("car.dusk", "needs-review")]
    assert withdrawn["effects"]["editions"] == ["night-release"]
    cli("publish", fixed, "night-next", fail="release-blocked")
    independent = photo("second camera", "second")
    replaced = cli(
        "decide",
        fixed,
        "car.dusk",
        "lea",
        "accept",
        "Independent dusk capture",
        "--support",
        independent,
        "--supersedes",
        "current",
    )
    assert replaced["record"]["supersedes"] == approved["id"]
    cli("publish", fixed, "night-recovered")
    assert cli("coverage", fixed, "--status", "covered")["scopes"][-1]["scope"] == "car.dusk"
    assert cli("history", "night-release")["at_release"]["edition"] == "night-release"
    # Each edition still replays under the policy it was published with,
    # though the policy and evidence changed afterward.
    for edition in ("corrected", "preview4", "night-release", "night-recovered"):
        assert cli("verify", edition)["verified"], edition
    print(
        "Nonconformance containment, repair, concession expiry and delegated independent coverage verified."
    )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        run(Path(tmp) / "van")
