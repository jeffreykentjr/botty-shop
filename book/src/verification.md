# Verification

The release gate must never pass a candidate without live evidence for every required inspection. Botty Shop verifies it with [TLA+](https://lamport.azurewebsites.net/tla/tla.html) **models** paired with weakened copies that must fail, a **replay** of each counterexample against the CLI, **Kani** bounded proofs of the Rust policy code and a **Verus** proof for chains of any length. At runtime, typed preflight rejects a bad selection before anything is composed, and SQLite triggers keep the ledger append-only, as the support proofs assume.

One script runs every formal check and refreshes `evidence/`:

```sh
python3 tools/verify.py
```

```text
TLA+ Release: holds, 580 distinct states, depth 11
TLA+ Release weakened: refuted, 9 distinct states, depth 3, counterexample Propose -> Publish
TLA+ EditionRace: holds, 64 distinct states, depth 7
TLA+ EditionRace weakened: refuted, 26 distinct states, depth 4, counterexample Claim -> Withdraw -> Commit
Kani policy::proofs::closure_matches_fixpoint: bounded_success, 527 checks
Kani policy::proofs::publishable_matches_model: bounded_success, 1164 checks
Kani policy::proofs::withdrawal_is_monotone: bounded_success, 2154 checks
Kani mutant 'support requires every cited observation live': publishable_matches_model finds a counterexample
Kani mutant 'withdrawal does not reach derived observations': closure_matches_fixpoint finds a counterexample
Kani mutant 'requirement coverage ignores withdrawal': withdrawal_is_monotone finds a counterexample
Verus proofs/verus/support.rs: 8 verified, 0 errors
```

All three tools run through [Sail](https://github.com/Chelis-Lang/sail), a verification driver from the [Chelis](https://github.com/Chelis-Lang) project; TLA+ uses its [Dive](https://github.com/Chelis-Lang/dive) temporal worker. [Building and contributing](contributing.md) covers installation.

## The release model

`models/Release.tla` models one candidate, one edition, one inspection that policy can require, and two observations. Its actions are `Propose`, `Inspect`, `Decide`, `Withdraw`, `Reopen`, `Policy` and `Publish`.

The gate `Allowed` mirrors [Release gating](release.md):

```tla
Live == (cited \ withdrawn) # {}
Allowed == /\ ruling # "reject" /\ (cited = {} \/ Live)
           /\ (~required \/ (ruling = "accept" /\ Live))
Publish == /\ proposed /\ frozen.decision = "empty" /\ (Weak \/ Allowed)
           /\ frozen' = [policy |-> required, decision |-> ruling, claimed |-> (cited # {}), evidence |-> Live]
           /\ UNCHANGED <<proposed,observed,withdrawn,ruling,cited,required>>
```

`Publish` freezes what it saw, and `Safe` must hold of that record forever after:

```tla
Safe == IF frozen.decision = "empty" THEN TRUE ELSE
        /\ frozen.decision # "reject"
        /\ (~frozen.claimed \/ frozen.evidence)
        /\ (~frozen.policy \/ (frozen.decision = "accept" /\ frozen.evidence))
```

With `Weak = FALSE`, `Safe` holds on all 580 distinct states (4,160 generated, depth 11). With `Weak = TRUE`, `Publish` ignores `Allowed` and fails in two steps:

| Step | Action | State after |
| --- | --- | --- |
| 0 | initial | inspection required, no decision, nothing observed |
| 1 | `Propose` | candidate exists |
| 2 | `Publish` | record frozen with `decision = "open"` and `policy = TRUE`: `Safe` fails |

### Replaying the counterexample

`weakened_model_counterexample_is_refused` in `tests/release_guard.rs` reads the trace from `evidence/weakened-model.json` and drives the CLI one action at a time:

| Model action | CLI call |
| --- | --- |
| `Propose` | `propose street` |
| `Inspect` | `evidence CANDIDATE car.engine …` for each new observation |
| `Decide` | `decide … --support OBS …`, superseding the previous decision |
| `Withdraw` | `withdraw CANDIDATE OBS …` |
| `Reopen` | `withdraw` the current decision |
| `Policy` | set `policy.required` to `["car.engine"]` or `[]` in `botty.json` |
| `Publish` | `publish`, which must succeed exactly when `Allowed` holds in the state before it |

Here that is two commands on a project requiring `car.engine`:

```sh
c=$(botty-shop propose street | jq -r .candidate)   # ac97d9a3…
botty-shop publish $c street-v1
```

```text
Error: Release blocked. Open inspection decisions []. Required inspections ["car.engine"]
```

```sh
cargo test --locked --test release_guard
```

```text
test missing_required_inspection_refutes_publication ... ok
test weakened_model_counterexample_is_refused ... ok
test why_reports_live_support_and_what_a_withdrawal_flips ... ok
test preflight_reports_every_violation_with_codes ... ok
test every_required_inspection_bites ... ok
```

`every_required_inspection_bites` checks each required inspection in isolation: with every other inspection covered, a project that never records it and one that withdraws it must both refuse `publish`, naming only that inspection. A fully covered control publishes.

## The race model

`models/EditionRace.tla` models two writers publishing to one edition name. Each can `Claim` while the accepted inspection is live, the build window open and the concession in force; any of the three can lapse before `Commit`, the transactional publish:

```tla
Commit == /\ winner = "empty" /\ (Weak \/ live) /\ preview /\ waiver
          /\ \E w \in waiting : winner' = w
          /\ supported' = live /\ authorized' = (preview /\ waiver)
          /\ UNCHANGED <<waiting,live,preview,waiver>>
Safe == winner = "empty" \/ (winner \in Writers /\ supported /\ authorized)
```

The guarded model holds on 64 distinct states (169 generated, depth 7). The weakened model drops the `live` check at commit and fails on `Claim -> Withdraw -> Commit`.

`tests/publication_race.py` replays that trace from `evidence/weakened-race.json`: `coverage`, then `withdraw`, then `publish`, which refuses because it evaluates evidence at run time. It then races a CLI writer against an MCP writer and checks that exactly one binds the name.

```sh
python3 tests/publication_race.py
```

```text
The weakened race counterexample is refused on replay. CLI and MCP publication races preserve one winner.
```

## Kani on the production functions

The support and release rules are plain functions in `src/policy.rs` (`withdrawn`, which follows withdrawals through derived observations, `supported`, `standing`, `requirement_covered`, `gate`) behind `publish`, `coverage`, `why` and `history`. The proof crate in `proofs/` compiles that file with `#[path = "../../src/policy.rs"]`, so Kani checks the shipped code.

The harnesses cover every append-ordered review chain of up to five records, with three decisions citing two, one and zero observations.

- **`closure_matches_fixpoint`**: the one-pass withdrawal closure, and the hypothetical closure `why` uses, equal a naive least fixpoint.
- **`withdrawal_is_monotone`**: a withdrawal never revives a record, restores support, creates an acceptance or opens a closed gate, and a hypothetical withdrawal equals a real one. An open gate means every standing decision is accepted or waived and every required, unwaived inspection has an acceptance citing live, applicable evidence.
- **`publishable_matches_model`**: `policy::gate` agrees with `Allowed`, transcribed from the TLA+, on every reachable model state mapped onto a five-record chain:

```rust
fn allowed(ruling: u8, cited: u8, withdrawn: u8, required: bool) -> bool {
    let live = cited & !withdrawn != 0;
    ruling != 2 && (cited == 0 || live) && (!required || (ruling == 1 && live))
}
```

That harness covers the model's abstraction: one requirement, every citation applicable, no concessions or holds. `withdrawal_is_monotone` covers applicability and concession waivers, and `tests/quality.py` and `tests/workflow.py` test the applicability rules (roles, camera, lighting, fit plan, source chain) end to end.

`verify.py kani` then applies one plausible bug at a time to a copy of `policy.rs` and requires the named harness to catch it:

| Mutant | Harness that catches it |
| --- | --- |
| Support requires every cited observation live, instead of any one | `publishable_matches_model` |
| Withdrawal does not reach derived observations | `closure_matches_fixpoint` |
| Requirement coverage ignores withdrawal | `withdrawal_is_monotone` |

## Verus for chains of any length

`proofs/verus/support.rs` restates the support rules in Verus, with the withdrawn set as a fixpoint, and proves two theorems for chains of any length:

```rust
/// Whatever is appended later (a withdrawal, a new observation, a superseding
/// decision), a decision whose cited records all existed already is supported
/// afterwards only if it was supported before.
pub proof fn withdrawal_never_restores_support(s: Seq<Event>, t: Seq<Event>, cited: ISet<nat>)
    requires
        forall|c: nat| cited.contains(c) ==> present(s, c),
        supported(s + t, cited),
    ensures
        supported(s, cited),
```

The second, `frozen_release_unaffected_by_appends`, proves that evidence live now is a subset of the evidence recorded at release. Kani ties the Rust closure to the fixpoint for chains of up to five records; Verus proves the fixpoint's properties at every length. `python3 tools/verify.py verus` prints `8 verified, 0 errors`.

## Typed preflight

`check` and `propose` validate the catalog and selection before composing a GLB. Each violation is a `PreflightError` in `src/preflight.rs` with a stable code, path and detail, and one run reports them all:

```sh
botty-shop check rally --set Front=wheel.fl@1 --set WheelRR=missing@1 \
  --mount WheelFL=0,NaN,0 --finish chrome
```

```text
{
  "violations": [
    { "code": "unknown-part",   "path": "WheelRR",         "detail": "Unknown part missing@1" },
    { "code": "kind-mismatch",  "path": "Front",           "detail": "Front requires front, received wheel (wheel.fl@1)" },
    { "code": "non-finite",     "path": "WheelFL",         "detail": "Expected three finite chassis coordinates" },
    { "code": "unknown-finish", "path": "finishes.chrome", "detail": "Unknown finish chrome" }
  ]
}
Error: Preflight found 4 violations
  [unknown-part] WheelRR: Unknown part missing@1
  [kind-mismatch] Front: Front requires front, received wheel (wheel.fl@1)
  [non-finite] WheelFL: Expected three finite chassis coordinates
  [unknown-finish] finishes.chrome: Unknown finish chrome
```

The CLI prints the report as JSON on stdout and as lines on stderr and exits 1; MCP returns the same report as `structuredContent` with `isError: true`. Tests assert on codes.

| Area | Codes |
| --- | --- |
| Catalog | `invalid-catalog`, `unsupported-schema`, `schema-feature`, `no-mounts`, `invalid-identifier`, `empty-rule` |
| Selection | `malformed-argument`, `unknown-trim`, `unknown-finish`, `unknown-mount`, `unknown-part`, `unknown-request`, `missing-selection`, `undeclared-occurrence`, `kind-mismatch`, `missing-required` |
| Assemblies and geometry | `invalid-assembly`, `cycle`, `reserved-separator`, `invalid-rotation`, `non-finite` |
| Sources and revisions | `stale-pin`, `revision-rebind`, `source-rebind` |
| Change orders | `preserve-without-baseline`, `preserved-changed`, `request-baseline` |

## Append-only ledger

Records live in one SQLite table, `records(collection, key, value)`, in `.botty-shop/ledger.sqlite`. Six triggers in `src/ledger.rs` make it append-only for any SQL client: three refuse updates, deletes and replaces outside `heads`; three govern each candidate's review head, the one movable pointer, which must start at the candidate's first event, can only advance to a child of the current head and can never be deleted or renamed.

Rewriting the [release example](release.md) ledger with Python's `sqlite3`:

```text
UPDATE records SET value=CAST('41698cfe…' AS BLOB) WHERE collection='heads'
  -> append-only ledger: a review head only moves forward
DELETE FROM records WHERE collection='events'
  -> append-only ledger: records cannot be deleted
UPDATE records SET value=CAST('{}' AS BLOB) WHERE collection='releases'
  -> append-only ledger: records cannot be updated
DELETE FROM records WHERE collection='heads'
  -> append-only ledger: records cannot be deleted
INSERT OR REPLACE INTO records SELECT * FROM records WHERE collection='events' LIMIT 1
  -> append-only ledger: records cannot be replaced
```

Moving a head back past a withdrawal would hide it from the next `publish`. Records are content-addressed, so even with the triggers dropped, readers catch edits. After dropping the update trigger and blanking the dispositions in `rally-v1`:

```sh
botty-shop history rally-v1
botty-shop where-used nose.stock@1
```

```text
Error: Release record digest mismatch
Error: Release record digest mismatch
```

`ledger::raw_sql_cannot_rewrite_or_remove_records` covers each trigger; `tests/workflow.py` repeats both cases on a full project.

## Result files

Each formal run writes JSON to `evidence/` with the verdict, counts, runner and tool versions and input digests, and no machine-local paths.

| File | Contents |
| --- | --- |
| `release-model.json` | `Release.tla` guarded: holds, 580 distinct states |
| `weakened-model.json` | `Release.tla` weakened: refuted, with the `Propose -> Publish` trace |
| `publication-race.json` | `EditionRace.tla` guarded: holds, 64 distinct states |
| `weakened-race.json` | `EditionRace.tla` weakened: refuted, with the `Claim -> Withdraw -> Commit` trace |
| `kani.json` | the three harnesses, runner, Kani and CBMC versions, property counts, and the mutant each harness caught |
| `verus.json` | eight verified functions, solver version and the SHA-256 of `proofs/verus/support.rs` |

The replay tests read their traces from these files.
