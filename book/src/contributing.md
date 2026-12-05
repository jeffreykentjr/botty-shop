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
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo test --locked -p botty-release --features weak
cargo build --locked
python3 tools/club_racer.py
python3 tools/inspect_deliveries.py
for t in workflow handles assemblies fit quality ledger provenance publication_race concurrency handoff coachworks fleet_wheels; do
  python3 tests/$t.py
done
```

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
| `publication_race.py` | The weakened race counterexample replay and a CLI-against-MCP publication race |
| `concurrency.py` | Eight proposals at once on one project, and queries answering while another writer holds the lock |
| `handoff.py` | Rebuilding a release from a handoff archive, with one source restricted |
| `coachworks.py` | The optional parts shelf on nine cars, checked against exported vertices |
| `fleet_wheels.py` | Two supplier wheel sets on every fleet body, with each installed hub remeasured |
| `blender_order.py` | The Blender round trip. Needs Blender. |
| `packages.py`, `supplier.py` | Signed packaged game loads, the stale-pack chain, and a supplier rim qualified by an engine run. Need Godot 4.7 (`GODOT_BIN`). |

## Formal checks

[Sail](https://github.com/Chelis-Lang/sail) 0.4.0 runs Verus on `crates/release` and checks the TLA+ models with its temporal worker. The [Dive](https://github.com/Chelis-Lang/dive) command line validates traces against `models/Release.tla`, and [Kani](https://github.com/model-checking/kani) checks the id resolution. Install them from crates.io:

```sh
rustup toolchain install 1.99.1 --profile minimal --component rust-src
cargo +1.99.1 install sail-solve --version 0.4.0 --locked
sail engine install                  # Verus
sail engine install --backend kani   # Kani 0.68 for Sail
cargo install kani-verifier --version 0.68.0 --locked && cargo kani setup
cargo install dive-cli --version 0.2.0 --locked
```

`cargo install` places Sail's temporal worker beside `sail` but omits the manifest that authenticates it ([sail#866](https://github.com/Chelis-Lang/sail/issues/866)). Write it with the staging script from Sail's repository at the same release, then run the checks:

```sh
git clone --depth 1 --branch v0.4.0 https://github.com/Chelis-Lang/sail /tmp/sail
python3 /tmp/sail/scripts/stage-temporal-worker.py ~/.cargo/bin/sail-runtime-worker ~/.cargo/bin
sail runtime capabilities            # "temporal": {"installed": true, …}
python3 tools/verify.py              # or a subset: verus, tla, explore, traces, kani
```

`verify.py` proves `crates/release` with `sail verify` from an empty cache and requires the `weak` build to fail on `Review::publish`. It checks both TLA+ models, guarded and weakened, and validates with `dive validate-trace` every six-event schedule through the proved transitions and the trace of every review the demo records in a fresh project. It replays the weakened model's counterexample against the CLI, runs the Kani harnesses in `crates/release/src/resolve.rs` and each against its mutant, and rewrites `evidence/`. A full run takes about three minutes. It fails if a proof fails, the weak build verifies, a guarded model is refuted, a weakened model holds, a trace from the proved build or a ledger is rejected, a weak trace is rejected anywhere but `Publish`, the CLI publishes the counterexample, a harness fails or a mutant survives. Sail's Kani backend runs first; when it cannot start, `verify.py` uses stock `cargo kani` and records that in `evidence/kani.json`. Builds and traces stay under `target/`. [Verification](verification.md) explains each check.

Run `verify.py` before merging changes to `crates/release`, `models/` or the service code that reads the review chain, and commit the refreshed results.

## Changing release semantics

Inspection and publication changes start in the model:

1. Update `models/Release.tla` or `models/EditionRace.tla`; `python3 tools/verify.py tla` must show the guarded model holding and the weakened one refuted.
2. Mirror the change in `crates/release/src/model.rs` and the transitions in `review.rs`, then change the rules in `support.rs` until `python3 tools/verify.py verus explore` passes.
3. If a model action changes, update its mapping in `src/trace.rs`, `tests/release_guard.rs` or `tests/publication_race.py` so ledger traces still validate and the counterexample still replays.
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
