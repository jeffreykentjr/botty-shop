"""Cut the showcase's sound effects from Kenney's CC0 Impact Sounds and Interface Sounds.

    python3 demos/showcase/tools/sounds.py RAW_DIR GAME_DEV_DIR

RAW_DIR holds the two packs unzipped as impact-sounds/ and interface-sounds/
(https://kenney.nl/assets/impact-sounds, https://kenney.nl/assets/interface-sounds).
GAME_DEV_DIR is a checkout of the game-dev playbooks; its audio-kit source.py
gains each file to its class target (-20 LUFS for interface cues, -18 for
action cues), limits true peak to -1 dBTP and writes Ogg Vorbis. The engine,
tire and wind sounds are synthesized in the browser (src/audio.js).
"""

import json
from pathlib import Path
import subprocess
import sys

OUT = Path(__file__).resolve().parents[1] / "assets" / "audio"

# event -> (class, pack, source files)
CUES = {
    "ui-focus": ("ui", "interface-sounds", ["tick_002", "tick_004", "tick_001"]),
    "ui-cycle": ("ui", "interface-sounds", ["click_001", "click_002", "click_003"]),
    "ui-confirm": ("ui", "interface-sounds", ["confirmation_002"]),
    "ui-back": ("ui", "interface-sounds", ["back_002"]),
    "ui-refuse": ("ui", "interface-sounds", ["error_004"]),
    "lap": ("ui", "interface-sounds", ["confirmation_001"]),
    "lap-best": ("ui", "interface-sounds", ["confirmation_004"]),
    "checkpoint": ("ui", "interface-sounds", ["select_003"]),
    "part-mount": ("action", "impact-sounds", ["impactMetal_light_000", "impactMetal_light_001", "impactMetal_light_002"]),
    "tire-bounce": ("action", "impact-sounds", ["impactSoft_medium_000", "impactSoft_medium_001", "impactSoft_medium_002"]),
    "hit-wall": ("action", "impact-sounds", ["impactPlate_heavy_000", "impactPlate_heavy_001", "impactPlate_heavy_002", "impactPlate_heavy_003"]),
    "hit-scrape": ("action", "impact-sounds", ["impactPlate_light_000", "impactPlate_light_001", "impactPlate_light_002"]),
    "hit-cone": ("action", "impact-sounds", ["impactGeneric_light_000", "impactGeneric_light_001", "impactGeneric_light_002", "impactGeneric_light_003"]),
    "hit-crate": ("action", "impact-sounds", ["impactWood_medium_000", "impactWood_medium_001", "impactWood_medium_002"]),
    "hit-hay": ("action", "impact-sounds", ["impactSoft_heavy_000", "impactSoft_heavy_001", "impactSoft_heavy_002"]),
}


def main():
    raw, game_dev = (Path(a).resolve() for a in sys.argv[1:3])
    source = game_dev / "capabilities" / "audio-kit" / "source.py"
    OUT.mkdir(parents=True, exist_ok=True)
    manifest = OUT / "manifest.json"
    manifest.unlink(missing_ok=True)
    pack = {}
    for event, (cls, folder, names) in CUES.items():
        files = []
        for i, name in enumerate(names):
            out = OUT / f"{event}-{i}.ogg"
            src = raw / folder / "x" / "Audio" / f"{name}.ogg"
            subprocess.run(
                [sys.executable, "-B", str(source), str(src), str(out), "--class", cls,
                 "--channels", "1", "--manifest", str(manifest), "--note", f"Kenney {folder} {name}.ogg (CC0)"],
                check=True,
            )
            files.append(out.name)
        pack[event] = files
    (OUT / "pack.json").write_text(json.dumps(pack, indent=1) + "\n")
    # Keep the manifest free of local paths: name each source by its pack and file.
    data = json.loads(manifest.read_text())
    rows = list(data["files"].values())
    for row in rows:
        path = Path(row["source"]["path"])
        row["source"]["path"] = f"{path.parents[2].name}/{path.name}"
    manifest.write_text(json.dumps(data, indent=1) + "\n")
    failed = [r["file"] for r in rows if not r.get("pass")]
    if failed:
        sys.exit(f"failed the loudness gate: {failed}")


if __name__ == "__main__":
    main()
