# Changelog

## 0.1.0 (2026-12-07)

With the first release you can assemble game cars from versioned GLB parts, inspect them for fit across every combination your catalog allows, release only the cars whose required inspections passed, and trace each released car back to its signed source files. Coding agents can do all of it over MCP.

### Build cars from parts

- Describe a catalog of revisioned GLB parts at named positions in `botty.json`, with trims (the variants a player orders) as bills of materials, nested assemblies, finishes and mount frames. `init` installs a starter catalog and kit.
- Compose a car with `check` or `propose`. Preflight checks report every violation at once, and each composed GLB must pass the Khronos glTF Validator. Pin a new part revision's source files with `add-part`.

### Inspect fit

- Record what an inspector saw as signed observations, with attachments, dependencies and methods, and the accept or reject decisions that cite them. `why`, `coverage` and `trace` show which decisions would lose their support if an observation were withdrawn.
- Measure wheel clearance against a fit plan's limits with `inspect-fit`. Check every car a catalog can build through steering lock and suspension travel with `fit-map`, which can also write exclusion rules.

### Change and release a car

- Change a car by opening a change request that lists the alternatives and records how each was settled, carrying one out as a change order against a baseline while keeping the positions you name, and comparing the result with its baseline using `compare`.
- Release a candidate with `publish`. It refuses unless every requirement in the policy has an accepted decision that still stands and cites evidence that still stands. Released cars (editions) are immutable, and `stage` re-exports their exact bytes.

### Handle failed inspections and supplier parts

- Hold a candidate on a failed measurement with `open-ncr`, recheck it with `reinspect`, list what is held with `holds`, and let a limited preview build ship under a `concession`.
- Approve a supplier part with `first-article`, offer approved `substitutes`, and replace a revision with `supersede` and `successor`.

### Trace what shipped

- Find every released car that uses a part, at any assembly level, with `where-used`. Limit a change to certain packs, platforms and build ranges with effectivity schedules, and record, signed, what packaged builds and saved cars actually loaded.
- Follow a suspect observation or part with `impact`, `trace-forward` and `trace-back`. Sign an in-toto statement with SLSA provenance with `attest`, and walk a saved car, edition or GLB back to its source files and every signer with `provenance`.

### Keep a signed record

- Every write is signed with an Ed25519 key that `botty.json` trusts and appended to a hash-chained transaction log in SQLite. Roles govern decisions, policy and signer changes.
- Check every record and signature with `verify`, pin the first signer (`--trust`) and a known head (`--head`), and replay or rebuild a release. Ask a query `--as-of` an edition, transaction or time.

### Work with coding agents

- Run `botty-shop mcp` to serve every command except `key` as an MCP tool on stdio, with the same checks as the CLI and stable refusal codes in `structuredContent`.
- Give an agent `skills/botty-shop/SKILL.md`, which covers setup, the steps from first check to release, record handles and refusal codes.

### Check the verification

- Read the receipts in `evidence/verification/`: Verus, run through Sail, proves the release rule's code in `botty-release`; Dive checks its TLA+ models and validates recorded runs; Kani checks the fit map's counts and the date parser. The [verification chapter](https://jeffreykent.dev/docs/botty-shop/verification.html) has the details.

### Install

- Download a release archive for `x86_64-unknown-linux-gnu` or `aarch64-unknown-linux-gnu`, with its `.sha256` file, license notices and the skill, or install with `cargo install botty-shop --locked` or `cargo binstall botty-shop`.

Requires Node.js 22.12 or later at runtime and Rust 1.89 or later to build. macOS builds from source and is not tested in CI; Windows is not supported yet.
