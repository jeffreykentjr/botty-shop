# What Botty Shop is

Botty Shop is a small product lifecycle management (PLM) and quality management (QMS) system for game cars. A car is a bill of materials (BOM) of revisioned parts fitted at named positions on a chassis. Changes arrive as change orders, each change produces a release candidate with an exact binary glTF file (GLB), and a candidate becomes a named edition only when live inspection evidence covers every requirement in the project's release policy. The edition freezes the BOM, the file digest and the decisions that allowed it, so you can always answer what shipped and why.

![Rally v2, Panel Van and Paddock Sprint in the garage](figures/garage.webp)

The problem is the same one a hardware team has. A supplier revises a part. You need to know which released cars use the old revision, whether the new one fits, who checked it and with what evidence, and what the reviewers believed at release time if that evidence is later withdrawn. A game engine will happily load a well-formed GLB whose oversized tires cut 70 mm into the wheel arches, so file validity is not enough. Botty Shop records the inspection that catches it and refuses to release the car until a passing inspection exists.

Everything runs locally. The source is at [github.com/jeffreykentjr/botty-shop](https://github.com/jeffreykentjr/botty-shop). One Rust executable, `botty-shop`, holds the catalog resolver, the release checks and a SQLite ledger. A bundled Node worker composes the GLB. The same operations are available as a command-line tool and as an MCP server for agents. The CLI prints tables and short summaries, `--json` prints the same results as JSON, and MCP tools return them as structured content.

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

[Core model](model.md) defines the records. The guides follow a change from [change control](change.md) through [inspection](inspection.md), [release gating](release.md) and [nonconformance](nonconformance.md). [As-built traceability](traceability.md) follows a release into packaged builds and saved cars, and [Provenance](provenance.md) walks a saved car or GLB back to its source files, attests releases and rebuilds them. [Verification](verification.md) checks the release rule three ways: Dive on the TLA+ design, Verus through Sail on the release code, and Dive on recorded runs. [Authoring and tools](authoring.md) covers writing the catalog, importing art and the helper scripts.

The reference pages cover [using the shop from an agent over MCP](mcp.md), every [command](cli.md), [refusal code](refusals.md), [environment variable](environment.md) and [`botty.json` key](catalog.md), and [troubleshooting](troubleshooting.md). [Development](development.md) covers building from source, the checks and regenerating evidence.
