"""Attest releases in in-toto form, check them with the in-toto project's own
libraries, rebuild a release byte for byte, refuse unsigned or forged package
loads and walk a saved car back to its source files."""

import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BIN = os.environ.get("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))
sys.path.insert(0, str(ROOT / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
from showcase import MAKER, PACKAGER, run  # noqa: E402 (local tools directory)

LOAD = "application/vnd.botty-shop.load+json"
IN_TOTO = "application/vnd.in-toto+json"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def shop(project):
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

    return cli


def sign(name, path, kind):
    return subprocess.run(
        [BIN, "key", "sign", name, str(path), "--type", kind],
        capture_output=True,
        text=True,
        check=True,
    ).stdout


def independent(envelope, public_key, *options):
    """securesystemslib and in-toto-attestation, run by uv, on an envelope."""
    return subprocess.run(
        ["uv", "run", "-q", str(ROOT / "tools/intoto_verify.py"), str(envelope), "--key", public_key]
        + list(options),
        capture_output=True,
        text=True,
    )


def package(project, cli, edition, event, ran=None, packager=PACKAGER, sign_it=True):
    """Write a package load of `edition` as the game reports one; `ran` puts
    another edition's bytes under the requested name."""
    release = cli("history", edition)["at_release"]
    loaded = cli("history", ran)["at_release"]["sha256"] if ran else release["sha256"]
    folder = project / "loads" / event
    folder.mkdir(parents=True)
    recipe = json.dumps(
        {"edition": edition, "candidate": release["candidate"], "glb_sha256": release["sha256"]}
    ).encode()
    track = b"track:" + loaded.encode()
    (folder / "recipe.json").write_bytes(recipe)
    (folder / "track.pck").write_bytes(track)
    entries = {"recipe.json": sha256(recipe), "requested.car": loaded}
    (folder / "manifest.json").write_text(json.dumps({"sha256": sha256(track), "entries": entries}))
    observed = {
        "edition": edition,
        "candidate": release["candidate"],
        "selected_resource": "requested.car",
        "package_sha256": sha256(track),
        "recipe_sha256": sha256(recipe),
        "requested_sha256": release["sha256"],
        "selected_sha256": loaded,
        "fallback_reason": "",
    }
    (folder / "load.json").write_text(json.dumps(observed))
    if sign_it:
        (folder / "load.dsse.json").write_text(sign(packager, folder / "load.json", LOAD))
    return f"loads/{event}"


with tempfile.TemporaryDirectory() as tmp:
    project = Path(tmp) / "garage"
    run(project)
    cli = shop(project)
    catalog = json.loads((project / "botty.json").read_text())
    manager = catalog["signers"][MAKER]["public_key"]
    keys.trust(project, "mallory")

    # The showcase attested each release; the in-toto libraries accept the real envelope.
    envelope = project / ".botty-shop/exports/rally-v2.intoto.jsonl"
    accepted = independent(envelope, manager)
    assert accepted.returncode == 0, accepted.stdout + accepted.stderr
    assert "rally-v2.glb sha256 9471898" in accepted.stdout, accepted.stdout
    # Given the GLB, the independent check also requires the subject's digest.
    exports = project / ".botty-shop/exports"
    for glb, code in (("rally-v2.glb", 0), ("rally-v1.glb", 1)):
        checked = independent(envelope, manager, "--artifact", str(exports / glb))
        assert checked.returncode == code, checked.stdout + checked.stderr
    report = cli("verify", "rally-v2")
    assert report["attestation"]["verified"] and report["attestation"]["signer"] == MAKER
    # The exported envelope is the one outsiders read; it must be the ledger's copy.
    held = envelope.read_bytes()
    os.chmod(envelope, 0o644)
    envelope.write_bytes((exports / "rally-v1.intoto.jsonl").read_bytes())
    error = cli("verify", "rally-v2", fail="verification-failed")
    assert error["problems"] == [
        ".botty-shop/exports/rally-v2.intoto.jsonl differs from the attestation the ledger holds"
    ], error
    assert not cli("provenance", "rally-v2")["attestation"]["verified"]
    envelope.write_bytes(held)
    statement = json.loads(base64.b64decode(json.loads(envelope.read_text())["payload"]))
    assert statement["predicateType"] == "https://slsa.dev/provenance/v1"
    assert statement["subject"][0]["digest"]["sha256"] == cli("history", "rally-v2")["at_release"]["sha256"]
    names = {d["name"] for d in statement["predicate"]["buildDefinition"]["resolvedDependencies"]}
    assert {"botty.json", "bom", "parts/rally-v2.glb", "geometry/worker.mjs"} <= names, names
    # Attesting again gives the same envelope; a signer without the release-manager role cannot.
    assert cli("attest", "rally-v2")["sha256"] == sha256(envelope.read_bytes())
    cli("--signer", "mallory", "attest", "rally-v1", fail="lacks-authority")

    # A changed subject under the old signature: both verifiers reject it.
    tampered = json.loads(envelope.read_text())
    lie = json.loads(json.dumps(statement))
    lie["subject"][0]["digest"]["sha256"] = "0" * 64
    tampered["payload"] = base64.b64encode(json.dumps(lie).encode()).decode()
    forged = project / "forged.intoto.jsonl"
    forged.write_text(json.dumps(tampered) + "\n")
    rejected = independent(forged, manager)
    assert rejected.returncode == 1 and "rejected" in rejected.stdout, rejected.stdout
    cli("verify", "rally-v2", "--attestation", "forged.intoto.jsonl", fail="verification-failed")
    # The same lie signed by a key botty.json does not pin as a release manager.
    (project / "lie.json").write_text(json.dumps(lie))
    (project / "mallory.intoto.jsonl").write_text(sign("mallory", project / "lie.json", IN_TOTO))
    assert independent(project / "mallory.intoto.jsonl", manager).returncode == 1
    error = cli("verify", "rally-v2", "--attestation", "mallory.intoto.jsonl", fail="verification-failed")
    assert error["attestation"]["signer"] is None and error["problems"][0].startswith("Attestation:"), error
    # The release manager's own signature on a statement the ledger does not
    # support: the signature holds, and our verify names the difference.
    (project / "signed-lie.intoto.jsonl").write_text(sign(MAKER, project / "lie.json", IN_TOTO))
    assert independent(project / "signed-lie.intoto.jsonl", manager).returncode == 0
    error = cli("verify", "rally-v2", "--attestation", "signed-lie.intoto.jsonl", fail="verification-failed")
    assert any("subject.0.digest.sha256" in p for p in error["problems"]), error

    # Rebuild: the pinned sources and the bundled composer give the released bytes.
    rebuilt = cli("verify", "rally-v2", "--rebuild")["rebuild"]
    assert rebuilt["identical"] and rebuilt["sha256"] == rebuilt["released"], rebuilt
    # A changed pinned source is refused before composing.
    source = project / "parts/rally-v2.glb"
    original = source.read_bytes()
    source.write_bytes(original + b"\0")
    error = cli("verify", "rally-v2", "--rebuild", fail="verification-failed")
    assert "Source parts/rally-v2.glb differs from its pinned digest" in error["problems"], error
    assert error["rebuild"]["sha256"] is None
    # An unfetched Git LFS pointer in place of a source says how to fetch it.
    source.write_bytes(b"version https://git-lfs.github.com/spec/v1\noid sha256:" + b"0" * 64 + b"\nsize 1\n")
    error = cli("verify", "rally-v2", "--rebuild", fail="verification-failed")
    assert any(p.startswith("Source parts/rally-v2.glb differs") and "git lfs pull" in p
               for p in error["problems"]), error
    source.write_bytes(original)
    # A changed composer bundle is named, and so are the bytes it makes.
    bundle = (ROOT / "geometry/worker.mjs").read_text()
    assert bundle.count('createScene("Botty Shop")') == 1
    (project / "composer.mjs").write_text(bundle.replace('createScene("Botty Shop")', 'createScene("Botty Shop 2")'))
    error = cli("verify", "rally-v2", "--rebuild", "--composer", "composer.mjs", fail="verification-failed")
    assert any(p.startswith("The composer bundle") for p in error["problems"]), error
    assert any(p.startswith("The rebuilt GLB") for p in error["problems"]), error
    assert error["rebuild"]["sha256"] not in (None, error["rebuild"]["released"])

    # Package loads: only a pinned packager's signature over load.json counts.
    cli("register-load", "unsigned", package(project, cli, "rally-v2", "unsigned", sign_it=False), fail="unsigned-load")
    cli("register-load", "by-maker", package(project, cli, "rally-v2", "by-maker", packager=MAKER), fail="lacks-authority")
    keys.ensure("stranger")
    cli("register-load", "stranger", package(project, cli, "rally-v2", "stranger", packager="stranger"), fail="invalid-signature")
    edited = package(project, cli, "rally-v2", "edited")
    load = json.loads((project / edited / "load.json").read_text())
    load["fallback_reason"] = "edited after signing"
    (project / edited / "load.json").write_text(json.dumps(load))
    cli("register-load", "edited", edited, fail="invalid-signature")
    clean = cli("register-load", "clean", package(project, cli, "rally-v2", "clean"))
    assert clean["packager"] == PACKAGER

    # The stale pack: built for Rally v2, ran Rally v1's bytes, installed on a save.
    cli("register-load", "stale", package(project, cli, "rally-v2", "stale", ran="rally-v1"))
    cli("service", "tour", "first", "clean", "New save")
    cli("service", "tour", "second", "stale", "Changed pack", "--previous", "first")
    chain = cli("provenance", "tour")
    assert chain["verified"], chain["problems"]
    assert chain["kind"] == "save" and chain["save"]["event"] == "second"
    assert chain["load"]["packager"] == PACKAGER and chain["load"]["requested_edition"] == "rally-v2"
    assert chain["load"]["bytes_of"] == "rally-v1" and not chain["load"]["matches_release"]
    assert chain["release"]["edition"] == "rally-v1" and chain["attestation"]["verified"]
    assert {d["scope"] for d in chain["decisions"]} == {"car.engine", "WheelFL.fit"}
    assert all(o["attachment"]["verified"] for o in chain["observations"])
    assert {s["file"] for s in chain["sources"]} == {"parts/rally-v1.glb"}
    text = subprocess.run([BIN, "--project", project, "provenance", "tour"], capture_output=True, text=True, check=True).stdout
    assert "stale pack  stale was built for rally-v2" in text, text
    # A GLB file or digest finds its release; bytes no release has are refused.
    assert cli("provenance", ".botty-shop/exports/rally-v2.glb")["release"]["edition"] == "rally-v2"
    (project / "other.glb").write_bytes(b"glTF")
    cli("provenance", "other.glb", fail="unknown-glb")
    # A changed source file fails its link and the verdict.
    source = project / "parts/rally-v1.glb"
    original = source.read_bytes()
    source.write_bytes(original + b"\0")
    broken = cli("provenance", "tour")
    assert not broken["verified"] and broken["sources"][0]["state"] == "differs"
    source.write_bytes(original)
    # A changed evidence attachment fails verify and its observation's link.
    cited = next(o["attachment"]["sha256"] for o in chain["observations"] if o["attachment"])
    attachment = project / ".botty-shop/attachments" / cited
    held = attachment.read_bytes()
    os.chmod(attachment, 0o644)
    attachment.write_bytes(held + b"\0")
    error = cli("verify", fail="verification-failed")
    assert error["problems"] == [f"Evidence attachment {attachment.name} differs from its digest"], error
    broken = cli("provenance", "tour")
    assert not broken["verified"], broken
    assert [o["verified"] for o in broken["observations"] if o["attachment"]["sha256"] == attachment.name] == [False]
    attachment.write_bytes(held)
    # verify checks every load's packager signature too.
    head = cli("verify")["ledger"]["head"]
    # A head an earlier verify printed must still be in the log.
    assert cli("verify", "--head", head)["verified"]
    error = cli("verify", "--head", "0" * 64, fail="verification-failed")
    assert error["problems"][0].startswith("No logged transaction has the hash"), error
    # provenance --trust names the key the first transaction must carry.
    chain = cli("provenance", "tour", "--trust", MAKER)
    assert chain["verified"] and chain["keys"][MAKER] == [manager], chain
    assert not cli("provenance", "tour", "--trust", "mallory")["verified"]
    # A hand edit to the signers or policy is never logged by an unrelated write.
    catalog_file = project / "botty.json"
    held = catalog_file.read_bytes()
    edited = json.loads(held)
    edited["signers"]["mallory"]["roles"] = ["release-manager"]
    catalog_file.write_text(json.dumps(edited))
    cli("propose", "street", "--name", "street-again", fail="catalog-drift")
    catalog_file.write_bytes(held)
    changes = cli("verify")["ledger"]["catalog_changes"]
    assert {c["action"] for c in changes} <= {"init", "trust", "untrust", "policy"}, changes

print("provenance: attestations, rebuilds, signed loads and the chain check")
