# Botty Shop

[![Shop checks](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml/badge.svg)](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml)

**Assembles cars for video games from revisioned 3D parts, and releases only the ones with evidence that they fit.**

- **Catches what file checks miss.** A supplier's oversized tire is a valid GLB that renders and steers, and it cuts 70 mm into every wheel arch at 18° of steering lock. The fit inspection measures it and the release gate refuses it.
- **Checks every car you can sell.** `fit-map` sweeps all 5.6 × 10¹⁸ configurations of the demo van through the steering lock and finds that its own stock front tires clip by 20.4 mm.
- **Manufacturing discipline for game assets.** Change orders, release records, nonconformances and where-used queries, borrowed from PLM and QMS.
- **A signed record.** Every write goes to an append-only SQLite ledger, hash-chained and Ed25519-signed; a copy of the project can be verified offline.
- **A proved release rule.** Checked with Dive, proved with Verus and bounded-checked with Kani.
- **Built for coding agents.** The same commands run as MCP tools.

![Rally v2, Panel Van and Paddock Sprint in the garage](https://raw.githubusercontent.com/jeffreykentjr/botty-shop/main/book/src/figures/garage.webp)

## Install

```sh
cargo install botty-shop --locked
```

Botty Shop needs Node.js 22.12 or later at runtime, and Rust 1.89 or later to build. Linux x86_64 and aarch64 archives with SHA-256 checksums are on the [Releases](https://github.com/jeffreykentjr/botty-shop/releases) page, and `cargo binstall botty-shop` fetches them. macOS builds from source; Windows is not supported.

## Try it

The demo builds a garage of released cars and a rejected tire trial. It needs Python 3.11+:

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
