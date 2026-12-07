# Botty Shop

[![Shop checks](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml/badge.svg)](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml)

**Botty Shop manufactures video game cars with quality control and lifecycle management.**

It is for game developers, solo or in small teams and often working with coding agents, whose players pick or customize vehicles built from modular 3D parts: asset packs, supplier models or their own CAD.

Every part file can be fine on its own while some combinations of parts clip or break. Once a part changes, nobody can say which shipped cars carry it or whether that combination was checked, and an agent swapping assets makes both harder to answer.

Botty Shop builds game cars the way a factory builds real ones. It assembles each car from versioned GLB parts, inspects the combinations for fit, releases only what passed as a GLB file your game loads, and keeps a signed record of what went into each car.

- **Fit across the catalog.** It measures how each wheel and tire clears the body through steering lock and suspension travel, for one car or for every combination the catalog allows. File validators check each part alone and can't see these clashes.
- **No release without evidence.** A car ships only when every inspection its policy requires has an accepted decision backed by recorded evidence. That rule is model-checked and proved; [Verification](https://jeffreykent.dev/docs/botty-shop/verification.html) shows how Dive, Verus and Kani check it.
- **Agents under the same gate.** Coding agents run the same commands through MCP, and their writes are signed and gated like a person's.

<img src="https://raw.githubusercontent.com/jeffreykentjr/botty-shop/main/book/src/figures/fit-verdict.png" width="640" alt="Two views of a van's front wheel: the stock tire clears the wheel arch and is released; a bigger supplier tire cuts into the arch and is rejected.">

## Install

```sh
cargo install botty-shop --locked
```

It needs Rust 1.89 or later to build and Node.js 22.12 or later at runtime. Linux archives are on the [Releases](https://github.com/jeffreykentjr/botty-shop/releases) page, macOS builds from source, and Windows is not supported.

## Start a project

Make a signing key and a project with the starter catalog:

```sh
botty-shop key new maker
BOTTY_SHOP_SIGNER=maker botty-shop --project /abs/path/to/my-cars init
```

[Your first project](https://jeffreykent.dev/docs/botty-shop/first-project.html) takes it from there to a released car. To hand the project to Claude Code instead, register it as an MCP server:

```sh
claude mcp add botty-shop -e BOTTY_SHOP_SIGNER=maker -- botty-shop --project /abs/path/to/my-cars mcp
```

Then give the agent [SKILL.md](https://github.com/jeffreykentjr/botty-shop/blob/main/skills/botty-shop/SKILL.md). The [MCP chapter](https://jeffreykent.dev/docs/botty-shop/mcp.html) covers other clients.

## Documentation

[The Botty Shop book](https://jeffreykent.dev/docs/botty-shop/) starts with a [five-minute demo](https://jeffreykent.dev/docs/botty-shop/demo.html), then covers how catalogs, inspections and releases work, the guides and the CLI reference. [ROADMAP.md](https://github.com/jeffreykentjr/botty-shop/blob/main/ROADMAP.md) lists open ideas.

To work on Botty Shop, run `python3 tools/check.py` from a clone; the [Development appendix](https://jeffreykent.dev/docs/botty-shop/development.html) lists what it needs.

## License and contributing

MIT; see [LICENSE](https://github.com/jeffreykentjr/botty-shop/blob/main/LICENSE). Issues are welcome. Outside pull requests aren't accepted at the moment; see [CONTRIBUTING.md](https://github.com/jeffreykentjr/botty-shop/blob/main/CONTRIBUTING.md). The demo kits are CC0 and keep their notices, and dependency notices ship in `THIRD-PARTY-LICENSES` and `geometry/NOTICES.txt`.
