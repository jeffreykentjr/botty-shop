"""Run the catalog fit map on every Coachworks body and write evidence/fitmap.json."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile

import coachworks

ROOT = Path(__file__).resolve().parents[1]


def fit_map(binary, body, scratch, replay):
    project = scratch / body
    coachworks.prepare(body, project)
    out = subprocess.run(
        [binary, "--project", str(project), "--json", "fit-map", *(["--replay"] if replay else [])],
        check=True,
        capture_output=True,
        text=True,
    )
    return json.loads(out.stdout)


def summary(body, report):
    findings = report["findings"]
    dead = {}
    for f in findings:
        if f["code"] == "dead-option":
            dead.setdefault(f["path"], []).append(f["part"])
    clashes = [f for f in findings if f["code"] == "clash"]
    worst = min(clashes, key=lambda f: f["clearance_mm"], default=None)
    return {
        "body": body,
        "orderable": report["orderable"],
        "fitting": report["fitting"],
        "fitting_share": int(report["fitting"]) / int(report["orderable"]),
        "base_fits": report["base_fits"],
        "base_clashes": [f for f in findings if f["code"] == "base-clash"],
        "dead_options": dead,
        "duplicate_placements": sum(f["code"] == "duplicate-placement" for f in findings),
        "worst_clash": worst,
        "facts_sha256": report["facts_sha256"],
        "replays": report.get("replays", []),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=str(ROOT / "target/debug/botty-shop"))
    parser.add_argument("--out", type=Path, default=ROOT / "evidence/fitmap.json")
    parser.add_argument("--replay", action="store_true", help="rebuild and overlap-check cars")
    parser.add_argument("bodies", nargs="*", default=list(coachworks.LIBRARY["designs"]))
    args = parser.parse_args()
    rows = []
    with tempfile.TemporaryDirectory() as tmp:
        for body in args.bodies:
            report = fit_map(args.binary, body, Path(tmp), args.replay)
            row = summary(body, report)
            rows.append(row)
            dead = sum(len(v) for v in row["dead_options"].values())
            worst = row["worst_clash"]
            print(
                f"{body:15} fits {row['fitting_share']:6.1%}  base {'fits' if row['base_fits'] else 'CLASH'}"
                f"  dead options {dead:3}"
                + (
                    f"  worst {worst['part']} vs {worst['against']} {worst['clearance_mm']} mm"
                    if worst
                    else ""
                )
                + (
                    f"  replays {sum(r['agrees'] for r in row['replays'])}/{len(row['replays'])} agree"
                    if args.replay
                    else ""
                )
            )
    motion = report["motion"]
    args.out.write_text(
        json.dumps({"motion": motion, "method": report["method"], "bodies": rows}, indent=2) + "\n"
    )


if __name__ == "__main__":
    main()
