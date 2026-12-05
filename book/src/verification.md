# Verification

Botty Shop's formal work verifies one release rule:

> Nothing is released unless every requirement in its policy has accepted evidence that still stands.

Three jobs check that rule, one tool each:

| Job | What it checks | Tool | Files | Receipt |
| --- | --- | --- | --- | --- |
| [Check the design](#check-the-design) | The rule, as a model, holds in every state the model can reach | [Dive](https://github.com/Chelis-Lang/dive) on [TLA+](https://lamport.azurewebsites.net/tla/tla.html) | `models/` | `evidence/verification/design.json` |
| [Prove the code](#prove-the-code) | The Rust release check `publish` calls does what the model says | [Verus](https://github.com/verus-lang/verus), run through [Sail](https://github.com/Chelis-Lang/sail) | `crates/release/src/` `support.rs`, `review.rs`, `model.rs` | `evidence/verification/code.json` |
| [Check real runs](#check-real-runs) | What actually ran is a behavior the model allows | Dive | `crates/release/src/main.rs`, `trace.rs`, `src/trace.rs` | `evidence/verification/runs.json` |

One script runs all three and rewrites the receipts:

```sh
python3 tools/verify.py
```

```text
design: TLA+ models of the release rule, checked by Dive
  Release: Safe holds in all 580 reachable states (depth 11)
  EditionRace: Safe holds in all 64 reachable states (depth 7)
  receipt evidence/verification/design.json
code: the Rust release check publish calls, proved by Verus through Sail
  crates/release: all 51 functions verified, 0 errors
  receipt evidence/verification/code.json
runs: recorded runs, validated against the TLA+ model by Dive
  schedules: 17954 of 17954 runs of up to 6 events through the proved transitions valid
  ledger: 10 of 10 reviews the demo and tests record valid
  receipt evidence/verification/runs.json
```

`python3 tools/verify.py design` (or `code`, `runs`) runs one job, and `--help` lists them. Each receipt opens with a one-line `summary`, then the details: tool versions, input digests and the counts below. Each job also checks a copy of the rule with the publish guard removed and requires that copy to fail. [Building and contributing](contributing.md#formal-checks) covers installing the tools.

## Check the design

`models/Release.tla` states the rule for one candidate, one inspection that policy can require and two observations. Makers propose, inspect, decide, withdraw, reopen a decision, change the policy and publish. `Publish` freezes what it saw, and `Safe` is the rule applied to that frozen record:

```tla
Safe == IF frozen.decision = "empty" THEN TRUE ELSE
        /\ frozen.decision # "reject"
        /\ (~frozen.claimed \/ frozen.evidence)
        /\ (~frozen.policy \/ (frozen.decision = "accept" /\ frozen.evidence))
```

Once something is published, it was not rejected, and if the inspection was required it was accepted on evidence that still stood. `models/EditionRace.tla` applies the same rule to two writers racing to publish one edition name, where the evidence, the build window or the concession can lapse before the winning write.

Dive checks each model by visiting every state it can reach:

```sh
dive check models/Release.tla
```

```text
dive check models/Release.tla: profile dive, store fingerprint (fp 0), seed 1795371100461132943, 32 worker(s) requested, 32 used
Model checking completed. No error has been found.
4160 states generated, 580 distinct states found, 0 states left on queue.
The depth of the complete state graph search is 11.
Exit codes: tlc (process status 0)
```

In `design.json`, `Release.reachable_states` is 580 and `EditionRace.reachable_states` is 64: the number of distinct states each model can reach. `depth`, 11 and 7, is the most actions any of those states takes to reach. `states_left_unexplored` is 0 for both, so the search finished and `Safe` holds in every one of those states. That completeness is what makes the count matter: the design is checked in every situation the model can describe.

## Prove the code

`crates/release` is the code the service runs. `support::gate` is the release check: `publish` calls it, and so do `coverage`, `why` and `verify`. `review.rs` holds one transition per model action over a candidate's review chain, and `model.rs` restates `Release.tla` in Verus so the proofs speak about the same actions and the same `Safe`. Verus proves, for every input:

- each function in `support.rs` computes exactly the rule its contract states;
- `Review::publish` publishes exactly when the model allows `Publish`, and the record it freezes satisfies `Safe`;
- every other transition is the matching model action and keeps `Safe`.

`replay`, the proved function `verify EDITION` runs, is covered the same way ([Replaying the release](release.md#replaying-the-release)). `cargo build` erases the proofs, so the service ships the same Rust Verus checked.

`verify.py code` runs `sail verify` in `crates/release` from an empty Sail cache, so Z3 solves every check afresh:

```sh
python3 tools/verify.py code
```

```text
code: the Rust release check publish calls, proved by Verus through Sail
  crates/release: all 51 functions verified, 0 errors
  receipt evidence/verification/code.json
```

In `code.json`, `errors` is 0 and `functions_verified` is 51, with each function and its verdict listed under `functions`. `verus.verified`, 63, is Verus's own count: the checks Z3 solved across those functions, also kept as `smt_checks.solved`. Zero errors is the number that matters: every function in the crate, including the gate and `Review::publish`, is proved.

## Check real runs

The model and the proof describe the rule. This job checks that runs of the real code are behaviors the model allows. `dive validate-trace` reads a run as a trace of model states and checks that the first state is a starting state, that every step is one of the model's actions and that each step's label names the action it took.

It checks runs from two places:

- **Every short schedule through the proved transitions.** `botty-release explore 6 DIR` (`crates/release/src/main.rs`) writes a trace for every sequence of up to six review events that the transitions in `review.rs` accept.
- **Every review the demo records.** `botty-shop trace` (`src/trace.rs`) exports one requirement's review from a project's ledger. `verify.py runs` runs the [demo](demo.md) in a fresh directory and validates each requirement on each candidate it recorded, plus two traces from `tests/release_guard.rs` that add superseded, reopened and withdrawn records.

From the checkout:

```sh
python3 tools/showcase.py my-garage
botty-shop --project my-garage trace rally-v2 car.engine
```

```text
STEP  ACTION   PROPOSED  OBSERVED  WITHDRAWN  RULING  CITED  REQUIRED  FROZEN
0     -        no        -         -          open    -      yes       empty
1     Propose  yes       -         -          open    -      yes       empty
2     Inspect  yes       a         -          open    -      yes       empty
3     Decide   yes       a         -          accept  a      yes       empty
4     Publish  yes       a         -          accept  a      yes       accept, claimed, evidence, policy
```

With `--json` the same steps are a Dive trace:

```sh
botty-shop --project my-garage --json trace rally-v2 car.engine > engine.json
dive validate-trace models/Release.tla --trace engine.json --claim behavior
```

```text
valid: the 5-state trace validates
```

In `runs.json`, `schedules.runs` is 17954: every run of up to six events the proved transitions allow, and `schedules.valid` is 17954, so Dive accepts every one. `ledger.traces` lists the 10 recorded reviews with their actions, each `valid`. The number that matters is that valid equals runs in both: no run of the real code left the model.

## Kani

`python3 tools/verify.py kani` runs the Kani harnesses on `crates/release/src/resolve.rs`, which maps ledger ids to chain positions, and writes `evidence/kani.json`.

## Related checks

Preflight, the append-only ledger, its hash chain and signatures, the fit map and release attestations measure inputs and protect records; they are covered in [Preflight codes](authoring.md#preflight-codes), [Append-only ledger](model.md#append-only-ledger), [Signed transactions](model.md#signed-transactions), [the fit map](inspection.md#every-orderable-car-the-fit-map) and [Release attestations](provenance.md#release-attestations).
