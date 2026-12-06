# Botty Shop

Botty Shop is a small PLM and QMS for game cars. Cars are built from revisioned parts at named positions, with variant BOMs per trim. Changes arrive as change orders against a baseline. A candidate GLB is released only when live inspection evidence covers every requirement in the project's policy, and each released edition is frozen with its BOM, file digest and the decisions behind it. Where-used finds every released edition and candidate in review that carries a part revision, at each assembly level, and trace queries run on to the builds and saved cars that loaded them.

![Rally v2, Panel Van and Paddock Sprint in the garage](book/src/figures/garage.webp)

## Quickstart

Requires stable Rust, Node.js 22.12+ or 24, and Python 3.11+.

```sh
cargo install --locked --path .
python3 tools/showcase.py my-garage
botty-shop --project my-garage show rally-v2
botty-shop --project my-garage/van why oversize-trial car.clearance
botty-shop --project my-garage/van fit-map
botty-shop --project my-garage provenance rally-v2
python3 tools/drive.py --project my-garage --edition rally-v2
```

The showcase releases Street v1, Rally v1 and Rally v2 with the supplier's revised nose in `my-garage`. In a second project, `my-garage/van`, it rejects the supplier's oversized tires on the Panel Van, which overlap every wheel arch by 70 mm, and releases the van on its stock tires. `show rally-v2` prints what shipped: the part at each position, its change order, GLB digest, and the decisions at release beside the decisions now, each with the observations it stands on. `why oversize-trial car.clearance` prints the rejection, its note and the failing arch measurements. `fit-map` checks every car the van's catalog can sell, about 5.6 × 10¹⁸, through the game's steering lock, and finds that the van's own front tires reach 20 mm into the arch at full lock. `provenance rally-v2` walks the release back to its source files, with the signer of every link and a signed in-toto attestation. Open <http://127.0.0.1:8040/> to drive it. Run `python3 tools/drive.py` with no arguments to browse every released car in the repository.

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
| Signer pinned with `trust`, signed transaction | Authorized signatory, electronic signature |
| `attest` envelope, `provenance` | Release attestation (in-toto, SLSA provenance), as-built genealogy |

## Verification

Botty Shop's formal work has three jobs:

1. **Check the design.** [Dive](https://github.com/Chelis-Lang/dive) checks the TLA+ models of the release rule in `models/` in every state they can reach. The rule: nothing is released unless every requirement in its policy has accepted evidence that still stands.
2. **Prove the code,** with the tool that fits each shape of code. [Verus](https://github.com/verus-lang/verus), run through [Sail](https://github.com/Chelis-Lang/sail), proves the release rule in `crates/release` for every length of history: id resolution, the gate `publish` runs and the review transitions. [Kani](https://github.com/model-checking/kani) checks the shop's integer code on the shipped Rust: the fit map's car counts are exact or refused, never wrapped, and the `--as-of` date parser never panics on its inputs.
3. **Check real runs.** Dive validates recorded runs against the TLA+ model: every short schedule through the proved code and every review the demo records.

`python3 tools/verify.py` runs the three jobs and writes one receipt per job to `evidence/verification/`. The [Verification](book/src/verification.md) chapter explains each job.

## Record integrity

The any-one-live support rule comes from [De Lore Is](https://github.com/jeffreykentjr/deloreis), and SQLite triggers make the ledger append-only. Every write is logged in a hash-chained transaction log and signed with an Ed25519 key that `botty.json` trusts, kept outside the project, so `botty-shop verify` names any record edited behind the triggers, rejects with `--trust` a log rebuilt under another key, catches with `--head` a log cut back from a head it printed earlier, and replays a release from its record, and review and trace queries answer as of an earlier edition, transaction or time.

The [roadmap](ROADMAP.md) lists open ideas.

## License

Botty Shop is MIT licensed. The modular kit by DemonioPuerto and the Kenney Car Kit and Club Racer are CC0; their supplier files keep their notices. Dependency notices are in `geometry/NOTICES.txt`, `demos/web/THREE-LICENSE.txt` and `demos/web/RAPIER-LICENSE.txt`.
