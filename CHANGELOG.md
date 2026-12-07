# Changelog

## 0.1.0 (2026-12-07)

The first public release.

Requires Node.js 22.12 or later at runtime: commands that compose or measure a car run an embedded glTF worker under `node`. Release archives are for Linux x86_64 and aarch64; on macOS, install with `cargo install botty-shop --locked`; macOS is not tested in CI. Windows is not supported yet. Building from source needs Rust 1.89 or later.

### Parts and assemblies

- A `botty.json` catalog of revisioned GLB parts at named positions, with trims as variant BOMs, nested assemblies, finishes and mount frames. `init` installs a starter catalog and kit.
- `check` and `propose` compose a car with preflight checks that report every violation at once; each GLB passes the Khronos glTF Validator. `add-part` pins a new revision's source files.

### Change and release

- Change orders against a baseline with preserved positions, `compare` between candidates, and requests with alternatives and dispositions.
- `publish` releases a candidate only when every requirement in the policy has a live accepted decision citing live evidence; editions are immutable and `stage` re-exports their exact bytes.

### Inspection and fit map

- Attributed observations with attachments, dependencies and methods; decisions that cite them; withdrawals and what each would flip (`why`, `coverage`, `trace`).
- `inspect-fit` measures wheel clearance against a chassis plan. `fit-map` checks every car a catalog can build through steering lock and suspension travel, and can write exclusion rules.

### Nonconformance

- `open-ncr`, `reinspect`, `holds` and `concession` for limited preview builds; `first-article` approval and `substitutes` for supplier parts; `supersede` and `successor`.

### Traceability and provenance

- `where-used` at every assembly level, effectivity schedules over build ranges, signed package loads and saved-car service histories, `impact`, `trace-forward` and `trace-back`.
- `attest` signs an in-toto statement with SLSA provenance; `provenance` walks a saved car, edition or GLB back to its source files with every signer.

### Signed ledger

- An append-only SQLite ledger with a hash-chained transaction log. Every write is signed with an Ed25519 key that `botty.json` trusts; roles govern decisions, policy and signer changes.
- `verify` checks every record and signature, pins the first signer (`--trust`) and a known head (`--head`), and replays or rebuilds a release. Queries answer `--as-of` an edition, transaction or time.

### Agents and MCP

- `botty-shop mcp` serves the CLI's commands, all but `key`, as MCP tools on stdio, with the same checks as the CLI and stable refusal codes in `structuredContent`.
- `skills/botty-shop/SKILL.md` is an agent skill covering setup, the workflow, handles and refusal codes.

### Verification

- Verus, run through Sail, proves the release rule's code in `botty-release`; Dive checks its TLA+ models and validates recorded runs; Kani checks the fit map's counts and the date parser. Receipts are in `evidence/verification/`.

### Distribution

- Release archives for `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` with `.sha256` files, license notices and the skill.
- `cargo install botty-shop --locked` and `cargo binstall botty-shop`.
