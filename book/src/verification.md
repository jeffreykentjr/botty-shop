# Verification

The release gate must never pass a candidate without live evidence for every required inspection. Botty Shop states that rule as a [TLA+](https://lamport.azurewebsites.net/tla/tla.html) model, `models/Release.tla`, and holds the service to it three ways:

- **Verus proves the shipped rules.** The crate `crates/release` holds the withdrawal closure and the release gate, which the service calls for `publish`, `coverage`, `why`, `history` and `verify`, and one transition per model action. Sail runs the proofs, and a build without the publish guard fails them.
- **Dive validates every recorded run.** Every six-event schedule through the proved transitions, and every review chain the [demo](demo.md) records in its ledger, is checked as a behavior of the model.
- **The service refuses the model's counterexample.** With the guard weakened, the model fails on `Propose -> Publish`. A test replays that trace against the CLI, which refuses to publish.

Kani checks the id resolution between the ledger and the proved functions. At runtime, typed preflight rejects a bad selection before anything is composed, and SQLite triggers keep the ledger append-only, as the proofs assume. A hash-chained transaction log records what each write changed, so `verify` names any record edited behind the triggers and replays each release from its record.

One script runs every formal check and refreshes `evidence/`:

```sh
python3 tools/verify.py
```

```text
Verus crates/release: 63 verified, 0 errors, 63 SMT checks solved fresh
Verus crates/release --features weak: 62 verified, 1 error, botty_release::review::Review::publish fails:
  ensures out.0.view().safe()
  ensures out.1 == (self.view().proposed && self.view().frozen.decision == Disposition::Empty && self.view().allowed())
TLA+ Release: holds, 580 distinct states, depth 11
TLA+ Release weakened: refuted, 9 distinct states, depth 3, counterexample Propose -> Publish
TLA+ EditionRace: holds, 64 distinct states, depth 7
TLA+ EditionRace weakened: refuted, 26 distinct states, depth 4, counterexample Claim -> Withdraw -> Commit
Explore guarded: 17954 traces of 6 events through 250 distinct states, 17954 valid
Explore weak: 25012 traces of 6 events through 551 distinct states, 17954 valid, 7058 rejected at Publish; all 25012 valid with Weak = TRUE
Explore propose -> publish: refused by the proved build; the weak build repeats the TLC counterexample, rejected at Publish and valid with Weak = TRUE
Replay weakened_model_counterexample_is_refused: the CLI refuses Propose -> Publish
Trace street 9e82c51d396a WheelFL.fit: valid, Propose -> Inspect -> Decide -> Publish
Trace street 9e82c51d396a car.engine: valid, Propose -> Inspect -> Decide -> Publish
Trace rally b7f3eae20f73 WheelFL.fit: valid, Propose -> Inspect -> Decide -> Publish
Trace rally b7f3eae20f73 car.engine: valid, Propose -> Inspect -> Decide -> Publish
Trace rally 569217ffaa3b WheelFL.fit: valid, Propose -> Inspect -> Decide -> Publish
Trace rally 569217ffaa3b car.engine: valid, Propose -> Inspect -> Decide -> Publish
Trace panel-van d161e8706798 car.clearance: valid, Propose -> Inspect -> Decide
Trace panel-van 2038670df22a car.clearance: valid, Propose -> Inspect -> Decide -> Publish
Trace test car.engine: valid, Propose -> Inspect -> Inspect -> Decide -> Decide -> Publish -> Reopen -> Withdraw -> Withdraw
Trace test WheelFL.fit: valid, Policy -> Propose -> Publish
Sail could not start Kani (SAIL6304); running cargo kani.
Kani resolve::proofs::resolution_preserves_standing: bounded_success, 1038 checks
Kani resolve::proofs::resolution_preserves_withdrawal: bounded_success, 825 checks
Kani mutant 'a withdrawal does not reach observations derived from the withdrawn one': resolution_preserves_withdrawal finds a counterexample
Kani mutant 'a citation of an id outside the chain resolves to the first record': resolution_preserves_standing finds a counterexample
Kani mutant 'a supersession or withdrawal resolves to the record after the one it names': resolution_preserves_withdrawal finds a counterexample
```

Verus and TLA+ run through [Sail](https://github.com/Chelis-Lang/sail), a verification driver from the [Chelis](https://github.com/Chelis-Lang) project, and TLA+ uses its [Dive](https://github.com/Chelis-Lang/dive) temporal worker. `dive validate-trace` checks the traces, and Kani runs as stock `cargo kani` when Sail cannot start its Kani driver. [Building and contributing](contributing.md) covers installation.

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
| `Withdraw` | `withdraw OBS …` |
| `Reopen` | `withdraw` the current decision |
| `Policy` | `policy --require car.engine` or `policy --unrequire car.engine` |
| `Publish` | `publish`, which must succeed exactly when `Allowed` holds in the state before it |

Here that is three commands on a fresh project:

```sh
botty-shop policy --require car.engine --unrequire WheelFL.fit
botty-shop propose street --name street
botty-shop publish street street-v1
```

```text
required  car.engine
rule      publish needs a live accept decision on each requirement, citing a live observation that meets it
stored street (trim street)
…
Error: Release blocked
  required inspections without a live accepted decision: car.engine
```

With `--json` the refusal is `{"code": "release-blocked", "blocking": [], "missing": ["car.engine"], …}`, which is what the test asserts.

```sh
cargo test --locked --test release_guard
```

```text
test missing_required_inspection_refutes_publication ... ok
test weakened_model_counterexample_is_refused ... ok
test why_reports_live_support_and_what_a_withdrawal_flips ... ok
test trace_exports_each_recorded_action ... ok
test preflight_reports_every_violation_with_codes ... ok
test every_required_inspection_bites ... ok
```

`every_required_inspection_bites` checks each required inspection in isolation: with every other inspection covered, a project that never records it and one that withdraws it must both refuse `publish`, naming only that inspection. A fully covered control publishes.

## The proved release crate

`crates/release` is plain Rust inside `verus!` blocks: `cargo build` erases the proofs, and `sail verify` checks them.

| Module | Contents |
| --- | --- |
| `support.rs` | `withdrawn`, the withdrawal closure, which follows withdrawals through observations interpreted from a withdrawn one; `standing`, `covered` and `gate`, the release gate; and `replay`, the check `verify` runs on a release record. Each states its exact result in `ensures`. Its theorems hold for chains of any length: appending records never revives a withdrawn one or restores a decision's support, withdrawing an observation never opens a closed gate, the hypothetical withdrawal `why` uses only adds to the withdrawn set and equals appending a real one, a release replays on the review it froze whatever is appended after it, and a record that claims an acceptance its frozen review does not support never replays. |
| `model.rs` | `Release.tla` as Verus specs: the seven variables, `Init`, each action, `Allowed` and `Safe`. |
| `review.rs` | One candidate's review as the ledger keeps it, an append-ordered chain of records, with one transition per model action. `Review::view` maps a review to its model state. |

Each transition starts from a `Safe` state and is proved to happen exactly when its model action is enabled, to be that action and to keep `Safe`. The one exception is `Reopen`, which the model always enables: when no decision stands it is a stutter, and `reopen` refuses because the ledger has no decision to withdraw. `publish`:

```rust
pub fn publish(self) -> (out: (Review, bool))
    requires
        self.inv(),
        self.view().safe(),
    ensures
        out.0.inv(),
        out.0.view().safe(),
        out.1 == (self.view().proposed && self.view().frozen.decision == Disposition::Empty
            && self.view().allowed()),
        out.1 ==> model::publish(self.view(), out.0.view()),
        !out.1 ==> out.0 == self,
```

Its guard is `support::gate`, the function the service's `publish` calls. For one requirement, applicable citations and no concessions, the shape the model has, `lemma_gate_is_allowed` proves the gate open exactly when `Allowed` holds. The `weak` feature drops the guard, as `Weak = TRUE` drops it from the model, and Verus rejects the two postconditions that depend on it:

```sh
cd crates/release && sail verify --features weak
```

```text
error: postcondition not satisfied
   --> crates/release/src/review.rs:550:13
    |
550 |             out.0.view().safe(),
    |             ^^^^^^^^^^^^^^^^^^^ failed this postcondition
...
591 |         (next, true)
    |         ------------ at the end of the function body

error: postcondition not satisfied
   --> crates/release/src/review.rs:551:13
    |
551 | /             out.1 == (self.view().proposed && self.view().frozen.decision == Disposition::Empty
552 | |                 && self.view().allowed()),
    | |_________________________________________^ failed this postcondition
```

### Replaying a release

`verify EDITION` recomputes a release from its record ([Release gating](release.md#replaying-the-release)) with one proved function, `replay` in `support.rs`. It runs the gate on the review the record froze and compares the status the record stores for each decision with the status the gate gives it:

```rust
pub fn replay(
    chain: &[Record],
    decisions: &[Decision],
    requirements: &[Requirement],
    recorded: &[Option<Status>],
) -> (r: Replay)
    ensures
        r.gate.statuses@.len() == decisions@.len(),
        forall|k: int|
            0 <= k < decisions@.len() ==> #[trigger] r.gate.statuses@[k] == status(
                dead_set(chain@, None),
                decisions@[k],
            ),
        r.gate.open == is_open(dead_set(chain@, None), decisions@, requirements@),
        r.matches@.len() == decisions@.len(),
        forall|k: int|
            0 <= k < decisions@.len() ==> #[trigger] r.matches@[k] == (k < recorded@.len()
                && recorded@[k] == status(dead_set(chain@, None), decisions@[k])),
        r.replays == record_replays(chain@, decisions@, requirements@, recorded@),
```

`record_replays` says the record stores exactly the gate's status for every decision on the frozen chain and the gate opens there. Two theorems tie it to what a release record can claim:

- **`unsupported_claim_fails`**: a record that stores an acceptance for a decision whose cited observations were all withdrawn by release, or that was itself withdrawn, never replays.
- **`record_replays_after_append`**: whatever is appended after publication, the record replays on the first `s.len()` records of the longer chain exactly when it replayed on the review it froze, since the chain only grows. `release_replays` states the same for each decision's status and the gate, and adds that every record withdrawn at release stays withdrawn.

The service reads each release record into its Rust type, maps the ledger's ids to chain positions and passes `replay` the stored status of every decision on the frozen chain. A stored decision that is not on that chain fails `verify` as well. The other premises are checked at run time: every record matches the digest its transaction logged, the record's `review_order` is a prefix of the current chain, and the gate runs under the frozen policy and concessions. `tests/ledger.py` forges a record that keeps Rally v2's fit acceptance on a review where its only observation is withdrawn, and `verify` rejects it.

## Traces through the model

`botty-release`, the crate's binary, runs review events through the proved transitions and prints the run as a Dive trace over the variables of `Release.tla`. There are 16 events: `propose`, `inspect:a` and `inspect:b`, `decide` with either verdict citing any set of grounds (`decide:accept:ab`), `withdraw:a` and `withdraw:b`, `reopen`, `policy` and `publish`. An event its transition refuses stops the run:

```sh
cargo run -q -p botty-release -- run propose publish
```

```text
botty-release: `publish` cannot happen after 1 step(s)
```

`botty-release explore 6 DIR` writes a trace for every schedule of six events. `verify.py explore` checks each with `dive validate-trace models/Release.tla --config models/Release.cfg --claim behavior`, which requires the first state to satisfy `Init`, every step to satisfy `Next` and every step's label to name an action that holds on it:

| Build | Traces | Distinct states | Valid | Rejected |
| --- | --- | --- | --- | --- |
| guarded | 17,954 | 250 | 17,954 | 0 |
| `weak` | 25,012 | 551 | 17,954 | 7,058, each at its `Publish` step |

All 25,012 traces from the weak build are valid against the weakened model, and its `propose publish` run repeats the TLC counterexample state for state. Dive reads `Release.tla` itself, so these runs also check `model.rs`, the transcription Verus proves against.

### Ledger traces

`botty-shop trace` exports one requirement's review on a candidate or edition the same way. Each ledger record that changes the model state becomes one step: the proposal is `Propose`, an observation of the requirement `Inspect`, a ruling on it `Decide`, a withdrawn observation `Withdraw` and a withdrawn ruling `Reopen`. The first edition adds `Publish` after the last record it froze, with what its release record froze. A requirement the policy does not gate starts with `Policy`, and a withdrawal that also reaches an interpreted observation takes one `Withdraw` per observation. The proved `Review::state` computes every state.

From the checkout, with the [release example](release.md#withdrawal-after-release) in `garage` after both engine observations are withdrawn:

```sh
botty-shop --project garage trace rally-v1 car.engine
```

```text
STEP  ACTION    PROPOSED  OBSERVED  WITHDRAWN  RULING  CITED  REQUIRED  FROZEN
0     -         no        -         -          open    -      yes       empty
1     Propose   yes       -         -          open    -      yes       empty
2     Inspect   yes       a         -          open    -      yes       empty
3     Inspect   yes       a, b      -          open    -      yes       empty
4     Decide    yes       a, b      -          accept  a, b   yes       empty
5     Publish   yes       a, b      -          accept  a, b   yes       accept, claimed, evidence, policy
6     Withdraw  yes       a, b      a          accept  a, b   yes       accept, claimed, evidence, policy
7     Withdraw  yes       a, b      a, b       accept  a, b   yes       accept, claimed, evidence, policy
```

`--json` prints the same steps as a Dive trace, which `dive validate-trace` checks against the model:

```sh
botty-shop --project garage --json trace rally-v1 car.engine > engine.json
dive validate-trace models/Release.tla --config models/Release.cfg --trace engine.json --claim behavior
```

```text
valid: the 8-state trace validates
```

`engine.json` holds one state per step after the initial one, each naming its action:

```json
{
  "ending": { "kind": "behavior" },
  "format": "dive-trace",
  "length": 8,
  "states": [
    { "action": null, "values": { … } },
    { "action": { "name": "Propose" }, "values": { … } },
    { "action": { "name": "Inspect" }, "values": { … } },
    { "action": { "name": "Inspect" }, "values": { … } },
    { "action": { "name": "Decide" }, "values": { … } },
    { "action": { "name": "Publish" }, "values": { … } },
    { "action": { "name": "Withdraw" }, "values": { … } },
    { "action": { "name": "Withdraw" }, "values": { … } }
  ],
  "variables": ["proposed", "observed", "withdrawn", "ruling", "cited", "required", "frozen"],
  "version": 1
}
```

The frozen record keeps the acceptance and its live evidence at release, so `Safe` holds although the current review has no live evidence. `verify.py traces` runs `tools/showcase.py`, the [demo](demo.md), in a fresh directory and validates every requirement on every candidate it records: both inspections on the three Rally-project candidates, and `car.clearance` on the Panel Van's released stock tires and its rejected oversized trial. It adds the two traces `trace_exports_each_recorded_action` exports, which add a superseded rejection, a reopened decision and a withdrawal that reaches an interpreted observation. All ten are valid. The model has two observations per requirement, so `trace` refuses a requirement with a third, and it has no concessions, so a release made under one does not validate. Traces mark every cited observation applicable, so applicability (camera, lighting, independence and derived captures) is checked by `tests/quality.py`, which requires `decide` to refuse each kind of inapplicable acceptance.

## Kani on id resolution

The ledger names records by digest, and the proved functions take chain positions. `crates/release/src/resolve.rs` maps one to the other outside Verus, and Kani checks it over every chain of up to five records whose references name any record in the chain, a later one included, or none:

- **`resolution_preserves_withdrawal`**: resolving ids and running the proved closure withdraws exactly what the same rule stated over ids withdraws, with or without a hypothetical withdrawal, and a cited id is live exactly when it names a live record.
- **`resolution_preserves_standing`**: a decision citing up to two ids gets the status the rule over ids gives it.

`verify.py kani` then applies one plausible bug at a time to a copy of `resolve.rs` and requires the named harness to catch it:

| Mutant | Harness that catches it |
| --- | --- |
| A withdrawal does not reach observations derived from the withdrawn one | `resolution_preserves_withdrawal` |
| A citation of an id outside the chain resolves to the first record | `resolution_preserves_standing` |
| A supersession or withdrawal resolves to the record after the one it names | `resolution_preserves_withdrawal` |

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

## Typed preflight

`check` and `propose` validate the catalog and selection before composing a GLB. Each violation is a `PreflightError` in `src/preflight.rs` with a stable code, path and detail, and one run reports them all:

```sh
botty-shop check rally --set Front=wheel.fl@1 --set WheelRR=missing@1 \
  --mount WheelFL=0,NaN,0 --finish chrome
```

```text
Error: Preflight found 4 violations
  [unknown-part] WheelRR: Unknown part missing@1
  [kind-mismatch] Front: Front requires front, received wheel (wheel.fl@1)
  [non-finite] WheelFL: Expected three finite chassis coordinates
  [unknown-finish] finishes.chrome: Unknown finish chrome
```

The CLI prints the violations as lines on stderr and exits 1. With `--json` it also prints the report on stdout as `{"code": "preflight", "violations": [{"code": …, "path": …, "detail": …}]}`, and MCP returns the same report as `structuredContent` with `isError: true`. Tests assert on codes.

| Area | Codes |
| --- | --- |
| Catalog | `invalid-catalog`, `unsupported-schema`, `schema-feature`, `no-mounts`, `invalid-identifier`, `empty-rule` |
| Selection | `malformed-argument`, `unknown-trim`, `unknown-finish`, `unknown-mount`, `unknown-part`, `unknown-request`, `missing-selection`, `undeclared-occurrence`, `kind-mismatch`, `missing-required` |
| Assemblies and geometry | `invalid-assembly`, `cycle`, `reserved-separator`, `invalid-rotation`, `non-finite` |
| Sources and revisions | `stale-pin`, `missing-source`, `revision-rebind`, `source-rebind` |
| Change orders | `preserve-without-baseline`, `preserved-changed`, `request-baseline`, `unknown-alternative` |

## Append-only ledger

Records live in one SQLite table, `records(collection, key, value)`, in `.botty-shop/ledger.sqlite`. Six triggers in `src/ledger.rs` make it append-only for any SQL client: three refuse updates, deletes and replaces outside `heads`; three govern each candidate's review head, the one movable pointer, which must start at the candidate's first event, can only advance to a child of the current head and can never be deleted or renamed.

The [transaction log](model.md#the-transaction-log) beside it, `tx` and `writes`, has six more. Logged transactions and writes cannot be updated or deleted, a new transaction must take the next number and name the newest hash as its predecessor, and writes can only join the newest transaction.

Rewriting the [release example](release.md) ledger with Python's `sqlite3`:

```text
UPDATE records SET value=CAST('0e776498…' AS BLOB) WHERE collection='heads'
  -> append-only ledger: a review head only moves forward
DELETE FROM records WHERE collection='events'
  -> append-only ledger: records cannot be deleted
UPDATE records SET value=CAST('{}' AS BLOB) WHERE collection='releases'
  -> append-only ledger: records cannot be updated
DELETE FROM records WHERE collection='heads'
  -> append-only ledger: records cannot be deleted
INSERT OR REPLACE INTO records SELECT * FROM records WHERE collection='events' LIMIT 1
  -> append-only ledger: records cannot be replaced
UPDATE tx SET channel='mcp' WHERE seq=8
  -> append-only ledger: transactions cannot be updated
DELETE FROM tx WHERE seq=11
  -> append-only ledger: transactions cannot be deleted
INSERT INTO tx SELECT 12, prev, 'f' || hash, recorded_unix_ms, action, channel, catalog, signer, public_key, signature FROM tx WHERE seq=11
  -> append-only ledger: a transaction extends the chain
DELETE FROM writes WHERE tx=10
  -> append-only ledger: writes cannot be deleted
INSERT INTO writes SELECT 3, collection, key, sha256 FROM writes WHERE tx=10
  -> append-only ledger: writes join the newest transaction
```

Moving a head back past a withdrawal would hide it from the next `publish`. The triggers still let any SQL client insert a new key, and with them dropped a client can edit anything. The log catches both: every read checks a record against the digest its transaction logged and refuses one that no transaction logged (`unlogged-record`), listings leave such records out, and `verify` checks them all. After dropping the update trigger and blanking the dispositions in `rally-v1`:

```sh
botty-shop history rally-v1
botty-shop verify
```

```text
Error: Release record digest mismatch: editions rally-v1 differs from its logged digest
Error: Verification found 1 problem
  Record editions rally-v1 differs from its logged digest
```

`verify --json` prints the report with the record under `ledger.altered` and `code: "verification-failed"`. It names a record inserted outside the log (`unstamped`) or deleted from it (`missing`), and recomputes every transaction's hash, so a rewritten transaction fails with `Transaction N differs from its hash`. The shop recreates any dropped trigger the next time it opens the ledger.

Recomputing digests and hashes after an edit does not get past `verify`, because every transaction carries its signer's signature over its hash and `verify` admits each signer under the signers `botty.json` trusted at that transaction ([Signed transactions](model.md#signed-transactions)). `tests/signed_ledger.rs` tampers with copies of a signed project: a chain rebuilt with correct hashes and re-signed by an untrusted key, an observation edited with and without its digests and hashes rebuilt, and an acceptance written around the shop under a trusted key that lacks the requirement's approver role. `verify` rejects each and verifies the intact copy with `--trust`.

`ledger::raw_sql_cannot_rewrite_or_remove_records` and `ledger::transactions_form_a_hash_chain` cover each trigger and audit; `tests/workflow.py` repeats the refusals and the digest check on a full project, and `tests/ledger.py` tampers with a showcase ledger: an edited part binding, a deleted name, a forged release and a name inserted outside the log, which `show` refuses, and a rewritten transaction.

## Result files

Each formal run writes JSON to `evidence/` with the verdict, counts, runner and tool versions and input digests, and no machine-local paths.

| File | Contents |
| --- | --- |
| `verus.json` | the 63 verified items in `crates/release`, each function's verdict, the solver, source digests, the SMT checks Z3 solved in that run from an empty cache, and the weak build's failure on `Review::publish` |
| `release-model.json` | `Release.tla` guarded: holds, 580 distinct states |
| `weakened-model.json` | `Release.tla` weakened: refuted, with the `Propose -> Publish` trace |
| `publication-race.json` | `EditionRace.tla` guarded: holds, 64 distinct states |
| `weakened-race.json` | `EditionRace.tla` weakened: refuted, with the `Claim -> Withdraw -> Commit` trace |
| `explore.json` | trace counts and Dive verdicts for both builds, and the `propose publish` run compared with the TLC counterexample |
| `traces.json` | each ledger trace's candidate, requirement, actions and verdict, and the replay test's outcome |
| `kani.json` | the two harnesses, runner, Kani and CBMC versions, property counts, and the mutant each harness caught |

The replay tests read their traces from these files.
