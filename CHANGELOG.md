# Changelog

## 0.1.1 (2026-12-08)

- `check` and `propose` take `--set-all PART_REVISION`, which fits one revision at every position of its kind, nested ones included: `--set-all tire.oversize@1` replaces four `--set WheelXX__Tire=…` flags. A `--set` for one position still wins, and a revision that no position takes is refused (`set-all-unmatched`). Over MCP the field is `set_all`. ([Change control](https://jeffreykent.dev/docs/botty-shop/change.html))

## 0.1.0 (2026-12-07)

The first release. Botty Shop assembles game cars from versioned GLB part files and releases a car only after the checks you require have passed. A coding agent can do every step over MCP.

A *trim* is a variant of a car the game offers, such as a rally body on the stock chassis. A *candidate* is a proposed build: a list of parts and the GLB composed from them. An *edition* is a released candidate, and it never changes.

- List parts and trims in `botty.json`, where each part is a revisioned GLB at a named position such as `WheelFL`. `init` writes a starter catalog and parts. `check` and `propose` build a candidate, report every problem at once and validate the GLB.
- Check wheel clearance with `inspect-fit`. `fit-map` checks every combination of parts through steering and suspension travel.
- Record signed observations of a candidate, made by you, a teammate, a script or an agent. Accept or reject it with a decision that cites them. ([Inspection](https://jeffreykent.dev/docs/botty-shop/inspection.html))
- Change a car with `propose`, which starts from an existing candidate and changes only the positions you name. `compare` shows what differs between two candidates. ([Change control](https://jeffreykent.dev/docs/botty-shop/change.html))
- Release a candidate as an edition with `publish`. It refuses unless every check your policy requires has an accepted decision that still stands.
- Hold a candidate after a failed measurement with `open-ncr`, and let a limited preview build ship anyway with `concession`. ([Nonconformance](https://jeffreykent.dev/docs/botty-shop/nonconformance.html))
- Find every edition that uses a part with `where-used`. `provenance` traces a saved car or GLB back to its source files and signers. ([Traceability](https://jeffreykent.dev/docs/botty-shop/traceability.html))
- Every change is signed and logged, so the history can be audited; `verify` checks that nobody altered it. Queries take `--as-of` to show the records at an earlier edition, transaction or time. Machine-checked proofs cover the release rule. ([Verification](https://jeffreykent.dev/docs/botty-shop/verification.html))
- `botty-shop mcp` serves the commands to an agent, and `skills/botty-shop/SKILL.md` teaches it the workflow. ([MCP](https://jeffreykent.dev/docs/botty-shop/mcp.html))

Requires Node.js 22.12 or later. Archives cover Linux on x86_64 and aarch64; on macOS, run `cargo install botty-shop --locked` with Rust 1.89 or later. macOS is untested in CI; Windows is not supported yet.
