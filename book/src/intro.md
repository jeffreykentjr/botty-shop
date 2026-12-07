# What Botty Shop is

Botty Shop is for game developers whose players pick or customize vehicles built from modular parts: asset packs, supplier models, your own CAD. Every part file can be fine on its own while some combinations clip or break. Once a part changes, nobody can say which shipped cars carry it or whether anyone checked them, and a coding agent swapping assets makes both problems worse.

Botty Shop builds game cars the way a factory builds real ones. It assembles them from versioned parts, inspects every combination for fit, ships only what passed and keeps a signed record of what went into each car.

![A van with its stock tire, released, beside the same van with a supplier's bigger tire that cuts into the wheel arch, rejected](figures/fit-verdict.png)

*Both tires are valid GLB files. Only a fit inspection of the assembled van tells them apart.*

## What it does

A car is a chassis with named positions (body, nose, four wheels) and a part revision such as `nose.sport@2` fitted at each one. Botty Shop composes it into the binary glTF file (GLB) the game loads, and the file players get is the one the team inspected and approved.

- **Fit across combinations.** Fit inspection measures the assembled car, so it catches a tire that cuts into its arch even when every file passes validation. `fit-map` asks the same question of every combination the catalog lets a player order. The [demo](demo.md) shows a supplier's tire refused this way.
- **A gate on release.** A car cannot ship without accepted inspection evidence, and withdrawing that evidence later flags the cars it let out. The rule is proved with Dive, Verus and Kani as well as tested; [Verification](verification.md) shows what each tool checks and where the proofs stop.
- **Agents under the same rules.** `botty-shop mcp` serves the same operations to coding agents over MCP. An agent's writes meet the same gate and are signed and logged like yours ([Use from an agent](mcp.md)).
- **A record of every car.** Every write is a signed transaction in a hash chain, kept in an append-only SQLite ledger that travels with the project ([Why SQLite](why-sqlite.md)). For a released car you can ask what went into it and why it was let out, and for a changed part, which shipped cars carry it.

## Borrowed from manufacturing

A carmaker faces the same questions whenever a supplier revises a part: which cars already carry the old revision, does the new one fit, who checked it and with what evidence. Manufacturers answer them with two disciplines. Product lifecycle management (PLM) controls what a product is: item revisions, bills of materials (BOMs), change orders and releases. Quality management (QMS) controls what went wrong and how it was handled: inspections, nonconformance reports, concessions and traceability from a defect to every unit it reached. Botty Shop applies both to game cars.

## The lifecycle at a glance

1. **Change request.** `request` records a brief and the alternatives to weigh against a baseline. ([Change control](change.md))
2. **Change order.** `propose` carries out one alternative against a baseline candidate, and `schedule` limits it to a pack, platform and build range (effectivity).
3. **Candidate.** The resolved BOM and its composed GLB, identified by the SHA-256 of the BOM. `compare` shows which positions changed and which inspections still apply.
4. **Inspection evidence.** `inspect-fit` measures the car against a fit plan, and `evidence` records an observation with its method, attachment and conditions. ([Inspection and evidence](inspection.md))
5. **Decision.** `decide` accepts or rejects a requirement, citing observations. A decision stands while one of them is live, and an acceptance counts only if its signer holds the approver role the policy names.
6. **Release.** `publish` re-checks the gate under the writer lock and freezes the edition: BOM, GLB digest, policy and every decision. ([Release gating](release.md))
7. **Nonconformance and concession.** `open-ncr` holds a candidate on a failed measurement, and `concession` lets it ship only to a named target and build range. ([Nonconformance](nonconformance.md))
8. **Where-used and as-built.** `where-used` lists the released cars that carry a part. `register-load` and `service` record what packaged builds and saved cars actually loaded, and `trace-forward` goes from a suspect observation to every release and saved car it reached. ([As-built traceability](traceability.md))
9. **Provenance and attestation.** `provenance` walks a saved car back to its source bytes, `attest` signs an in-toto statement with SLSA provenance, and `verify --rebuild` recomposes the release byte for byte. ([Provenance](provenance.md))

[Core model](model.md#the-lifecycle) shows the record each stage writes.

## How it runs

Everything runs locally. One Rust executable, `botty-shop`, holds the catalog resolver, the release checks and the ledger, and a bundled Node worker composes the GLB. The same operations are available as a command-line tool and as an MCP server. The CLI prints tables and short summaries, `--json` prints the same results as JSON, and MCP tools return them as structured content. The source is at [github.com/jeffreykentjr/botty-shop](https://github.com/jeffreykentjr/botty-shop).

## Standard terms

Several commands and JSON fields use shorter names than the PLM and QMS terms: a change order is made with `propose`, and a decision is stored with type `ruling`.

| PLM/QMS term | In Botty Shop | Example |
| --- | --- | --- |
| Item revision | Part revision in the catalog | `nose.sport@2` |
| BOM occurrence | Slot or occurrence path on the chassis | `Front`, `Equipment__Cargo` |
| Variant BOM | Catalog `base` selections plus a trim | `rally` trim selects `body.rally@1` |
| Change request (ECR) | `request` with a brief and alternatives | `request winter ...` |
| Change order (ECO) | `propose` with a baseline; stored in the BOM as `work_order` | `--set Front=nose.sport@2` |
| Effectivity record | `schedule` for a pack, platform and build range; listed by `orders` | builds 1042–1099 |
| Release candidate | Frozen BOM and GLB, identified by digest and optionally named | `569217f`, `sport-nose` |
| Inspection requirement | Entry in `policy.required`; JSON fields call its name `scope` | `WheelFL.fit`, `car.engine` |
| Supporting evidence | Observation with method, attachment and conditions; `coverage` lists them as `grounds` | `evidence ... --attachment` |
| Inspection decision | `decide` accept or reject, citing observations; stored with type `ruling` | `decide ... accept --support fit` |
| Nonconformance (NCR) | `open-ncr` on a failed measured characteristic | holds the candidate |
| Concession | `concession` for one NCR and a build range | preview builds 4–5 |
| First article inspection (FAI) | `first-article` on a trial fit | rear turbine rim |
| Release record | Written by `publish`, stored under `receipt_id` | `show rally-v2` |
| Where-used | `where-used`, `impact` | `where-used nose.stock@1` |
| As-built record | Registered package load and saved-car service history | `register-load`, `service` |
| Release attestation | in-toto statement with SLSA provenance, signed by a release manager | `attest rally-v2` |

## How the book is organized

[Install](install.md) gets the `botty-shop` binary onto your PATH. The [demo](demo.md) runs the whole flow in a fresh directory, then asks what shipped, which released cars still carry a superseded part and why a decision stands. [Your first project](first-project.md) takes an empty directory to a published edition one command at a time.

[Core model](model.md) defines the records, and the guides follow a change from [change control](change.md) through [inspection](inspection.md), [release gating](release.md) and [nonconformance](nonconformance.md), then into [as-built traceability](traceability.md) and [provenance](provenance.md). [Verification](verification.md) covers the proofs, and [Authoring and tools](authoring.md) covers writing the catalog, importing art and the helper scripts.

The reference pages cover [using the shop from an agent over MCP](mcp.md), every [command](cli.md), [refusal code](refusals.md), [environment variable](environment.md) and [`botty.json` key](catalog.md), and [troubleshooting](troubleshooting.md). [Development](development.md) covers building from source, the checks and regenerating evidence.
