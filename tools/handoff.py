"""Export the frozen recipe and redistributable resources of one game-car edition."""

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import tempfile
from zipfile import ZipFile, ZIP_DEFLATED

ROOT = Path(__file__).resolve().parents[1]

def shop_binary():
    """BOTTY_SHOP_BIN, else the checkout's debug build, else botty-shop on PATH."""
    built = ROOT / "target/debug/botty-shop"
    if os.environ.get("BOTTY_SHOP_BIN"):
        return os.environ["BOTTY_SHOP_BIN"]
    return str(built) if built.exists() else shutil.which("botty-shop") or str(built)

WORKER = ROOT / "geometry/worker.mjs"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def safe_path(name):
    path = PurePosixPath(name)
    if (
        not name
        or path.is_absolute()
        or ".." in path.parts
        or "\\" in name
        or str(path) != name
        or name == "."
    ):
        raise ValueError("Invalid archive path")
    return path


def encode(value):
    return (json.dumps(value, indent=2, sort_keys=True) + "\n").encode()


def export(project, edition, rights_file, dest):
    binary = shop_binary()

    def cli(*args):
        return json.loads(
            subprocess.check_output([binary, "--project", project, "--json", *args])
        )

    history = cli("history", edition, "--at-release")
    receipt = history["at_release"]
    bom = receipt["bom"]
    file = bom["file"]
    rights = json.loads(rights_file.read_text())
    payload = {}
    sources = {}
    restricted = set()
    notices = {}
    rows = {}
    for role, use in bom["slots"].items():
        rev = use["id"]
        if rev in rows:
            continue
        source = use["part"]["source"]["file"]
        known = rights.get(rev, {})
        allowed = (
            known.get("binding") == file["part_bindings"][rev]
            and known.get("distribution") == "external"
            and bool(known.get("notice", "").strip())
            and bool(known.get("license", "").strip())
        )
        closure = cli("inspect", source)["files"]
        for name, sha in closure.items():
            if file["dependencies"].get(name) != sha:
                raise ValueError("Changed source closure: " + name)
            safe_path(name)
            sources[name] = sha
            if not allowed:
                restricted.add(sha)
        if allowed:
            notice = known["notice"].encode()
            notices[digest(notice)] = notice
        rows[rev] = {
            "binding": file["part_bindings"][rev],
            "files": closure,
            "distribution": "external" if allowed else "restricted",
            "license": known["license"] if allowed else None,
            "notice_sha256": digest(notice) if allowed else None,
        }
    if sources != file["dependencies"]:
        raise ValueError("Incomplete release closure")
    for name, sha in sources.items():
        if sha in restricted:
            continue
        data = (project / name).read_bytes()
        if digest(data) != sha:
            raise ValueError("Source changed during handoff: " + name)
        payload["sources/" + name] = data
    for sha, notice in notices.items():
        payload["notices/" + sha + ".txt"] = notice
    if not restricted:
        cli("stage", edition)
        data = (project / receipt["glb"]).read_bytes()
        if digest(data) != receipt["sha256"]:
            raise ValueError("Edition digest differs")
        payload["delivery.glb"] = data
    payload["receipt.json"] = encode(receipt)
    payload["review.json"] = encode(
        {key: history["records"][key] for key in receipt["review_order"]}
    )
    manifest = {
        "edition": edition,
        "candidate": receipt["candidate"],
        "delivery_sha256": receipt["sha256"],
        "worker_sha256": digest(WORKER.read_bytes()),
        "parts": rows,
        "withheld_sha256": sorted(restricted),
        "entries": {k: digest(v) for k, v in payload.items()},
    }
    payload["manifest.json"] = encode(manifest)
    with (
        dest.open("xb") as stream,
        ZipFile(stream, "w", compression=ZIP_DEFLATED) as archive,
    ):
        for key, value in sorted(payload.items()):
            archive.writestr(key, value)
    return manifest


def restore(archive_path, dest, restricted_sources=None):
    if dest.exists():
        raise ValueError("Choose a new restore directory")
    with (
        ZipFile(archive_path) as archive,
        tempfile.TemporaryDirectory(dir=dest.parent) as temporary,
    ):
        stage = Path(temporary) / "restored"
        stage.mkdir()
        manifest = json.loads(archive.read("manifest.json"))
        names = archive.namelist()
        if sorted(names) != sorted([*manifest["entries"], "manifest.json"]):
            raise ValueError("Archive inventory differs")
        for name, sha in manifest["entries"].items():
            data = archive.read(name)
            if digest(data) != sha:
                raise ValueError("Changed archive member: " + name)
            p = stage / safe_path(name)
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(data)
        (stage / "manifest.json").write_bytes(encode(manifest))
        receipt = json.loads((stage / "receipt.json").read_text())
        bom = receipt["bom"]
        source_dir = stage / "sources"
        missing = []
        for name, sha in bom["file"]["dependencies"].items():
            name = safe_path(name)
            target = source_dir / name
            if not target.exists() and restricted_sources is not None:
                local = restricted_sources / name
                if local.is_file() and digest(local.read_bytes()) == sha:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(local, target)
            if not target.exists():
                missing.append({"file": str(name), "sha256": sha})
            elif digest(target.read_bytes()) != sha:
                raise ValueError("Changed dependency: " + str(name))
        if not missing:
            if digest(WORKER.read_bytes()) != manifest["worker_sha256"]:
                raise ValueError("A matching geometry worker is required")
            out = stage / "rebuilt.glb"
            result = subprocess.run(
                ["node", WORKER, out],
                cwd=source_dir,
                input=encode({"slots": bom["slots"], "finish": bom["finish"]}),
                capture_output=True,
            )
            if result.returncode:
                raise ValueError(result.stderr.decode())
            if (
                digest(out.read_bytes()) != receipt["sha256"]
                or receipt["sha256"] != manifest["delivery_sha256"]
            ):
                raise ValueError("Rebuild differs from frozen edition")
        stage.rename(dest)
    return {
        "edition": receipt["edition"],
        "result": "awaiting sources" if missing else "reproduced",
        "missing": missing,
    }


def starter_rights(project, edition, dest):
    """Recognize only the exact source revisions distributed with this checkout."""
    from drive import deliveries

    known = {}
    notice = {}
    for name, (_, r, _) in deliveries().items():
        if name in ("street-v1", "rally-v1", "rally-v2"):
            license_file = ROOT / "kit/ASSET-LICENSE.txt"
        elif (ROOT / "kits/coachworks/editions" / (name + ".json")).exists():
            license_file = ROOT / "kits/coachworks/LICENSE.txt"
        else:
            license_file = ROOT / "kits/fleet/LICENSE.txt"
        for rev, signature in r["bom"]["file"]["part_bindings"].items():
            known[rev, signature] = license_file
    binary = shop_binary()
    history = json.loads(
        subprocess.check_output([binary, "--project", project, "--json", "history", edition])
    )
    for rev, sig in history["at_release"]["bom"]["file"]["part_bindings"].items():
        licence = known.get((rev, sig))
        notice[rev] = {
            "binding": sig,
            "distribution": "external" if licence else "restricted",
            "license": ("MIT" if "coachworks" in licence.parts else "CC0-1.0")
            if licence
            else "",
            "notice": licence.read_text().strip() if licence else "",
        }
    with dest.open("x") as f:
        f.write(encode(notice).decode())


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    subs = p.add_subparsers(dest="command", required=True)
    for name in ("rights", "export"):
        sub = subs.add_parser(name)
        sub.add_argument("project", type=Path)
        sub.add_argument("edition")
        sub.add_argument("rights", type=Path)
        if name == "export":
            sub.add_argument("archive", type=Path)
    sub = subs.add_parser("restore")
    sub.add_argument("archive", type=Path)
    sub.add_argument("directory", type=Path)
    sub.add_argument("--restricted-sources", type=Path)
    a = p.parse_args()
    if a.command == "rights":
        starter_rights(a.project, a.edition, a.rights)
    elif a.command == "export":
        print(json.dumps(export(a.project, a.edition, a.rights, a.archive), indent=2))
    else:
        print(json.dumps(restore(a.archive, a.directory, a.restricted_sources), indent=2))
