# Showcase assets

Everything the showcase loads, where it came from and its license. `node build.mjs` copies these into `site/` under hashed names; `site/LICENSES.txt` carries the notices.

| Asset | Where | Source | License |
| --- | --- | --- | --- |
| Car bodies and parts (12 bodies, rims, tires, fronts, lamps, wings, roof loads, axles) | `site/parts/*.glb` | Botty Shop's Coachworks kit, the released GLBs in `kits/coachworks/parts/` and `kits/coachworks/supplier/`; `build.mjs` checks each file's SHA-256 against `kits/coachworks/library.json` | MIT, `kits/coachworks/LICENSE.txt` |
| Course, terrain, barriers, trees, cones, bales, crates, drums, shed, grandstand, sky | generated at load by `src/course.js` and `src/look.js` | Our own code: a spline, integer hash noise and three.js primitives | MIT (Botty Shop) |
| Shed sign texture | drawn at load into a canvas by `src/course.js` | Our own code | MIT (Botty Shop) |
| Engine, tire squeal, grass rumble and wind | synthesized at run time by `src/audio.js` (Web Audio oscillators and filtered noise) | Our own code | MIT (Botty Shop) |
| UI and impact sounds (35 Ogg files) | `assets/audio/*.ogg` | Cut from Kenney's [Impact Sounds](https://kenney.nl/assets/impact-sounds) and [Interface Sounds](https://kenney.nl/assets/interface-sounds) by `tools/sounds.py`, which levels them with game-dev's audio-kit `source.py` at revision `25bf78a`. `assets/audio/pack.json` maps each event to its files and `assets/audio/manifest.json` records each source file | CC0 1.0 |
| Barlow 400 and 600, Barlow Condensed 500, 700 and 800 | `assets/fonts/*.woff2` | Google Fonts, from The Barlow Project | SIL Open Font License 1.1, `assets/fonts/OFL.txt` |
| three.js 0.187.0 | bundled into `site/app.*.js` | npm `three` | MIT |
| Rapier 0.21.0 | bundled into `site/app.*.js`, WebAssembly inlined | npm `@dimforge/rapier3d-compat` | Apache License 2.0 |
| harness and juice-kit | `vendor/game-dev/`, bundled into `site/app.*.js` | Jeffrey Kent's game-dev kits, copied unchanged from revision `25bf78aff443a2ba0e5cc562d753de45a0709e85`; file hashes in `game-dev.lock` | MIT, Copyright (c) 2026 Jeffrey Kent, `vendor/game-dev/LICENSE` |

## Regenerating the sounds

```sh
python3 demos/showcase/tools/sounds.py RAW_DIR GAME_DEV_DIR
```

`RAW_DIR` holds the two Kenney packs unzipped as `impact-sounds/` and `interface-sounds/`.
