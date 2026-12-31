# Botty Shop

[![Shop checks](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml/badge.svg)](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml)

**Botty Shop manufactures video game cars with versioning, quality control, and lifecycle tracking.**

It's for game devs (and their agents) whose players pick or customize vehicles. You can work with bodies, wheels, tires and other parts from asset packs, suppliers or your own modeling. Checks for dimension fits keep you from shipping a broken car, and a rigorously enforced process tracks what parts shipped, in case one of your agents goes off the rails.

Botty Shop handles this the way car makers do, with product lifecycle management (PLM) and quality management (QMS):

- **Fit checks.** It measures how each wheel and tire clears the body through steering and suspension travel, for one car or every combination your catalog allows.
- **Release gate.** A car is released only when every check your policy requires has passed and been signed off. The rule behind the gate is [formally verified](https://jeffreykent.dev/docs/botty-shop/verification.html).
- **Provenance.** Every change is signed and logged, so you can find every released car that uses a part and see what was checked before it went out.
- **Coding agents.** An agent can run the same commands over MCP, the protocol coding agents use to call tools, and is held to the same gate.

A released car is an ordinary GLB file, so your engine loads it like any other glTF model.

<img src="https://raw.githubusercontent.com/jeffreykentjr/botty-shop/main/book/src/figures/fit-verdict.png" alt="A van's front wheel twice: the stock tire clears the wheel arch and is released; a bigger supplier tire cuts into the arch and is rejected.">

## Install

```sh
cargo install botty-shop --locked
```

Botty Shop needs Node.js 22.12 or later, which it uses to assemble and measure GLB files. Building needs Rust 1.89 or later. Linux archives are on the [Releases](https://github.com/jeffreykentjr/botty-shop/releases) page; on macOS, build from source. Windows is not supported yet.

## Start a project

Every change is signed with a key on your machine. Create one, then a project with the starter catalog:

```sh
botty-shop key new maker
BOTTY_SHOP_SIGNER=maker botty-shop --project my-cars init
```

[Your first project](https://jeffreykent.dev/docs/botty-shop/first-project.html) goes from there to a released car, and [Bring a model from an art tool](https://jeffreykent.dev/docs/botty-shop/authoring.html#bring-a-model-from-an-art-tool) covers your own parts. The [demo](https://jeffreykent.dev/docs/botty-shop/demo.html) shows the whole workflow on sample cars.

To give the project to Claude Code, register it as an MCP server:

```sh
claude mcp add botty-shop -e BOTTY_SHOP_SIGNER=maker -- botty-shop --project /abs/path/to/my-cars mcp
```

The [Botty Shop skill](skills/botty-shop/SKILL.md) teaches an agent the whole workflow. In Claude Code:

```sh
claude plugin install botty-shop --marketplace jeffreykentjr/botty-shop
```

In Codex:

```sh
codex plugin marketplace add jeffreykentjr/botty-shop
codex plugin add botty-shop@botty-shop
```

In any other agent:

```sh
npx skills add jeffreykentjr/botty-shop --skill botty-shop
```

## Documentation

[The Botty Shop book](https://jeffreykent.dev/docs/botty-shop/) covers the workflow, each guide, [MCP](https://jeffreykent.dev/docs/botty-shop/mcp.html) and the CLI reference. [ROADMAP.md](https://github.com/jeffreykentjr/botty-shop/blob/main/ROADMAP.md) lists what is planned.

## License

MIT; see [LICENSE](https://github.com/jeffreykentjr/botty-shop/blob/main/LICENSE). Issues are welcome; outside pull requests aren't accepted ([CONTRIBUTING.md](https://github.com/jeffreykentjr/botty-shop/blob/main/CONTRIBUTING.md)).
