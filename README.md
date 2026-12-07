# Botty Shop

[![Shop checks](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml/badge.svg)](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml)

Botty Shop assembles cars for video games from revisioned 3D parts and decides which of them may ship.

A supplier's oversized tire for the Panel Van is a well-formed GLB that renders and turns in the engine, and it cuts 70 mm into every wheel arch at 18° of steering lock. The fit inspection measures it, the gate refuses it, and the van ships on its stock tires.

Botty Shop borrows the lifecycle real manufacturers use, product lifecycle management (PLM) and quality management (QMS), so every car a game ships is traceable and nothing ships without evidence. Changes arrive as change orders against a baseline, and a candidate GLB is released only when live inspection evidence covers every requirement in the project's policy. Each released edition is frozen with its bill of materials, file digest and the decisions behind it. Nonconformances and concessions record what went wrong and how it was handled, and where-used and trace queries find every edition, build and saved car that carries a part. Coding agents can drive the same operations over MCP.

![Rally v2, Panel Van and Paddock Sprint in the garage](book/src/figures/garage.webp)

Documentation: [the Botty Shop book](https://jeffreykent.dev/docs/botty-shop/).

## Install

Download an archive for your platform from the [v0.1.0 release](https://github.com/jeffreykentjr/botty-shop/releases/tag/v0.1.0), check it against its `.sha256`, and put `botty-shop` on your `PATH`:

- `botty-shop-0.1.0-x86_64-unknown-linux-gnu.tar.gz` (Linux x86_64)
- `botty-shop-0.1.0-aarch64-unknown-linux-gnu.tar.gz` (Linux aarch64)

On macOS, or to build from source, install from crates.io:

```sh
cargo install botty-shop --locked   # builds from source; needs Rust 1.89+
cargo binstall botty-shop           # fetches the release archive on Linux
```

Requirements:

- Node.js 22.12 or later at runtime. Commands that compose or measure a car run an embedded glTF worker under `node`.
- Linux x86_64 or aarch64 with glibc 2.35 or later. macOS builds from source with `cargo install` and is not tested in CI. Windows is not supported in 0.1.0.
- Rust 1.89 or later to build from source.

## Quickstart demo

The demo needs `botty-shop` on your `PATH` and Python 3.11+:

```sh
git clone https://github.com/jeffreykentjr/botty-shop
cd botty-shop
python3 tools/showcase.py target/my-garage
botty-shop --project target/my-garage show rally-v2
botty-shop --project target/my-garage/van why oversize-trial car.clearance
botty-shop --project target/my-garage/van fit-map
botty-shop --project target/my-garage provenance rally-v2
python3 tools/drive.py --project target/my-garage --edition rally-v2
```

The showcase signs as four demo signers and writes their keys to `~/.config/botty-shop/keys` unless `BOTTY_SHOP_KEYS` names another directory.

- `showcase.py` releases Street v1, Rally v1 and Rally v2 with the supplier's revised nose in `target/my-garage`. In `target/my-garage/van` it rejects the supplier's oversized tires on the Panel Van, which overlap every wheel arch by 70 mm, and releases the van on its stock tires.
- `show rally-v2` prints what shipped: the part at each position, the change order, the GLB digest, and each decision at release beside its state now.
- `why oversize-trial car.clearance` prints the rejection, its note and the failing arch measurements.
- `fit-map` checks every car the van's catalog can sell, about 5.6 × 10¹⁸, through the game's steering lock, and finds that the van's own front tires reach 20 mm into the arch at full lock.
- `provenance rally-v2` walks the release back to its source files, with the signer of every link and a signed in-toto attestation.
- `drive.py` serves the released car at `http://127.0.0.1:8040/` to drive. With no arguments it lets you browse every released car in the repository.

The [five-minute demo](https://jeffreykent.dev/docs/botty-shop/demo.html) chapter walks through the output.

## Your own project

Every write is signed with an Ed25519 key kept outside the project. Create one, sign as it, and install the starter catalog:

```console
$ botty-shop key new maker
006371cc04b2325bbc224952eca69986e42d5c691235a78f396e8dbcc6c62001  maker
$ export BOTTY_SHOP_SIGNER=maker
$ botty-shop --project my-cars init
catalog  botty.json
trims    street, rally
```

`init` pins `maker` as the project's release manager. Build a trim to check it, then store it as a named candidate:

```console
$ botty-shop --project my-cars check street
checked trim street; not stored
candidate   ac97d9a
sha256      a639780 (587984 bytes)
validation  0 errors, 0 warnings (Khronos glTF Validator 2.0.0-dev.3.10)
POSITION  PART
Body      body.street@1
Front     nose.stock@1
WheelFL   wheel.fl@1
WheelFR   wheel.fr@1
WheelRL   wheel.rl@1
WheelRR   wheel.rr@1
$ botty-shop --project my-cars propose rally --name rally-v1 --intent "First rally build"
stored rally-v1 (trim rally)
candidate   75c81b3
change      First rally build
sha256      54695b3 (247572 bytes)
validation  0 errors, 0 warnings (Khronos glTF Validator 2.0.0-dev.3.10)
POSITION  PART
Body      body.rally@1
Front     nose.stock@1
WheelFL   wheel.fl@1
WheelFR   wheel.fr@1
WheelRL   wheel.rl@1
WheelRR   wheel.rr@1
$ botty-shop --project my-cars publish rally-v1
Error: Release blocked
  required inspections without a live accepted decision: WheelFL.fit, car.engine
```

The starter policy requires evidence on `WheelFL.fit` and `car.engine` before release. [Your first project](https://jeffreykent.dev/docs/botty-shop/first-project.html) continues through staging, evidence, decisions and `publish`.

## Use with an agent

`botty-shop --project /abs/path mcp` serves the CLI's commands, all but `key` and `mcp`, as MCP tools over stdio. Writes sign with the key that `BOTTY_SHOP_SIGNER` names in the server's environment. Keys are created only with the CLI (`botty-shop key new NAME`), so create and trust them before starting the server.

```json
{
  "mcpServers": {
    "botty-shop": {
      "command": "botty-shop",
      "args": ["--project", "/abs/path/to/my-cars", "mcp"],
      "env": { "BOTTY_SHOP_SIGNER": "maker" }
    }
  }
}
```

With Claude Code:

```sh
claude mcp add botty-shop -e BOTTY_SHOP_SIGNER=maker -- botty-shop --project /abs/path/to/my-cars mcp
```

Give the agent [skills/botty-shop/SKILL.md](skills/botty-shop/SKILL.md), which covers the workflow, handles, signing and refusal codes. The [MCP chapter](https://jeffreykent.dev/docs/botty-shop/mcp.html) describes the protocol details.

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

The release rule is: nothing is released unless every requirement in its policy has accepted evidence that still stands.

- [Dive](https://github.com/Chelis-Lang/dive) checks the TLA+ models of the rule in `models/` in every state they can reach.
- [Verus](https://github.com/verus-lang/verus), run through [Sail](https://github.com/Chelis-Lang/sail), proves the rule's code in `crates/release` for every length of history: id resolution, the gate `publish` runs and the review transitions.
- [Kani](https://github.com/model-checking/kani) checks that the fit map's car counts are exact or refused, never wrapped, and that the `--as-of` date parser never panics.
- Dive validates recorded runs, from the proved code and the demo, against the TLA+ model.

Each guarantee has a stated limit: the TLA+ models are small finite instances, the Verus proof is relative to its specification and does not cover SQLite or the geometry worker, Kani's results hold within its bounds, and run validation covers the runs it is given.

`python3 tools/verify.py` runs these checks; it needs Dive, Sail and Kani. It writes a receipt for each of its three jobs (design, code and runs) to `evidence/verification/`. See the [Verification](https://jeffreykent.dev/docs/botty-shop/verification.html) chapter.

## Record integrity

The any-one-live support rule comes from [De Lore Is](https://github.com/jeffreykentjr/deloreis). The ledger is one SQLite file per project, linked into the executable: no server to run or lose, atomic writes that survive a crash, and a file format SQLite plans to support through 2050, so a copy of the project is its backup and its handoff. [Why SQLite](https://jeffreykent.dev/docs/botty-shop/why-sqlite.html) covers the choice and the database's history. The ledger keeps every record as follows:

- SQLite triggers make the ledger append-only.
- Every write is logged in a hash-chained transaction log and signed with an Ed25519 key that `botty.json` trusts and that is kept outside the project.
- `botty-shop verify` names any record edited behind the triggers and replays a release from its record.
- `verify --trust` rejects a log rebuilt under another key, and `verify --head` catches a log cut back from a head it printed earlier.
- Review and trace queries answer as of an earlier edition, transaction or time.

## Develop and test

Building from a clone needs Rust 1.89+, Node.js 22.12+, Python 3.11+ and [uv](https://docs.astral.sh/uv/); the book needs mdbook 0.5.2. Godot and Blender are needed only for the engine suites and for regenerating evidence.

```sh
cargo build --locked
python3 tools/check.py
```

`tools/check.py` runs every check CI runs and skips the engine suites when Godot or Blender is missing. The [Development appendix](https://jeffreykent.dev/docs/botty-shop/development.html) lists each check and suite.

## Roadmap

[ROADMAP.md](ROADMAP.md) lists open ideas, each with the case that should pass before it ships.

## License and contributing

Botty Shop is MIT licensed; see [LICENSE](LICENSE). Issues are welcome. Outside pull requests aren't accepted at the moment; see [CONTRIBUTING.md](CONTRIBUTING.md).

The modular kit by DemonioPuerto and the Kenney Car Kit and Club Racer are CC0; their supplier files keep their notices. Dependency notices are in `geometry/NOTICES.txt`, `demos/web/THREE-LICENSE.txt` and `demos/web/RAPIER-LICENSE.txt`.
