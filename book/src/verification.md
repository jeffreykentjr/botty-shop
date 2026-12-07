# Verification

Botty Shop's formal work centers on one release rule:

> Nothing is released unless every requirement in its policy has accepted evidence that still stands.

Three jobs check the shop. Dive checks the design and real runs. To prove the code, Verus proves the release rule for every length of history, and Kani checks that the shop's car counts are exact and never wrap and that its date parser never panics.

| Job | What it checks | Tool | Files | Receipt |
| --- | --- | --- | --- | --- |
| [Check the design](#check-the-design) | The rule, as a model, holds in every state the model can reach | [Dive](https://github.com/Chelis-Lang/dive) on [TLA+](https://lamport.azurewebsites.net/tla/tla.html) | [`models/`](https://github.com/jeffreykentjr/botty-shop/tree/main/models) | [`evidence/verification/design.json`](https://github.com/jeffreykentjr/botty-shop/blob/main/evidence/verification/design.json) |
| [Prove the code](#prove-the-code): the release rule | Id resolution and the release check `publish` runs compute the rule, and the review transitions match the model | [Verus](https://github.com/verus-lang/verus), run through [Sail](https://github.com/Chelis-Lang/sail) | [`crates/release/src/`](https://github.com/jeffreykentjr/botty-shop/tree/main/crates/release/src) | [`evidence/verification/code.json`](https://github.com/jeffreykentjr/botty-shop/blob/main/evidence/verification/code.json) |
| [Prove the code](#kani-counts-and-dates): counts and dates | The fit map's car counts are exact or refused, and the `--as-of` date parser never panics | [Kani](https://github.com/model-checking/kani), run with `cargo kani` | [`src/fitmap.rs`](https://github.com/jeffreykentjr/botty-shop/blob/main/src/fitmap.rs), [`src/replay.rs`](https://github.com/jeffreykentjr/botty-shop/blob/main/src/replay.rs) | `evidence/verification/code.json` |
| [Check real runs](#check-real-runs) | What actually ran is a behavior the model allows | Dive | [`crates/release/src/main.rs`](https://github.com/jeffreykentjr/botty-shop/blob/main/crates/release/src/main.rs), [`crates/release/src/trace.rs`](https://github.com/jeffreykentjr/botty-shop/blob/main/crates/release/src/trace.rs), [`src/trace.rs`](https://github.com/jeffreykentjr/botty-shop/blob/main/src/trace.rs) | [`evidence/verification/runs.json`](https://github.com/jeffreykentjr/botty-shop/blob/main/evidence/verification/runs.json) |

One script runs all three jobs and rewrites the receipts:

```sh
python3 tools/verify.py
```

```text
design: TLA+ models of the release rule, checked by Dive
  Release: Safe holds in all 580 reachable states (depth 11)
  EditionRace: Safe holds in all 64 reachable states (depth 7)
  receipt evidence/verification/design.json
code: Verus proves the release rule, Kani checks the counts and the date parser
  release rule: all 61 functions in crates/release verified, 0 errors
  release rule: Verus fails on each of 3 planted resolution bugs
  arithmetic and parsing: all 5 Kani harnesses bounded_success
  arithmetic and parsing: Kani finds the planted wrapping multiply
  receipt evidence/verification/code.json
runs: recorded runs, validated against the TLA+ model by Dive
  schedules: 17954 of 17954 runs of up to 6 events through the proved transitions valid
  ledger: 10 of 10 reviews the demo and tests record valid
  receipt evidence/verification/runs.json
```

`python3 tools/verify.py design` (or `code`, `runs`) runs one job, and `--help` lists them. Each receipt opens with a one-line `summary`, then the tool versions, input digests and details. [Development](development.md#formal-checks) covers installing the tools.

## Check the design

[`models/Release.tla`](https://github.com/jeffreykentjr/botty-shop/blob/main/models/Release.tla) states the rule for one candidate, one inspection that policy can require and two observations. Makers propose, inspect, decide, withdraw, reopen a decision, change the policy and publish. `Publish` freezes what it saw, and `Safe` is the rule applied to that frozen record:

```tla
Safe == IF frozen.decision = "empty" THEN TRUE ELSE
        /\ frozen.decision # "reject"
        /\ (~frozen.claimed \/ frozen.evidence)
        /\ (~frozen.policy \/ (frozen.decision = "accept" /\ frozen.evidence))
```

Once something is published, it was not rejected, and if the inspection was required it was accepted on evidence that still stood. [`models/EditionRace.tla`](https://github.com/jeffreykentjr/botty-shop/blob/main/models/EditionRace.tla) applies the same rule to two writers racing to publish one edition name, where the evidence, the build window or the concession can lapse before the winning write.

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

Dive finished the search, and the rule holds in every state the model can reach.

## Prove the code

[`crates/release`](https://github.com/jeffreykentjr/botty-shop/tree/main/crates/release) is the code the service runs. The ledger names records by digest, and `resolve.rs` maps those ids to chain positions before anything else reads them. `publish` runs `support::gate`, the release check, and so do `coverage`, `why` and `verify`. `review.rs` holds the model's transitions over a candidate's review chain, one per model action; `botty-release explore` and `botty-shop trace` use them to generate and export the runs the third job checks. `model.rs` restates `Release.tla` in Verus so the proofs speak about the same actions and the same `Safe`. Verus proves, for every input:

- resolving ids and then running the withdrawal rule gives the rule stated over ids, for every chain whose ids are distinct, and a citation is live exactly when its record is;
- each function in `support.rs` computes exactly the rule its contract states;
- `Review::publish` publishes exactly when the model allows `Publish`, and the record it freezes satisfies `Safe`;
- every other transition is the matching model action and keeps `Safe`.

`replay`, the proved function `verify EDITION` runs, is covered the same way ([Replaying the release](release.md#replaying-the-release)). `cargo build` erases the proofs, so the service ships the same Rust Verus checked.

`verify.py code` runs `sail verify` in `crates/release` from an empty Sail cache, so Z3 solves every check afresh, then plants three resolution bugs and requires Verus to fail on each:

```sh
python3 tools/verify.py code
```

```text
code: Verus proves the release rule, Kani checks the counts and the date parser
  release rule: all 61 functions in crates/release verified, 0 errors
  release rule: Verus fails on each of 3 planted resolution bugs
  arithmetic and parsing: all 5 Kani harnesses bounded_success
  arithmetic and parsing: Kani finds the planted wrapping multiply
  receipt evidence/verification/code.json
```

Every function in the crate is proved, including id resolution, the gate and `Review::publish`.

### Kani: counts and dates

The fit map counts cars in `u128`, and a catalog can build more cars than that holds. Kani checks that integer code as the service compiles it:

- the car counts match a car-by-car count on small catalog shapes, listed in the receipt;
- every count is exact or refused, never wrapped;
- `instant`, the `--as-of` date parser, never panics on any ASCII string of 10 bytes or any UTF-8 string of up to 8 bytes.

The same job runs the harnesses in `src/fitmap.rs` and `src/replay.rs` with `cargo kani` and requires a planted wrapping multiply to fail. Release builds also keep Rust's overflow checks on.

## Check real runs

The model and the proof describe the rule. This job checks that runs of the real code are behaviors the model allows. `dive validate-trace` reads a run as a trace of model states and checks that the first state is a starting state, that every step is one of the model's actions and that each step's label names the action it took.

It checks runs from two places:

- **Every short schedule through the transitions.** `botty-release explore 6 DIR` (`crates/release/src/main.rs`) writes a trace for every sequence of up to six review events that the transitions in `review.rs` accept.
- **Every review the demo records.** `botty-shop trace` (`src/trace.rs`) exports one requirement's review from a project's ledger. `verify.py runs` runs the [demo](demo.md) in a fresh directory and validates each requirement on each candidate it recorded, plus two traces from [`tests/release_guard.rs`](https://github.com/jeffreykentjr/botty-shop/blob/main/tests/release_guard.rs) that add superseded, reopened and withdrawn records.

From the checkout:

```sh
python3 tools/showcase.py target/my-garage
botty-shop --project target/my-garage trace rally-v2 car.engine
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
botty-shop --project target/my-garage --json trace rally-v2 car.engine > engine.json
dive validate-trace models/Release.tla --trace engine.json --claim behavior
```

```text
valid: the 5-state trace validates
```

Dive accepts every recorded run.

Each job also requires a planted bug to fail.

## Related checks

Preflight, the append-only ledger, its hash chain and signatures, the fit map and release attestations measure inputs and protect records; they are covered in [Preflight codes](refusals.md#preflight-codes), [Append-only ledger](model.md#append-only-ledger), [Signed transactions](model.md#signed-transactions), [the fit map](inspection.md#every-orderable-car-the-fit-map) and [Release attestations](provenance.md#release-attestations).
