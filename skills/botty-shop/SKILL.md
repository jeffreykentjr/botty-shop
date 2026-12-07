---
name: botty-shop
description: Use when a project has a botty.json or the user asks to assemble, check, inspect, release or trace modular game cars (GLB parts, trims, candidates, editions) with Botty Shop. Covers the botty-shop CLI and its stdio MCP tools, signing keys, record handles and refusal codes.
---

# Botty Shop

Botty Shop assembles game cars from revisioned GLB parts listed in a project's `botty.json` and releases a car only when live evidence covers every requirement in the project's policy. Every review goes into a signed, append-only ledger under `.botty-shop/`, and a release is an immutable edition. The CLI and the MCP tools act on the same ledger under the same release check. MCP tools are the CLI commands except `key` and `mcp`, and take the CLI's argument names with underscores (`to`, `as_of`, `at_release`).

## Setup

1. Install `botty-shop` from a Linux x86_64 or aarch64 release archive, `cargo binstall botty-shop`, or `cargo install botty-shop --locked` (the way on macOS; needs Rust 1.89+). Commands that compose or measure a car need Node.js 22.12 or later on `PATH`.
2. Create a key and sign as it: `botty-shop key new maker`, then `export BOTTY_SHOP_SIGNER=maker`. Keys live in `BOTTY_SHOP_KEYS`, by default `~/.config/botty-shop/keys`, never inside the project.
3. Make a project: `botty-shop --project DIR init` installs the starter catalog, kit and policy and pins the signer as release manager.
4. Add other signers: `botty-shop key new inspector`, then `botty-shop --project DIR trust inspector --role inspector`.
5. For MCP, run `botty-shop --project /abs/path mcp` on stdio with `BOTTY_SHOP_SIGNER` in its environment:

```json
{"mcpServers": {"botty-shop": {"command": "botty-shop", "args": ["--project", "/abs/path", "mcp"], "env": {"BOTTY_SHOP_SIGNER": "maker"}}}}
```

## Workflow

1. **Inspect** a supplier file: `inspect FILE` lists its node and material names and input hashes. `policy` shows what a release requires; `schema` shows the catalog fields.
2. **Check** a trim and its choices: `check rally --set Front=nose.sport@2` builds a throwaway GLB and reports preflight violations.
3. **Propose** the change order: `propose rally --name rally-v2 --intent "..." --baseline rally-v1 --preserve Body --set Front=nose.sport@2`.
4. **Compare** it with its baseline: `compare rally-v1 rally-v2`.
5. **Stage** the exact GLB and load it in the target engine: `stage rally-v2 --to rally.glb` (a path inside the project).
6. **Evidence**: record what was observed, as the observer, with a label to cite: `evidence rally-v2 WheelFL.fit inspector "Front tire clears the arch" --label fit --attachment drive.json`. In the text, name the tool you used, how you measured and what you found.
7. **Decide** each required scope, citing evidence: `decide rally-v2 WheelFL.fit maker accept "Clearance accepted" --support fit`. `--supersedes current` replaces the standing decision.
8. **Publish** when the policy and the maker's request are satisfied: `publish rally-v2` (the edition name defaults to the candidate's). A gap refuses with `release-blocked`.
9. **Show and why**: `show rally-v2`, `history rally-v2`, `why rally-v2 WheelFL.fit` and `where-used nose.sport@2` read what is recorded. `history`, `why`, `coverage`, `where-used`, `holds`, `impact` and `trace-back` take `--as-of` (`as_of`): an edition, `tx:N` or a UTC date or time; `why --at-release` explains an edition under the policy its release froze.

## Command map

| Group | Command | Use |
| --- | --- | --- |
| Setup | `key` | Create, show or sign with keys (`key new`, `key show`, `key sign`); CLI only |
| | `init` | Install the starter catalog, kit and policy |
| | `trust` / `untrust` | Pin or remove a signer's public key and roles in `botty.json` |
| | `policy` | Show the release policy, or edit it |
| | `add-part` | Add a part revision to `botty.json` and pin its source files |
| | `schema` | Machine-readable catalog and operation schemas |
| Compose and review | `inspect` | Node and material names and input hashes of a GLB or glTF file |
| | `check` | Check a trim and its choices; build a throwaway GLB |
| | `propose` | Store a candidate GLB with its bill of materials |
| | `compare` | Changed parts between two candidates and the observations they affect |
| | `stage` | Write an edition's released export or a candidate's inspection copy |
| | `evidence` | Record an attributed observation |
| | `decide` | Accept or reject a requirement, citing observations |
| | `withdraw` | Withdraw an observation or decision with a reason |
| | `publish` | Release a candidate as a named edition |
| Read | `list` | Candidates, editions, fit reports, NCRs or requests |
| | `show` | Summarize an edition, candidate, record or fit report |
| | `history` | A candidate's numbered review log, or an edition's with its release record |
| | `why` | Live evidence behind one requirement and what a withdrawal would flip |
| | `coverage` | Decisions and live evidence for each current requirement |
| | `trace` | How one requirement's review reached its state |
| | `log` | Logged transactions with their hashes |
| Fit and quality | `fit-map` | Wheel clearance for every car the catalog can build |
| | `inspect-fit` | Measure a candidate against a chassis plan and keep the fit report |
| | `open-ncr` | Open a nonconformance that holds a candidate |
| | `reinspect` | Close a nonconformance once a repaired candidate passes |
| | `holds` | Unresolved holds on a candidate and its baselines |
| | `concession` | Let a held candidate ship in a limited range of preview builds |
| | `first-article` | Approve a supplier part for first use at one position |
| | `substitutes` | Supplier substitutions supported at a position |
| | `supersede` / `successor` | Name or look up a revision's successor |
| Requests | `request` | Record an artist brief and its alternatives |
| | `resolve-request` | Record the disposition of one alternative |
| | `show-request` | A request, each alternative's candidate and decision |
| | `handoff` | The maker's request decisions for a family, trim or stage target |
| Delivery | `schedule` / `orders` | Schedule selection changes over a build range; list those in force |
| | `queue-package` / `package-queue` | Queue a candidate for a pack, platform and build; list stale packages |
| | `register-load` / `loads` | Record a signed package load; inspect loads |
| | `service` / `garage-history` | Record a saved car's install; show its sequence |
| Traceability | `where-used` | Editions and candidates in review that carry a part, at every level |
| | `impact` | A part revision through candidates, editions, loads and saved cars |
| | `trace-forward` / `trace-back` | From an observation forward, or from a saved car back |
| | `provenance` | A saved car, edition or GLB back to its source files with each signer |
| Integrity | `verify` | Check the hash chain, signatures and records; replay an edition's release |
| | `attest` | Sign an in-toto statement with SLSA provenance for an edition |
| Server | `mcp` | Serve these commands as MCP tools on stdio |

`botty-shop COMMAND --help` gives each command's arguments.

## Handles

Refer to records by handle instead of digest:

- An edition or candidate name (`rally-v2`, `oversize-trial`) or a hex prefix of six or more characters.
- `CANDIDATE/LABEL` or `CANDIDATE/N` for a review record (`rally-v2/fit`, `rally-v2/3`). Inside `evidence` and `decide`, a bare label resolves within the candidate.
- `CANDIDATE:SCOPE` for the decision standing on a requirement (`rally-v2:WheelFL.fit`).
- `REQUEST:ALTERNATIVE` for the one candidate proposed for a request alternative (`winter:rally`).

`list candidates --status rejected` (or `unreleased`, `released`) finds candidates by state.

## Signing

- Every write is signed with an Ed25519 key that `botty.json` trusts. A command that records an author or observer (`evidence`, `decide`, `withdraw`) signs as that name, so it must be a key you hold and a trusted signer. Other writes sign as `--signer` or `BOTTY_SHOP_SIGNER`.
- A decision's signer must hold the requirement's `approver_role`. Only a `release-manager` may change signers or the policy, through `trust`, `untrust` or `policy`.
- A hand edit to signers or policy in `botty.json` is refused at the next write with `catalog-drift`; restore the file or use those commands.
- `verify` checks every signature and record; `verify EDITION --rebuild` recomposes the edition and requires the released bytes. `--trust KEY` and `--head HASH` pin the first signer and a known head.

## Output and failures

The CLI prints tables; `--json` prints the same data. In MCP, results are in `structuredContent`, always an object; tables arrive as `{"rows": [...]}`. Every tool takes `fields` (keys or dotted paths) and `status` to trim a result. A failure sets `isError` and carries `{code, message, ...details}`, the same object `--json` prints.

## Refusal codes

- Project and environment: `no-catalog` (no `botty.json`; run `init` or fix `--project`), `project-not-found`, `node-not-found` and `node-too-old` (install Node.js 22.12+), `missing-object` (a stored GLB under `.botty-shop/objects` is missing; run the `propose` that made it again, or restore the directory), `lfs-pointer` (a part file is an unfetched Git LFS pointer; run `git lfs pull`), `path-outside-project`, `keys-inside-project`.
- Arguments and handles: `unknown-handle` (suggests close names), `ambiguous-handle` (pass a longer prefix or the name), `unknown-field`, `unsupported-filter`, `conflicting-options`, `invalid-reference`, `unknown-transaction`, `unknown-scope`, `unknown-input`, `unknown-edition`, `unknown-glb`, `unknown-signer`, `invalid-name`, `name-taken`, `nothing-to-name`, `unnamed-edition`, `predates-log` (pick a later point than the import transaction).
- Catalog: `preflight` (lists every violation with a code, path and detail; fix them together), `catalog-changed` (`botty.json` changed while composing; run again), `part-redefined`, `pin-mismatch`, `cyclic-supersession`, `invalid-policy-edit`.
- Signing: `unsigned-write`, `unknown-key`, `untrusted-signer`, `signer-mismatch`, `lacks-authority`, `catalog-drift`, `last-release-manager`, `no-signers`, `invalid-public-key`, `key-exists`, `invalid-signature`, `unsigned-load` (`register-load` needs `load.dsse.json`).
- Review and release: `release-blocked` (names blocking decisions and missing requirements), `acceptance-lacks-evidence`, `stale-supersedes` (pass `supersedes current`), `already-withdrawn`, `withdrawn-support`, `invalid-support`, `not-withdrawable`, `not-in-review`, `not-released`, `edition-immutable`, `immutable-conflict`, `already-attested`, `open-nonconformance`, `new-measurement-required`.
- Delivery: `effectivity-conflict`, `conflicting-order`, `save-changed`.
- Integrity: `unlogged-record`, `digest-mismatch`, `malformed-record` (a record changed outside the shop), `verification-failed`.
- Anything else reports `error`.

## Project in git

Commit `botty.json`, `parts/`, `.botty-shop/ledger.sqlite` and `.botty-shop/attachments/`. Don't commit derived GLBs under `.botty-shop/objects/`, `.botty-shop/exports/` or staged copies. In a clone without them, `stage`, `publish` and `inspect-fit` refuse with `missing-object`; run the same `propose` again to recompose the identical GLB, then `verify EDITION --rebuild` confirms the released bytes. Fetch Git LFS objects before composing. [Issue #1](https://github.com/jeffreykentjr/botty-shop/issues/1) tracks the full guide to keeping a project in git with Git LFS.

## Version

This skill describes botty-shop 0.1.0; check `botty-shop --version`.
