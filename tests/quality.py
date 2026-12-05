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
from coachworks import prepare  # noqa: E402 (local tools directory)

CLEARANCE = "Front-left arch clearance (m)"


def run(project):
    def cli(*args, fails=False):
        p = subprocess.run(
            [BIN, "--project", project, *args], text=True, capture_output=True
        )
        assert bool(p.returncode) == fails, (args, p.stderr)
        return p.stderr if fails else json.loads(p.stdout)

    def tires(part):
        return sum((["--set", f"Wheel{c}__Tire={part}"] for c in ("FL", "FR", "RL", "RR")), [])

    prepare("panel-van", project)
    config = project / "botty.json"
    catalog = json.loads(config.read_text())
    catalog["policy"] = {
        "required": ["car.clearance"],
        "concessions": {"car.clearance": "quality"},
        "roles": {"lea": ["quality"]},
    }
    config.write_text(json.dumps(catalog))

    # Oversized tires overlap the arches. The NCR holds the trial and its repair
    # until a fresh passing report on the repair closes it.
    cli("propose", "panel-van", *tires("tire.oversize@1"), "--name", "oversize")
    failed = cli("inspect-fit", "oversize", "clearance.json", "--name", "oversize-fit")
    assert failed["report"]["status"] == "fail"
    cli("open-ncr", "oversize-tires", "oversize-fit", CLEARANCE, "Fit the stock tire size")
    cli("publish", "oversize", "retail", fails=True)
    cli("propose", "panel-van", "--baseline", "oversize", "--name", "repair")
    assert "Open nonconformances" in cli("publish", "repair", "corrected", fails=True)
    cli("inspect-fit", "repair", "clearance.json", "--name", "repair-fit")
    cli("reinspect", "oversize-tires", "repair-fit", "Refit the stock tires and measure")
    assert not cli("holds", "repair") and cli("holds", "oversize")
    assert "Required inspections" in cli("publish", "repair", "corrected", fails=True)
    cli("evidence", "repair", "car.clearance", "tester", "Clears", "--fit-report", "repair-fit", "--name", "cleared")
    cli("decide", "repair", "car.clearance", "reviewer", "accept", "Clears", "--support", "cleared")
    cli("publish", "repair", "corrected")
    fixed = "repair"

    # Plus-size tires clear the arches at rest by less than the plan keeps for
    # travel. A concession ships them to a static preview build range only.
    cli("propose", "panel-van", *tires("tire.plus-size@1"), "--name", "plus")
    short = cli("inspect-fit", "plus", "clearance.json", "--name", "plus-fit")["report"]
    assert all(f["status"] == "fail" and abs(f["value"] - 0.015) < 0.0005 for f in short["findings"])
    cli("open-ncr", "plus-size", "plus-fit", CLEARANCE, "Fit tires that keep 25 mm of clearance")
    cli("evidence", "plus", "car.clearance", "tester", "Failed plan", "--fit-report", "plus-fit", "--name", "short")
    cli("decide", "plus", "car.clearance", "reviewer", "reject", CLEARANCE, "--support", "short")
    cli("publish", "plus", "retail", fails=True)
    grant = (
        "plus-size",
        "plus",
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
    assert "concession authority" in cli("concession", grant[0], grant[1], "maker", *grant[2:], fails=True)
    cli("concession", grant[0], grant[1], "lea", *grant[2:])

    def publish(edition, pack, build, fails=False):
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
            fails=fails,
        )

    assert publish("preview4", "preview", 4)["concessions"][0]["ncr"] == "plus-size"
    # verify replays the release with its concession waiving the rejection,
    # against the holds in force at publication.
    replayed = cli("verify", "preview4")["release"]
    assert replayed["evidence_gate_open"] and replayed["holds"] == ["plus-size"]
    publish("preview6", "preview", 6, True)
    publish("retail4", "retail", 4, True)
    catalog["policy"]["requirements"] = {
        "car.dusk": {
            "revision": "night-1",
            "camera": "chase",
            "lighting": "dusk",
            "approver_role": "quality",
            "independent": True,
        }
    }
    config.write_text(json.dumps(catalog))

    def photo(observer, camera="chase", source=None):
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
            *extra,
        )["id"]

    def approve(grounds, who="lea", fails=False):
        return cli(
            "decide",
            fixed,
            "car.dusk",
            who,
            "accept",
            "Dusk review",
            *sum((["--support", g] for g in grounds), []),
            fails=fails,
        )

    garage = photo("artist", "garage")
    approve([garage], fails=True)
    approve([photo("captioner", source=garage)], fails=True)
    approve([photo("lea")], fails=True)
    original = photo("artist")
    approve([original], who="artist", fails=True)
    a, b = photo("one", source=original), photo("two", source=original)
    approve([a, b])
    cli("publish", fixed, "night-release")
    cli("withdraw", fixed, original, "artist", "Capture was from another run")
    cli("publish", fixed, "night-next", fails=True)
    independent = photo("second camera")
    ruling = next(
        r for r in cli("history", fixed)["current"] if r["scope"] == "car.dusk"
    )
    cli(
        "decide",
        fixed,
        "car.dusk",
        "lea",
        "accept",
        "Independent dusk capture",
        "--support",
        independent,
        "--supersedes",
        ruling["id"],
    )
    cli("publish", fixed, "night-recovered")
    assert cli("coverage", fixed)["scopes"][-1]["status"] == "covered"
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
