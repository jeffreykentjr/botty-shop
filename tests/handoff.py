"""Rebuild a CC0 release from a ZIP. Restrict a shared source and retain its digest."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
from zipfile import ZipFile

root = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(root / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
from handoff import export, restore, starter_rights, digest
from fleet import prepare, release

with tempfile.TemporaryDirectory() as tmp:
    base = Path(tmp)
    p = base / "src"
    out = base / "editions"
    out.mkdir()
    prepare("van", p)
    keys.trust(p)
    receipt = release("van", p, out)
    rights = base / "rights.json"
    starter_rights(p, "van", rights)
    archive = base / "van.zip"
    manifest = export(p, "van", rights, archive)
    assert len(manifest["withheld_sha256"]) == 0
    restored = base / "van"
    assert restore(archive, restored)["result"] == "reproduced"
    assert digest((restored / "rebuilt.glb").read_bytes()) == receipt["sha256"]
    r = json.loads(rights.read_text())
    next(iter(r.values()))["distribution"] = "studio"
    rights.write_text(json.dumps(r))
    redacted = base / "studio.zip"
    manifest = export(p, "van", rights, redacted)
    with ZipFile(redacted) as z:
        assert "delivery.glb" not in z.namelist()
        assert not any(f.startswith("sources/") for f in z.namelist())
    pending = restore(redacted, base / "outside")
    assert pending["missing"]
    assert set(manifest["withheld_sha256"]) == {
        row["sha256"] for row in pending["missing"]
    }
    assert restore(redacted, base / "inside", p)["result"] == "reproduced"
    print(
        "Released bytes reproduced offline. Shared restricted resources withheld and restored by digest."
    )
