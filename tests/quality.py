"""Verify nonconformance inheritance, scoped exceptions, and evidence withdrawal."""

import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def run(project):
    def cli(*args, fails=False):
        p = subprocess.run(
            [BIN, "--project", project, *args], text=True, capture_output=True
        )
        assert bool(p.returncode) == fails, (args, p.stderr)
        return p.stderr if fails else json.loads(p.stdout)

    cli("init")
    config = project / "botty.json"
    catalog = json.loads(config.read_text())
    catalog["policy"] = {
        "required": [],
        "concessions": {"WheelFL.fit": "quality"},
        "roles": {"lea": ["quality"]},
    }
    config.write_text(json.dumps(catalog))
    plan = json.loads((ROOT / "kit/inspection/rally-fit.json").read_text())
    (project / "fit.json").write_text(json.dumps(plan))
    bad = cli("propose", "rally", "--mount", "WheelFL=-1.2,.42,-1.47")["candidate"]
    failed = cli("inspect-fit", bad, "fit.json")
    name = next(
        f["characteristic"]
        for f in failed["report"]["findings"]
        if f["status"] == "fail"
    )
    cli(
        "open-ncr",
        "fit-trial",
        failed["id"],
        name,
        "Reinstall wheel at approved mount",
    )
    ground = cli(
        "evidence",
        bad,
        "WheelFL.fit",
        "tester",
        "Failed plan",
        "--fit-report",
        failed["id"],
    )["id"]
    cli("decide", bad, "WheelFL.fit", "reviewer", "reject", name, "--support", ground)
    cli("publish", bad, "retail", fails=True)
    grant = (
        "concession",
        "fit-trial",
        bad,
        "lea",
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
    cli(*grant)

    def publish(edition, pack, build, fails=False):
        return cli(
            "publish",
            bad,
            edition,
            "--pack",
            pack,
            "--platform",
            "desktop",
            "--build",
            str(build),
            fails=fails,
        )

    assert publish("preview4", "preview", 4)["concessions"][0]["ncr"] == "fit-trial"
    publish("preview6", "preview", 6, True)
    publish("retail4", "retail", 4, True)
    fixed = cli("propose", "rally", "--baseline", bad)["candidate"]
    cli("publish", fixed, "corrected", fails=True)
    report = cli("inspect-fit", fixed, "fit.json")
    cli("reinspect", "fit-trial", report["id"], "Restore front mount and measure")
    assert not cli("holds", fixed) and cli("holds", bad)
    cli("publish", fixed, "corrected")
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
    print(
        "Nonconformance containment, repair, concession expiry and delegated independent coverage verified."
    )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        run(Path(tmp))
