# Appendix B: Building and contributing

This appendix covers building the shop, running its tests and formal checks, building this book and regenerating `evidence/`. CI runs the [checks](#checks) on every pull request; formal checks, the book and the Godot and Blender suites run locally.

## Build

Requires stable Rust, Node.js 22.12+ or 24, Python 3.11+ and [uv](https://docs.astral.sh/uv/). SQLite is bundled; Node runs the embedded glTF worker.

```sh
cargo build --locked                     # target/debug/botty-shop
cargo install --locked --path .          # botty-shop on PATH
```

The binary embeds the starter kit, catalog schema and geometry worker. Python tests and `tools/` scripts use `target/debug/` or `BOTTY_SHOP_BIN`; scripts fall back to `botty-shop` on PATH.

## Checks

```sh
uv run tools/check_english.py
python3 tests/check_english.py
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python3 tools/club_racer.py
python3 tools/inspect_deliveries.py
for t in workflow assemblies fit quality publication_race handoff coachworks fleet_wheels; do
  python3 tests/$t.py
done
```

`cargo test` covers preflight serialization, ledger triggers and `tests/release_guard.rs`: missing-inspection refusal, per-requirement checks, preflight codes over CLI and MCP, the weakened-model replay and `why`. Each Python suite builds temporary projects:

| Suite | What it exercises |
| --- | --- |
| `workflow.py` | Concurrent writers, interrupted writes, stale pins, changed policy, corrupted release records and attachments, raw-SQL tampering, evidence withdrawal and export recovery, then the showcase over MCP |
| `assemblies.py` | Nested mounts, revision binding, a local override and incompatible options |
| `fit.py` | Fit measurement on rescaled tire meshes and an asymmetric datum |
| `quality.py` | Nonconformance inheritance, scoped concessions and evidence withdrawal |
| `publication_race.py` | The weakened race counterexample replay and a CLI-against-MCP publication race |
| `handoff.py` | Rebuilding a release from a handoff archive, with one source restricted |
| `coachworks.py` | The optional parts shelf on nine cars, checked against exported vertices |
| `fleet_wheels.py` | Two supplier wheel sets on every fleet body, with each installed hub remeasured |
| `blender_order.py` | The Blender round trip. Needs Blender. |
| `packages.py`, `supplier.py` | Packaged game loads and a supplier rim qualified by an engine run. Need Godot 4.7 (`GODOT_BIN`). |

## Formal checks

[Sail](https://github.com/Chelis-Lang/sail) 0.4.0 drives Verus and Kani and checks TLA+ with its [Dive](https://github.com/Chelis-Lang/dive) temporal worker. Install it and both engines:

```sh
rustup toolchain install 1.99.1 --profile minimal --component rust-src
cargo +1.99.1 install sail-solve --version 0.4.0 --locked
sail engine install                  # Verus
sail engine install --backend kani   # Kani 0.68
```

`cargo install` places Sail's temporal worker beside `sail` but omits the manifest that authenticates it ([sail#866](https://github.com/Chelis-Lang/sail/issues/866)); release archives include it. Stage it from a Sail checkout at the same release:

```sh
python3 sail/scripts/stage-temporal-worker.py ~/.cargo/bin/sail-runtime-worker ~/.cargo/bin
sail runtime capabilities            # "temporal": {"installed": true, …}
python3 tools/verify.py              # or a subset: tla, kani, verus
```

`verify.py` checks both TLA+ models (guarded and weakened), runs the Kani harnesses in `src/policy.rs` and each against its mutated policy, runs the Verus proof in `proofs/verus/support.rs`, and rewrites `evidence/`. A full run takes about five minutes, mostly Kani mutants. It fails if a guarded model is refuted, a weakened model holds, a harness fails, a mutant survives, or the `#[kani::proof]` set in `src/policy.rs` differs from what ran. Without Sail's Kani backend it uses stock [`cargo kani`](https://github.com/model-checking/kani) and records that in `evidence/kani.json`. The proof crate compiles `src/policy.rs` directly, so harnesses check the shipped code; [Verification](verification.md) explains each check.

Run `verify.py` before merging changes to `src/policy.rs`, `models/` or `proofs/`, and commit the refreshed results.

## Changing release semantics

Inspection and publication changes start in the model:

1. Update `models/Release.tla` or `models/EditionRace.tla`; `python3 tools/verify.py tla` must show the guarded model holding and the weakened one refuted.
2. Change `src/policy.rs`, keeping `publishable_matches_model` in step with `Allowed`.
3. If a model action changes, update its mapping in `tests/release_guard.rs` or `tests/publication_race.py` so the counterexample still replays.
4. Exercise the behavior through CLI and MCP.

## The book

```sh
mdbook build book                 # writes target/workshop-book/index.html
```

Document maker-facing features in the change that ships them, with real output from a fresh project. Use American English ("tire", "center", "catalog", "license"); copy commands, identifiers and upstream notices exactly. `uv run tools/check_english.py` reports file, line and fix; to run it on each commit:

```sh
git config core.hooksPath .githooks
```

## Engine and geometry checks

The browser track (Rapier) and desktop track (Godot) load the same obstacles and fixed-step courses. Contact courses report contact IDs, initial speed, final velocity and position:

```sh
node demos/web/contact-test.mjs
godot --headless --fixed-fps 60 --path demos/godot/track --script res://contact_test.gd
```

The paddock gate is a 1.25 m opening the kart passes and the Panel Van cannot. `contact-test.mjs` covers Rapier; Godot takes an absolute GLB path:

```sh
godot --headless --fixed-fps 60 --path demos/godot/track --script res://gap_test.gd -- "$PWD/kits/coachworks/editions/panel-van.glb"
```

`node geometry/audit-bodies.mjs` (after `npm ci --prefix geometry`) checks the fleet's body designs stay distinct after stripping material, vertex order, translation and mirroring.

## Browser bundles and evidence

The browser garage and track ship prebuilt. To rebuild and drive every edition in headless Chromium:

```sh
npm ci --prefix geometry
(cd geometry && node build.mjs)
npm ci --prefix demos/web
(cd demos/web && node_modules/.bin/esbuild track.js --bundle --minify --format=esm --legal-comments=eof --outfile=track.bundle.js)
node demos/web/validate.mjs
CHROMIUM_PATH="$(command -v chromium-browser || command -v chromium)" node demos/web/drive-test.mjs
```

`evidence/inspections/` was captured with Godot 4.7.2 on a graphical display and Chromium; each report records inputs, outputs and versions, and other GPUs or engine versions can change pixels. To regenerate:

```sh
GODOT_BIN="$(command -v godot)" python3 tools/showcase.py "$(mktemp -d)" --capture --record
python3 tools/club_racer.py --record
RECORD_DRIVE=1 CHROMIUM_PATH="$(command -v chromium-browser || command -v chromium)" node demos/web/drive-test.mjs
node demos/web/validate.mjs --record
python3 tools/inspect_deliveries.py --record
```

## Conventions

Keep build output in this checkout's `target/`, keep demos, assets and notices redistributable, and write commit messages without AI attribution trailers. `ROADMAP.md` lists open ideas with their acceptance cases; licenses and credits are in the README.
