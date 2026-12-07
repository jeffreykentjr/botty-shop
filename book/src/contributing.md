# Appendix B: Building and contributing

This appendix covers building the shop, running its tests and formal checks, building this book and regenerating `evidence/`. CI runs the [checks](#checks) on every pull request and push to `main`; the formal checks and the Godot and Blender suites run locally.

## Build

Requires stable Rust, Node.js 22.12+ or 24, Python 3.11+ and [uv](https://docs.astral.sh/uv/). SQLite is bundled; Node runs the embedded glTF worker.

```sh
cargo build --locked                     # target/debug/botty-shop
cargo install --locked --path .          # botty-shop on PATH
```

The binary embeds the starter kit, catalog schema and geometry worker. Python tests and `tools/` scripts use `target/debug/` or `BOTTY_SHOP_BIN`; scripts fall back to `botty-shop` on PATH.

## Checks

```sh
python3 tools/check.py                    # every check, in order, then a summary
python3 tools/check.py --fast             # leave out the slow suites
python3 tools/check.py --only fmt,clippy  # named checks; --list prints them
python3 tools/check.py --require-engines  # fail, rather than skip, without Godot or Blender
```

The runner covers spelling (`uv run tools/check_english.py` and its tests), `cargo fmt --check`, clippy with `-D warnings`, `cargo test` in both builds of `botty-release`, `club_racer.py`, `inspect_deliveries.py`, every suite below, `mdbook build book` with a local link check, the receipt digests (`python3 tools/verify.py --check-digests`), the package contents, a byte-for-byte rebuild of the geometry bundles, and the headless web demo checks. CI runs the same runner without engines. Without Godot, `supplier.py` runs against `tools/stub_godot.py`, which checks the staged car's body and wheels but drives nothing; `packages.py` and `blender_order.py` print `SKIP`.

`cargo test` covers preflight serialization, ledger triggers, the transaction log's hash chain and the import of older ledgers, key handling and signer admission, `tests/signed_ledger.rs` (tampered copies of a signed project and refused unsigned or wrongly signed writes), field selection and table layout, the `botty-release` event schedules in both builds, the proved replay on edited release records, `tests/prepared_writes.rs` (a catalog edit between composing and committing a proposal is refused), and `tests/release_guard.rs`: missing-inspection refusal, per-requirement checks, preflight codes over CLI and MCP, the weakened-model replay, `why` and `trace`. Each Python suite builds temporary projects, signs with keys in a temporary `BOTTY_SHOP_KEYS` (`tools/keys.py`), and asserts on JSON fields and error codes, never on message text:

| Suite | What it exercises |
| --- | --- |
| `workflow.py` | Concurrent writers, interrupted writes, stale pins, changed policy, names, labels and staged exports, corrupted release records and attachments, raw-SQL tampering, evidence withdrawal and export recovery, then the showcase over MCP |
| `handles.py` | Every candidate, record and report handle form, ambiguous and unknown handles within and across kinds, a request alternative with two proposals, `REQUEST:ALTERNATIVE` handles, name and label rules, IDs that do not depend on spelling, and `--fields` and `--status` matching MCP on every read command, with each result checked against its tool's output schema |
| `assemblies.py` | Nested mounts, revision binding, a local override, incompatible options, and where-used through three assembly levels on released and open candidates, now and `--as-of` |
| `fit.py` | Fit measurement on rescaled wheel meshes, arch clearance at both sizes and a chassis datum |
| `quality.py` | An NCR on the Panel Van's oversized tires and its repair, a scoped concession for the plus-size tires, and evidence withdrawal |
| `ledger.py` | Release replay after a policy edit and a withdrawal, `--as-of` answers matching earlier ones across an NCR, a load and a withdrawal, the log over CLI and MCP, `--as-of` refused inside an import, tampering that reads refuse and `verify` names, a forged release record that fails the replay, and every review record reading as its type and writing back to its bytes |
| `provenance.py` | Release attestations checked by the in-toto project's Python libraries and by `verify`, with tampered envelopes; rebuilds with a changed source and a changed composer; unsigned, forged and unauthorized package loads; the stale-pack chain from a saved car. Needs uv. |
| `publication_race.py` | A replay of the publication race and a CLI-against-MCP publication race |
| `concurrency.py` | Eight proposals at once on one project, and queries answering while another writer holds the lock |
| `handoff.py` | Rebuilding a release from a handoff archive, with one source restricted |
| `coachworks.py` | The optional parts shelf on nine cars, checked against exported vertices |
| `fleet_wheels.py` | Two supplier wheel sets on every fleet body, with each installed hub remeasured |
| `fitmap.py` | The catalog fit map: every orderable car, its clashes, and the placement check |
| `supplier.py` | A supplier rim qualified by a fit report and an engine run, substitutes, supersession and a frozen interface. Uses Godot 4.7 (`GODOT_BIN`), or the stub without it. |
| `packages.py` | Signed packaged game loads, stale and fallback packs, effectivity and the stale-pack chain. Needs Godot 4.7 (`GODOT_BIN`). |
| `blender_order.py` | The Blender round trip. Needs Blender (`BLENDER_BIN`). |

## Formal checks

[Verification](verification.md) explains the three jobs. [Dive](https://github.com/Chelis-Lang/dive) checks the TLA+ models and validates runs against them, and [Sail](https://github.com/Chelis-Lang/sail) 0.4.0 runs Verus on `crates/release`, and [Kani](https://github.com/model-checking/kani) checks the fit map and date parser. Install them from crates.io:

```sh
rustup toolchain install 1.99.1 --profile minimal --component rust-src
cargo +1.99.1 install sail-solve --version 0.4.0 --locked
sail engine install   # Verus
cargo install kani-verifier --version 0.68.0 --locked && cargo kani setup
cargo install dive-cli --version 0.2.0 --locked
```

Then run the jobs:

```sh
python3 tools/verify.py              # design, code and runs
python3 tools/verify.py design       # one job
```

Each job rewrites its receipt in `evidence/verification/`. A full run of the three jobs takes about 14 minutes, most of it Kani on the date parser. It fails if a model's `Safe` is broken, a proof or Kani check fails, a run is rejected, or a planted bug passes. Builds and traces stay under `target/`.

Run `verify.py` before merging changes to `crates/release`, `models/`, the fit map's counting, the date parser or the service code that reads the review chain, and commit the refreshed receipts.

## Changing release semantics

Inspection and publication changes start in the model:

1. Update `models/Release.tla` or `models/EditionRace.tla` until `python3 tools/verify.py design` passes.
2. Mirror the change in `crates/release/src/model.rs` and the transitions in `review.rs`, then change the rules in `support.rs` until `python3 tools/verify.py code runs` passes.
3. If a model action changes, update its mapping in `src/trace.rs`, `tests/release_guard.rs` or `tests/publication_race.py` so ledger traces still validate and the replay tests still pass.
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
node demos/web/drive-test.mjs
```

The drive test runs `chromium-browser`; set `CHROMIUM_PATH` to use another Chromium.

`evidence/inspections/` was captured with Godot 4.7.2 on a graphical display and Chromium; each report records inputs, outputs and versions, and other GPUs or engine versions can change pixels. To regenerate:

```sh
python3 tools/showcase.py target/capture --capture --record
python3 tools/club_racer.py --record
RECORD_DRIVE=1 node demos/web/drive-test.mjs
node demos/web/validate.mjs --record
python3 tools/inspect_deliveries.py --record
```

The arch figure, `book/src/figures/arch-contact.png`, comes from the shop's clearance report and a Blender section of the same staged cars. With Blender 5.2 on PATH (or `BLENDER_BIN`), `python3 tools/coachworks/arch_plate.py` redraws it.

## Conventions

Keep build output in this checkout's `target/`, keep demos, assets and notices redistributable, and write commit messages without AI attribution trailers. `ROADMAP.md` lists open ideas with their acceptance cases; licenses and credits are in the README.
