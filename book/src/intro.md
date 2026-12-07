# What Botty Shop is

Botty Shop assembles cars for video games from revisioned parts and decides which of them may ship. A car is a chassis with named positions (body, nose, four wheels) and a part revision such as `nose.sport@2` fitted at each one. A live game can ship new car editions every week, and players see the binary glTF file (GLB) the game actually loads. Botty Shop makes sure that file is the one the team inspected and approved, and keeps the record of why it was allowed out.

![Rally v2, Panel Van and Paddock Sprint in the garage](figures/garage.webp)

## The tire that passed every file check

A supplier sends an oversized tire for the Panel Van. The GLB is well formed, and the tire renders and turns in the engine. At 18° of steering lock it cuts 70 mm into every wheel arch: 441 intersecting triangle pairs, where the stock tire has none and clears the arch by 68 mm. Botty Shop's fit inspection measures the overlap, the inspector rejects the trial, and `publish` refuses to release it. The van ships on its stock tires.

`fit-map` then puts the same question to every van the catalog can sell, about 5.6 × 10¹⁸ orderable combinations, of which 18.2% fit. It finds that the van's own stock front tires reach 20.4 mm into the arch at full lock. A missing supplier dimension is reported as unmeasured, never filled with a default. See [Inspection and evidence](inspection.md).

## Borrowed from manufacturing

A carmaker faces the same questions whenever a supplier revises a part: which cars already carry the old revision, does the new one fit, who checked it and with what evidence. Manufacturers answer them with two disciplines. Product lifecycle management (PLM) controls what a product is: item revisions, bills of materials (BOMs), change orders and releases. Quality management (QMS) controls what went wrong and how it was handled: inspections, nonconformance reports, concessions and traceability from a defect to every unit it reached. Botty Shop applies both to game cars, so a team can say what it approved, what it delivered and why. One rule anchors the whole system:

> Nothing is released unless every requirement in its policy has accepted evidence that still stands.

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

## What is checked and proved

- **The design.** Dive, a model checker, explores every state of the release rule's TLA+ model and finds none that breaks it: `Safe` holds in all 580 reachable states of the release model and all 64 of the two-publisher race. Remove the guard on `Publish` and Dive finds the violation in two steps.
- **The release code.** Verus, a proof checker for Rust, proves all 61 functions in `crates/release` for every input and every length of history, including id resolution, the gate `publish` runs and `Review::publish`, which publishes exactly when the model allows it. `cargo build` erases the proofs, so the service ships the code that was proved.
- **The shipped Rust.** Kani, a bounded model checker for Rust, checks that the fit map's car counts are exact or refused, never wrapped, and that the `--as-of` date parser never panics.
- **Real runs.** Dive validates 17,954 generated runs and 10 recorded reviews against the model.

[Verification](verification.md) states each guarantee and its limits.

Every write is a signed transaction in a hash chain, kept in an append-only SQLite ledger that travels with the project. [Why SQLite](why-sqlite.md) explains the choice.

## How it runs

Everything runs locally. The source is at [github.com/jeffreykentjr/botty-shop](https://github.com/jeffreykentjr/botty-shop). One Rust executable, `botty-shop`, holds the catalog resolver, the release checks and the ledger. A bundled Node worker composes the GLB. The same operations are available as a command-line tool and as an MCP server for agents. The CLI prints tables and short summaries, `--json` prints the same results as JSON, and MCP tools return them as structured content.

## Standard terms

The book uses standard PLM and QMS vocabulary. Some commands and JSON fields keep shorter names; this table maps them.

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

[Core model](model.md) defines the records, and [Why SQLite](why-sqlite.md) explains where they are kept. The guides follow a change from [change control](change.md) through [inspection](inspection.md), [release gating](release.md) and [nonconformance](nonconformance.md). [As-built traceability](traceability.md) follows a release into packaged builds and saved cars, and [Provenance](provenance.md) walks a saved car or GLB back to its source files, attests releases and rebuilds them. [Verification](verification.md) checks the release rule four ways: Dive on the TLA+ design, Verus through Sail on the release code, Kani on the shipped counting and parsing code, and Dive on recorded runs. [Authoring and tools](authoring.md) covers writing the catalog, importing art and the helper scripts.

The reference pages cover [using the shop from an agent over MCP](mcp.md), every [command](cli.md), [refusal code](refusals.md), [environment variable](environment.md) and [`botty.json` key](catalog.md), and [troubleshooting](troubleshooting.md). [Development](development.md) covers building from source, the checks and regenerating evidence.
