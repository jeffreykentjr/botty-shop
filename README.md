# Botty Shop

[![Shop checks](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml/badge.svg)](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml)

**Version control and release checks for modular game cars.** Botty Shop builds each car from revisioned 3D parts, checks that the parts actually fit together, and ships a car only when its required checks have passed.

Games that let players customize vehicles combine parts from many sources. Every file can be valid on its own while some combinations clip, and once a part changes it is hard to say which shipped cars carry it. Botty Shop borrows the answer manufacturers use, product lifecycle management (PLM) and quality management (QMS):

- **Versioned builds.** Each car is a list of part revisions. Changes are proposed against a released version and compared with it.
- **Fit checks.** It measures clearance between parts as they move, such as wheels turning against their arches, for one car or for every combination the catalog allows.
- **Release gates.** A car ships only when each required inspection has recorded evidence and an accepted decision.
- **Traceability.** Every change is signed and kept in an append-only log. You can find every released car that uses a part, and see what reviewers knew when it shipped.
- **Verified release rule.** The rule that decides what ships is model-checked with Dive, proved with Verus and bounded-checked with Kani.
- **CLI and MCP.** People and coding agents use the same commands.

![Three released cars from the demo](https://raw.githubusercontent.com/jeffreykentjr/botty-shop/main/book/src/figures/garage.webp)

## Install

```sh
cargo install botty-shop --locked
```

Botty Shop needs Node.js 22.12 or later at runtime, and Rust 1.89 or later to build. Linux x86_64 and aarch64 archives with SHA-256 checksums are on the [Releases](https://github.com/jeffreykentjr/botty-shop/releases) page, and `cargo binstall botty-shop` fetches them. macOS builds from source; Windows is not supported.

## Try it

The demo builds a few released cars, including one where an oversized tire was rejected for clipping. It needs Python 3.11+:

```sh
git clone https://github.com/jeffreykentjr/botty-shop
cd botty-shop
python3 tools/showcase.py target/my-garage
botty-shop --project target/my-garage/van why oversize-trial car.clearance
botty-shop --project target/my-garage/van fit-map
python3 tools/drive.py --project target/my-garage --edition rally-v2
```

The last command serves the released car at `http://127.0.0.1:8040/` to drive. The [demo chapter](https://jeffreykent.dev/docs/botty-shop/demo.html) walks through the output, and [Your first project](https://jeffreykent.dev/docs/botty-shop/first-project.html) starts a project of your own.

## Agents

```sh
botty-shop key new maker
BOTTY_SHOP_SIGNER=maker botty-shop --project /abs/path/to/my-cars init
claude mcp add botty-shop -e BOTTY_SHOP_SIGNER=maker -- botty-shop --project /abs/path/to/my-cars mcp
```

Give the agent [SKILL.md](https://github.com/jeffreykentjr/botty-shop/blob/main/skills/botty-shop/SKILL.md). The [MCP chapter](https://jeffreykent.dev/docs/botty-shop/mcp.html) covers other clients.

## Documentation

[The Botty Shop book](https://jeffreykent.dev/docs/botty-shop/) covers the model, the guides, [verification](https://jeffreykent.dev/docs/botty-shop/verification.html) and its limits, [why SQLite](https://jeffreykent.dev/docs/botty-shop/why-sqlite.html), and the CLI reference. [ROADMAP.md](https://github.com/jeffreykentjr/botty-shop/blob/main/ROADMAP.md) lists open ideas.

To work on Botty Shop, run `python3 tools/check.py` from a clone; the [Development appendix](https://jeffreykent.dev/docs/botty-shop/development.html) lists what it needs.

## License and contributing

MIT; see [LICENSE](https://github.com/jeffreykentjr/botty-shop/blob/main/LICENSE). Issues are welcome. Outside pull requests aren't accepted at the moment; see [CONTRIBUTING.md](https://github.com/jeffreykentjr/botty-shop/blob/main/CONTRIBUTING.md). The demo kits are CC0 and keep their notices, and dependency notices ship in `THIRD-PARTY-LICENSES` and `geometry/NOTICES.txt`.
