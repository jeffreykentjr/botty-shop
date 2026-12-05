"""Build a portable Godot test-track pack, inspect its contents and record a signed load.

After the game run, the packager signs load.json with their Botty Shop key
(BOTTY_SHOP_PACKAGER or --packager) into load.dsse.json, a DSSE envelope that
register-load checks against the packagers botty.json pins.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from drive import deliveries

ROOT = Path(__file__).resolve().parents[1]

def shop_binary():
    """BOTTY_SHOP_BIN, else the checkout's debug build, else botty-shop on PATH."""
    built = ROOT / "target/debug/botty-shop"
    if os.environ.get("BOTTY_SHOP_BIN"):
        return os.environ["BOTTY_SHOP_BIN"]
    return str(built) if built.exists() else shutil.which("botty-shop") or str(built)

LOAD_TYPE = "application/vnd.botty-shop.load+json"
TRACK = ROOT / "demos/godot/track"
FILES = (
    "project.godot",
    "track.tscn",
    "track.gd",
    "package_loader.gd",
    "contact_track.gd",
    "course.json",
    "circuit.json",
)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def observe(engine, pack, mode, cwd):
    flags, prefix = (
        (["--", "--inventory"], "INVENTORY ") if mode == "inventory" else ([], "LOAD ")
    )
    run = subprocess.run(
        [engine, "--headless", "--main-pack", str(pack), "--quit-after", "8", *flags],
        cwd=cwd,
        capture_output=True,
        text=True,
        timeout=30,
    )
    for line in run.stdout.splitlines():
        if line.startswith(prefix) and run.returncode == 0:
            return json.loads(line[len(prefix) :])
    raise RuntimeError(run.stderr + run.stdout)


def sign(packager, load):
    """The DSSE envelope of `load` signed with the packager's key."""
    signed = subprocess.run(
        [shop_binary(), "key", "sign", packager, str(load), "--type", LOAD_TYPE],
        capture_output=True,
        text=True,
    )
    if signed.returncode:
        raise RuntimeError(signed.stderr)
    return signed.stdout


def build(engine, rows, edition, fallback, output, fault, animations, staged=False, packager=None):
    packager = packager or os.environ.get("BOTTY_SHOP_PACKAGER")
    if not packager:
        raise ValueError("Name the packager's signing key with --packager or BOTTY_SHOP_PACKAGER")
    model, receipt, _ = rows[edition]
    alt, alt_receipt, _ = rows[fallback]
    recipe = {
        "edition": edition,
        "candidate": receipt["candidate"],
        "glb_sha256": sha(model),
        "fallback_edition": fallback,
        "fallback_sha256": alt_receipt["sha256"],
        "godot": subprocess.check_output([engine, "--version"], text=True).strip(),
        "target": "desktop-pck",
        "options": {"create_animations": animations},
        "exporter": {name: sha(TRACK / name) for name in (*FILES, "pack_files.gd")},
    }
    if staged:
        recipe["subject"] = "staged"
    output = output.resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    if output.exists():
        raise FileExistsError(output)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        staging = Path(tmp)
        source = staging / "source"
        result = staging / "result"
        run = staging / "run"
        for d in (source, result, run):
            d.mkdir()
        for name in FILES:
            shutil.copyfile(TRACK / name, source / name)
        (source / "recipe.json").write_text(
            json.dumps(recipe, sort_keys=True, indent=2) + "\n"
        )
        shutil.copyfile(alt, source / "fallback.car")
        if fault != "missing":
            shutil.copyfile(alt if fault == "old" else model, source / "requested.car")
        pack = result / "track.pck"
        packed = subprocess.run(
            [
                engine,
                "--headless",
                "--path",
                str(TRACK),
                "--script",
                "res://pack_files.gd",
                "--",
                str(source),
                str(pack),
            ],
            capture_output=True,
            text=True,
        )
        if packed.returncode:
            raise RuntimeError(packed.stderr + packed.stdout)
        entries = observe(engine, pack, "inventory", run)
        if entries != {p.name: sha(p) for p in source.iterdir()}:
            raise ValueError("Pack inventory differs from staged files")
        load = observe(engine, pack, "load", run)
        load["package_sha256"] = sha(pack)
        if entries[load["selected_resource"]] != load["selected_sha256"]:
            raise ValueError(
                f"Runtime and package disagree: {load}, expected {sha(pack)} and {entries[load['selected_resource']]}"
            )
        for name, value in (
            ("recipe", recipe),
            ("manifest", {"sha256": sha(pack), "entries": entries}),
            ("load", load),
        ):
            (result / (name + ".json")).write_text(
                json.dumps(value, indent=2, sort_keys=True) + "\n"
            )
        (result / "load.dsse.json").write_text(sign(packager, result / "load.json"))
        result.rename(output)
    print(
        f"{edition}: loaded {load['selected_resource']} ({load['selected_sha256'][:12]})"
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("edition")
    parser.add_argument("output", type=Path)
    parser.add_argument("--fallback", default="rally-v1")
    parser.add_argument("--fixture", choices=("old", "missing"))
    parser.add_argument("--create-animations", action="store_true")
    parser.add_argument(
        "--project",
        type=Path,
        help="Package an edition or staged candidate from this project",
    )
    parser.add_argument(
        "--candidate", help="Inspect a staged candidate before its first publication"
    )
    parser.add_argument(
        "--packager", help="Sign load.json with this key; defaults to BOTTY_SHOP_PACKAGER"
    )
    args = parser.parse_args()
    engine = os.environ.get("GODOT_BIN", "godot")
    if not shutil.which(engine):
        parser.error(f"Godot not found ({engine}); install Godot 4 or set GODOT_BIN")
    rows = deliveries()
    if args.candidate and not args.project:
        parser.error("--candidate requires --project")
    if args.project:
        binary = shop_binary()

        def cli(*command):
            return json.loads(
                subprocess.check_output([binary, "--project", args.project, "--json", *command])
            )

        receipt = cli("stage", args.candidate or args.edition)
        if args.edition == args.fallback:
            parser.error("Choose distinct requested and fallback names")
        rows[args.edition] = (args.project / receipt["glb"], receipt, "Project")
    if args.edition not in rows or args.fallback not in rows:
        parser.error("Unknown edition in release inventory")
    build(
        engine,
        rows,
        args.edition,
        args.fallback,
        args.output,
        args.fixture,
        args.create_animations,
        staged=bool(args.candidate),
        packager=args.packager,
    )


if __name__ == "__main__":
    main()
