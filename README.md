# Botty Shop

[![Shop checks](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml/badge.svg)](https://github.com/jeffreykentjr/botty-shop/actions/workflows/check.yml)

**Botty Shop assembles video game cars from versioned 3D parts, checks that the parts fit, and releases only the cars that pass.**

It is for game developers whose players pick or customize vehicles: a body, wheels, tires and other parts from asset packs, suppliers or your own modeling. Each part file can be fine on its own while some combinations clip, and once a part changes it is hard to say which shipped cars use it.

Botty Shop handles this the way car makers do, with product lifecycle management (PLM) and quality management (QMS):

- **Fit checks.** It measures how each wheel and tire clears the body through steering and suspension travel, for one car or every combination your catalog allows.
- **Release gate.** A car is released only when every check your policy requires has passed and been signed off. The rule behind the gate is [formally verified](https://jeffreykent.dev/docs/botty-shop/verification.html).
- **A record of what shipped.** Every change is signed and logged, so you can find every released car that uses a part and see what was checked before it went out.
- **Coding agents.** An agent can run the same commands over MCP, the protocol coding agents use to call tools, and is held to the same gate.

A released car is an ordinary GLB file, so your engine loads it like any other glTF model.

<img src="https://raw.githubusercontent.com/jeffreykentjr/botty-shop/main/book/src/figures/fit-verdict.png" width="640" alt="A van's front wheel twice: the stock tire clears the wheel arch and is released; a bigger supplier tire cuts into the arch and is rejected.">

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

To give the project to Claude Code, register it as an MCP server and give the agent [SKILL.md](https://github.com/jeffreykentjr/botty-shop/blob/main/skills/botty-shop/SKILL.md):

```sh
claude mcp add botty-shop -e BOTTY_SHOP_SIGNER=maker -- botty-shop --project /abs/path/to/my-cars mcp
```

## Documentation

[The Botty Shop book](https://jeffreykent.dev/docs/botty-shop/) covers the workflow, each guide, [MCP](https://jeffreykent.dev/docs/botty-shop/mcp.html) and the CLI reference. [ROADMAP.md](https://github.com/jeffreykentjr/botty-shop/blob/main/ROADMAP.md) lists what is planned.

## License

MIT; see [LICENSE](https://github.com/jeffreykentjr/botty-shop/blob/main/LICENSE). Issues are welcome; outside pull requests aren't accepted ([CONTRIBUTING.md](https://github.com/jeffreykentjr/botty-shop/blob/main/CONTRIBUTING.md)).
