# Install

To run Botty Shop you need the `botty-shop` executable on your PATH and Node.js. The executable carries the rest: the starter kit, the catalog schema and the glTF worker that composes and measures each GLB.

## Requirements

- **Node.js 22.12 or later on PATH**, at runtime. Every command that composes or measures a car (`check`, `propose`, `inspect-fit`, `fit-map` and the rest) starts `node` to run the embedded worker. Without it they refuse with `node-not-found` or `node-too-old`; commands that only read the ledger work without Node.
- **Linux x86_64 or aarch64 with glibc 2.35 or later, or macOS.** Release archives are built for `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`; on macOS, `botty-shop` builds [from crates.io](#from-cratesio). Windows is not supported in 0.1.0.
- **Rust 1.89 or later**, only to build from source or install with `cargo install`.

## Release archive

Each [GitHub release](https://github.com/jeffreykentjr/botty-shop/releases) has an archive per platform and its SHA-256. Download both, check the archive, and put the binary on your PATH:

```sh
target=x86_64-unknown-linux-gnu   # or aarch64-unknown-linux-gnu
base=https://github.com/jeffreykentjr/botty-shop/releases/download/v0.1.0
curl -LO "$base/botty-shop-0.1.0-$target.tar.gz"
curl -LO "$base/botty-shop-0.1.0-$target.tar.gz.sha256"
sha256sum -c "botty-shop-0.1.0-$target.tar.gz.sha256"
tar -xzf "botty-shop-0.1.0-$target.tar.gz"
mkdir -p ~/.local/bin
cp "botty-shop-0.1.0-$target/botty-shop" ~/.local/bin/
botty-shop --version
```

```text
botty-shop 0.1.0
```

If `botty-shop` is not found, add `~/.local/bin` to PATH, or copy the binary to another directory on it. The archive directory `botty-shop-0.1.0-<target>/` also holds `LICENSE`, `README.md`, `CHANGELOG.md`, `THIRD-PARTY-LICENSES`, the agent skill `skills/botty-shop/SKILL.md`, and the notices for the embedded worker (`geometry/NOTICES.txt`) and starter kit (`kit/ASSET-LICENSE.txt`).

## From crates.io

```sh
cargo install botty-shop --locked
```

This builds from source with Rust 1.89 or later.

On Linux, [cargo-binstall](https://github.com/cargo-bins/cargo-binstall) fetches the release archive instead of compiling; elsewhere it falls back to building from source:

```sh
cargo binstall botty-shop
```

## From source

```sh
git clone https://github.com/jeffreykentjr/botty-shop
cd botty-shop
cargo install --locked --path .
```

`cargo build --locked` builds `target/debug/botty-shop` without installing it. [Development](development.md) covers the checks.

## What needs a checkout

The binary alone runs every command, starts projects from its embedded starter kit and serves MCP. [Your first project](first-project.md) needs nothing else. These need the repository:

- the [five-minute demo](demo.md) and the other scripts in `tools/` (Python 3.11+), such as `showcase.py`, `drive.py`, `coachworks.py` and `fleet.py`;
- the browser and Godot demos in `demos/`, and the Fleet and Coachworks kits in `kits/`;
- the recorded inspections and verification receipts in `evidence/`, and the formal checks in `tools/verify.py`.

Some scripts need more: Godot 4.7 for packaged game loads, Blender for the Blender adapter, and Sail, Dive and Kani for `tools/verify.py`. Each chapter names what its commands need.

## Status and compatibility

- **Version.** 0.1.0 is the first public release.
- **Platforms.** Each release is built and smoke-tested (`--version`, `key new`, `init`, `check`) on Ubuntu 22.04 x86_64 and aarch64, with Node.js 22. macOS is not tested in CI. The full check suite runs on Ubuntu with Node.js 22.
- **Catalog.** `botty.json` declares `schema_version` 1 or 2; version 2 adds nested assemblies and option rules. Any other version fails preflight with `unsupported-schema`. `botty-shop schema` prints the JSON Schema, and [botty.json](catalog.md) describes each key.
- **Ledger.** The ledger is `.botty-shop/ledger.sqlite` in the project. Opening a ledger written before the transaction log or before signing upgrades it in place: a ledger without a log records everything it holds as one `import` transaction on its next write, and a log without signatures gains the signer columns, with its earlier transactions left unsigned and named by `verify`. Every existing record is kept as it was.
