# What Botty Shop is

Botty Shop is for game developers whose players pick or customize vehicles built from modular parts: asset packs, supplier models, your own CAD. Every part file can be fine on its own while some combinations clip or break. Once a part changes, nobody can say which shipped cars carry it or whether anyone checked them, and a coding agent swapping assets makes both problems worse.

Botty Shop puts each car together from part files pinned by version, composes it into one binary glTF file (GLB) for your game to load, and measures whether those parts fit each other on the assembled car. It releases a car only after the inspections your project requires have been recorded and accepted, and it keeps a record of which part files went into each released car.

Three words come up on every page. A *trim* is one variant of a car that your game offers, such as the street or rally version of the same chassis. A *candidate* is a proposed build of a trim: the part chosen at each position plus the GLB composed from them. An *edition* is a candidate that passed its inspections and was released under a name such as `rally-v2`.

Every change is signed with a key, so the record shows who approved what. A team can give keys roles, such as inspector or release manager, and require a role for a given decision. A solo developer can do every step with one key: `init` makes the key that ran it the release manager, and no step in [Your first project](first-project.md) needs another role.

![A van with its stock tire, released, beside the same van with a supplier's bigger tire that cuts into the wheel arch, rejected](figures/fit-verdict.png)

*Both tires are valid GLB files. Only a fit inspection of the assembled van tells them apart.*

## What it does

A car is a chassis with named positions (body, nose, four wheels) and a part revision such as `nose.sport@2` fitted at each one. The file players get is the one the team inspected and approved.

- **Fit across combinations.** `inspect-fit` measures the assembled car, and `fit-map` asks the same question of every combination the catalog lets a player order. The [demo](demo.md) shows a supplier's tire refused this way.
- **A gate on release.** A car cannot ship without accepted inspection evidence, and withdrawing that evidence later flags the cars it let out. The rule is proved with Dive, Verus and Kani as well as tested; [Verification](verification.md) shows what each tool checks and where the proofs stop.
- **Agents under the same rules.** `botty-shop mcp` serves the same operations to coding agents over MCP. An agent's writes meet the same gate and are signed and logged like yours ([Use from an agent](mcp.md)).
- **A record of every car.** Every write is a signed transaction in a hash chain, kept in an append-only SQLite ledger that travels with the project ([Why SQLite](why-sqlite.md)). For a released car you can ask what went into it and why it was let out, and for a changed part, which shipped cars carry it.

## How it fits your game

A released car is an ordinary GLB file in `.botty-shop/exports/`, and your game loads it as it would any other model. The [demo](demo.md#drive-the-cars) drives the released cars on a Godot track and in a browser viewer. A part is a named node of a GLB file with its children, or a whole GLB scene, modeled in meters with +Y up and −Z forward ([Bring a model from an art tool](authoring.md#bring-a-model-from-an-art-tool)). If your game ships cars inside packaged builds, `register-load` records which car file a packaged build actually loaded, and `service` records which parts were installed on a player's saved car ([As-built traceability](traceability.md)).

## Ideas from manufacturing

Carmakers face the same problem whenever a supplier revises a part. Product lifecycle management (PLM) tracks which revision of each part is in each car, which in a game answers which released cars still carry the old tire after an artist updates it. Quality management (QMS) records what was inspected, what failed and what shipped anyway under an agreed exception, such as a car with a known clipping flaw allowed into a preview build. The book uses their terms where they fit, and [Core model](model.md#standard-terms) maps them to commands.

## The lifecycle at a glance

1. **Propose a change.** Pick a trim and the parts to swap, and `propose` builds the candidate and its GLB. `request` can first record a brief with alternatives, and `schedule` can limit the change to one DLC pack, one platform and a range of game build numbers. ([Change control](change.md))
2. **Inspect it.** `inspect-fit` measures how the parts fit on the assembled car, and `evidence` records any other check someone made, such as a drive test in the engine. ([Inspection and evidence](inspection.md))
3. **Decide.** The release policy in `botty.json` lists the inspections every car needs before it ships. `decide` accepts or rejects each one, citing the evidence. ([Release gating](release.md))
4. **Release.** `publish` turns the candidate into an edition only when each required inspection has an accepted decision citing evidence that has not been withdrawn. ([Release gating](release.md#what-the-gate-checks))
5. **Handle a failure.** `open-ncr` holds a candidate after a failed measurement, and `concession` lets it ship anyway to one pack, platform and range of builds. ([Nonconformance](nonconformance.md))
6. **Trace it later.** `where-used` lists the released cars that carry a part, `trace-forward` finds every release and saved car a withdrawn inspection reached, and `provenance` follows a saved car back to its source files. ([As-built traceability](traceability.md), [Provenance](provenance.md))

[Core model](model.md#the-lifecycle) shows the record each step writes.

## How it runs

Everything runs locally. One Rust executable, `botty-shop`, holds the catalog resolver, the release checks and the ledger, and a bundled Node worker composes the GLB. The same operations are available as a command-line tool and as an MCP server. The CLI prints tables and short summaries, `--json` prints the same results as JSON, and MCP tools return them as structured content. The source is at [github.com/jeffreykentjr/botty-shop](https://github.com/jeffreykentjr/botty-shop).

## How the book is organized

[Install](install.md) gets the `botty-shop` binary onto your PATH. The [demo](demo.md) runs the whole flow in a fresh directory, then asks what shipped, which released cars still carry a superseded part and why a decision stands. [Your first project](first-project.md) takes an empty directory to a published edition one command at a time.

[Core model](model.md) defines the records, and the guides follow a change from [change control](change.md) through [inspection](inspection.md), [release gating](release.md) and [nonconformance](nonconformance.md), then into [as-built traceability](traceability.md) and [provenance](provenance.md). [Verification](verification.md) covers the proofs, and [Authoring and tools](authoring.md) covers writing the catalog, importing art and the helper scripts.

The reference pages cover [using the shop from an agent over MCP](mcp.md), every [command](cli.md), [refusal code](refusals.md), [environment variable](environment.md) and [`botty.json` key](catalog.md), and [troubleshooting](troubleshooting.md). [Development](development.md) covers building from source, the checks and regenerating evidence.
