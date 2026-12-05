# Botty Shop

Botty Shop is a small PLM and QMS for game cars. Cars are built from revisioned parts at named positions, with variant BOMs per trim. Changes arrive as change orders against a baseline. A candidate GLB is released only when live inspection evidence covers every requirement in the project's policy, and each released edition is frozen with its BOM, file digest and the decisions behind it. Where-used and trace queries run from a part revision to released editions and on to the builds and saved cars that loaded them.

![Rally v2, Panel Van and Paddock Sprint in the garage](book/src/figures/garage.webp)

## Quickstart

Requires stable Rust, Node.js 22.12+ or 24, and Python 3.11+.

```sh
cargo install --locked --path .
python3 tools/showcase.py my-garage
python3 tools/drive.py --project my-garage --edition rally-v2
```

The showcase proposes a supplier's new nose for the Rally, rejects a trial with the front-left wheel 550 mm outboard, and releases Street v1, Rally v1 and the corrected Rally v2. Open <http://127.0.0.1:8040/> to drive it. Run `python3 tools/drive.py` with no arguments to browse every released car in the repository.

Read the [workshop book](book/src/SUMMARY.md), starting with the [five-minute demo](book/src/demo.md). Build it with `mdbook build book`.

## Records and standard terms

| Botty Shop | PLM/QMS term |
| --- | --- |
| Part revision `nose.sport@2` | Item revision |
| Occurrence `Front`, `Equipment__Cargo` | BOM occurrence |
| Trim | Variant BOM |
| `request` / `propose` with a baseline | Change request (ECR) / change order (ECO) |
| `schedule` record over a build range | Effectivity |
| Candidate | Release candidate |
| Observation / decision | Supporting evidence / inspection decision |
| `open-ncr`, `concession` | Nonconformance (NCR), concession |
| Edition and its `at_release` record | Release record |
| Registered load, saved-car service history | As-built record |

## Verification

The release guard is modeled in TLA+ (`models/Release.tla`) and checked with [Dive](https://github.com/Chelis-Lang/dive) through [Sail](https://github.com/Chelis-Lang/sail). The guard holds over 580 distinct states, and a weakened guard gives a three-state counterexample that a Rust test replays against the CLI, which refuses it. A second model covers two writers racing for one edition. [Verus](https://github.com/verus-lang/verus) proves the release gate and the withdrawal closure in `crates/release`, and the service calls them for `publish`, `coverage`, `why` and `history`. The same crate proves one transition per model action to be that action and to keep the model's `Safe` invariant, `botty-shop trace` reads ledger states through the proved `Review::state`, and a build without the publish guard fails the proof. Dive validates all 17,954 six-event schedules through the proved transitions, and the traces `botty-shop trace` exports from real ledgers, as behaviors of the model. [Kani](https://github.com/model-checking/kani) checks the id resolution in front of the proved functions over every chain of up to five records. The any-one-live support rule comes from [De Lore Is](https://github.com/jeffreykentjr/deloreis). SQLite triggers make the ledger write-once. `python3 tools/verify.py` reruns every formal check and refreshes `evidence/`.

The [roadmap](ROADMAP.md) lists open ideas.

## License

Botty Shop is MIT licensed. The modular kit by DemonioPuerto and the Kenney Car Kit and Club Racer are CC0; their supplier files keep their notices. Dependency notices are in `geometry/NOTICES.txt`, `demos/web/THREE-LICENSE.txt` and `demos/web/RAPIER-LICENSE.txt`.
