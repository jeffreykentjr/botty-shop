# Release gating

`publish` turns a candidate into a named edition, and it is the only operation that ships. It evaluates the evidence itself and succeeds only when live evidence satisfies the release policy. The result is an immutable release record of the BOM, GLB digest, policy and review history behind the decision.

## Worked example

**Before you start:** sign as the demo's maker (`export BOTTY_SHOP_SIGNER="showcase maker"`, [Replay a release](demo.md#replay-a-release)) and make an `inspector` key (`botty-shop key new inspector`, [Signed transactions](model.md#signed-transactions)). [Your first project](first-project.md) walks the same steps with keys of your own.

Start a project from the starter catalog, which requires `WheelFL.fit` and `car.engine` inspections:

```sh
botty-shop --project garage init
cd garage
```

Propose the stock Rally build and check coverage:

```sh
botty-shop propose rally --intent "Stock rally build" --name stock
botty-shop coverage stock
```

```text
stored stock (trim rally)
candidate   d390a5e
change      Stock rally build
sha256      54695b3 (247572 bytes)
…

REQUIREMENT  STATUS     GROUNDS
WheelFL.fit  uncovered  -
car.engine   uncovered  -
```

Publishing is refused and names what is missing. Nothing is exported.

```sh
botty-shop publish stock rally-v1
```

```text
Error: Release blocked
  required inspections without a live accepted decision: WheelFL.fit, car.engine
```

Record observations and decisions citing them. Each is signed by the inspector, tester or reviewer it names, so pin them first. `--label` names an observation so later commands can cite it; the engine decision cites two independent observations:

```sh
botty-shop key new reviewer tester
botty-shop trust inspector reviewer tester
botty-shop evidence stock WheelFL.fit inspector "Front tire clears the arch" \
  --method "Side-view fit inspection" --camera side --label fit-view
botty-shop decide stock WheelFL.fit reviewer accept "Arch clearance accepted" --support fit-view
botty-shop evidence stock car.engine inspector "Four wheels turn under drive" --method "Drive and steer" --label drive-1
botty-shop evidence stock car.engine tester "Steering returns to center" --method "Drive and steer" --label drive-2
botty-shop decide stock car.engine reviewer accept "Drive test accepted" --support drive-1 --support drive-2
```

```text
4c468d0cf2a9fa8e770708aa39611dea30cb7744af8881042e3777b8112a8c29  reviewer
28713a13146f9c60c7f6957e1f83e53284eec2d922a13a24fd4f9521375af9ab  tester

SIGNER          PUBLIC KEY        ROLES
inspector       f599588f08278557  -
reviewer        4c468d0cf2a9fa8e  -
showcase maker  0929500b761cd462  release-manager
tester          28713a13146f9c60  -

recorded stock/fit-view (#2): WheelFL.fit observation by inspector
recorded stock/3 (#3): accept WheelFL.fit by reviewer, citing stock/fit-view
recorded stock/drive-1 (#4): car.engine observation by inspector
recorded stock/drive-2 (#5): car.engine observation by tester
recorded stock/6 (#6): accept car.engine by reviewer, citing stock/drive-1, stock/drive-2
```

With only the fit decision, `publish` still names `car.engine`. With both, every requirement is covered and publication succeeds:

```sh
botty-shop coverage stock
botty-shop publish stock rally-v1
```

```text
REQUIREMENT  STATUS   GROUNDS
WheelFL.fit  covered  stock/fit-view (applicable)
car.engine   covered  stock/drive-1, stock/drive-2 (applicable)

edition    rally-v1
candidate  d390a5e, trim rally
glb        .botty-shop/exports/rally-v1.glb
sha256     54695b3
receipt    6a9ec42 after ledger tx 8
DECISION    SCOPE        STATUS
rally-v1/3  WheelFL.fit  accept
rally-v1/6  car.engine   accept
```

From here on, output names the candidate's records by its edition: `rally-v1/drive-1` and `stock/drive-1` are the same observation.

## What the gate checks

`publish` runs in one SQLite `BEGIN IMMEDIATE` transaction, so no writer can change evidence or claim the name between check and write. It checks, in order:

1. **Effectivity.** A targeted release (`--pack`, `--platform`, `--build`) must match every [effectivity record](change.md#effectivity) in force for that build.
2. **Holds.** No open [nonconformance](nonconformance.md) may hold the candidate or its baselines unless a concession covers this target.
3. **Blocking decisions.** Every standing decision must be an accept. Rejections and unsupported accepts are the open decisions in the error.
4. **Coverage.** Every required inspection needs an accept citing a live observation that meets the requirement. Gaps are the required inspections in the error.
5. **Bytes.** The stored GLB must match its digest, and any file at the export path must be identical.

Checks 3 and 4 are one Rust function, `support::gate` in [`crates/release`](https://github.com/jeffreykentjr/botty-shop/tree/main/crates/release), shared by `publish`, `coverage`, `why` and `verify` and proved with Verus in [Verification](verification.md). With `--json`, a refusal prints `{"code": "release-blocked", "blocking": […], "missing": […]}`.

### Live evidence

An observation is live until withdrawn; one derived with `evidence --source-observation` is withdrawn with its source. A decision stands while any cited observation is live. When the last is withdrawn, it moves to `needs-review` and blocks the next release.

Any-one-live comes from the support logic in [De Lore Is](https://github.com/jeffreykentjr/deloreis). It rewards redundant evidence: losing one of two independent drive tests leaves the decision standing.

### Inspection requirements

`policy` sets conditions per required inspection, and `trust` gives each signer roles. Try it in a second project, beside `garage`, with `sam` as an observer and `dana` as the fit reviewer:

```sh
botty-shop --project ../review init
cd ../review
botty-shop key new sam dana
botty-shop trust sam
botty-shop trust dana --role fit-reviewer
```

```text
catalog  botty.json
trims    street, rally

7bf478fb6aec52bc2cd21fe7f6467e2899b83065925021d58e6b666591500495  sam
4c5aaf566a495a10a912c3db45c1aa02f5c409d95d846f7f9a7c6184a2920275  dana

SIGNER          PUBLIC KEY        ROLES
sam             7bf478fb6aec52bc  -
showcase maker  0929500b761cd462  release-manager

SIGNER          PUBLIC KEY        ROLES
dana            4c5aaf566a495a10  fit-reviewer
sam             7bf478fb6aec52bc  -
showcase maker  0929500b761cd462  release-manager
```

```sh
botty-shop policy --unrequire car.engine \
  --condition WheelFL.fit.revision=fit-2 --condition WheelFL.fit.camera=side \
  --condition WheelFL.fit.approver_role=fit-reviewer --condition WheelFL.fit.independent=true
```

```text
required      WheelFL.fit
rule          publish needs a live accept decision on each requirement, citing a live observation that meets it
requirements  WheelFL.fit: approver_role fit-reviewer, camera side, independent yes, revision fit-2
```

Other conditions are `lighting`, `fit_plan` (a measured fit report against a named plan) and `loaded` (an observation of packaged bytes). `independent` bars the observer from approving. Evidence for a requirement is always an observation of that requirement, with or without conditions, so an acceptance that cites another requirement's observation or a ruling covers nothing. `decide` enforces the same conditions as `publish`, so a non-conforming accept is refused at entry. `sam` records two views of the stock Rally:

```sh
botty-shop propose rally --name review
botty-shop evidence review WheelFL.fit sam "Tire clears the arch" --camera orbit --label orbit-view
botty-shop evidence review WheelFL.fit sam "Tire clears the arch in side view" \
  --camera side --requirement fit-2 --label side-view
botty-shop decide review WheelFL.fit dana accept "Looks fine" --support orbit-view
botty-shop decide review WheelFL.fit sam accept "Arch clearance accepted" --support side-view
```

```text
Error: Acceptance lacks applicable evidence or authority for WheelFL.fit
  review/orbit-view: requirement none, needs fit-2; camera orbit, needs side
Error: Acceptance lacks applicable evidence or authority for WheelFL.fit
  sam lacks the fit-reviewer role
  review/side-view: observed by sam, who may not approve it
```

`dana` accepting the side view covers the requirement, and `coverage` lists the evidence that met its conditions:

```sh
botty-shop decide review WheelFL.fit dana accept "Arch clearance accepted" --support side-view
botty-shop coverage review
```

```text
recorded review/4 (#4): accept WheelFL.fit by dana, citing review/side-view

REQUIREMENT  STATUS   GROUNDS
WheelFL.fit  covered  review/side-view (applicable)
```

## The release record

Publication writes the release record, keyed by its digest (`receipt_id`), and binds the edition name to it. The record holds the candidate and resolved BOM (part bindings, source pins, validator report), the GLB path and SHA-256, the policy in force, `review_order` (every review event in append order) and `dispositions` (each standing decision's status). `ledger_seq` and `ledger_root` name the last [logged transaction](model.md#the-transaction-log) before publication and its hash, which pins the whole ledger the gate read. Targeted releases add the build, applied effectivity records (`orders`) and concessions. `publish --json` prints the record in full.

Repeating a publication returns the same record and restores a deleted export byte for byte. Binding the name to anything else is refused. Back in `garage`:

```sh
cd ../garage
botty-shop publish stock rally-v1
botty-shop propose street --name street
botty-shop publish street rally-v1
```

The first prints the same record, receipt `6a9ec42`. The last:

```text
Error: Edition rally-v1 is immutable: it releases d390a5e (stock), not ac97d9a (street)
```

## Withdrawal after release

Review continues after release. Suppose the first engine observation captured the wrong build. `withdraw` takes the observation alone, since it belongs to one candidate, and `why` shows each decision's live support and what withdrawing each cited observation would change:

```sh
botty-shop withdraw stock/drive-1 inspector "Captured the wrong build"
botty-shop why rally-v1 car.engine
```

```text
recorded rally-v1/7 (#7): withdraws rally-v1/drive-1
no decision changed

car.engine on rally-v1: required, covered, evidence gate open
rally-v1/6  accept by reviewer; 1 of 2 cited observations live
  note: Drive test accepted
  rally-v1/drive-1  withdrawn, applicable, no dependents
    note: Four wheels turn under drive
  rally-v1/drive-2  live, applicable, no dependents
    note: Steering returns to center
    if withdrawn: decision → needs-review, car.engine uncovered, gate closed, flags rally-v1
```

The decision, `rally-v1/6`, stands on the second observation, whose withdrawal would send it to review and affect `rally-v1`. Withdraw it too, and `show` puts the edition at release beside now:

```sh
botty-shop withdraw stock/drive-2 tester "Steering test used the old build"
botty-shop show rally-v1
```

```text
recorded rally-v1/8 (#8): withdraws rally-v1/drive-2
rally-v1/6 on car.engine  accept → needs-review
flags rally-v1

rally-v1   candidate d390a5e (trim rally)
glb        .botty-shop/exports/rally-v1.glb  sha256 54695b3
receipt    6a9ec42
published  2026-12-05T22:34:41.683Z
change     Stock rally build
POSITION  PART          SOURCE
Body      body.rally@1  parts/rally-v1.glb node Body
Front     nose.stock@1  parts/rally-v1.glb node Front
WheelFL   wheel.fl@1    parts/rally-v1.glb node WheelFL
WheelFR   wheel.fr@1    parts/rally-v1.glb node WheelFR
WheelRL   wheel.rl@1    parts/rally-v1.glb node WheelRL
WheelRR   wheel.rr@1    parts/rally-v1.glb node WheelRR
REQUIREMENT  AT RELEASE  NOW           DECISION    GROUNDS
WheelFL.fit  accept      accept        rally-v1/3  rally-v1/fit-view
car.engine   accept      needs-review  rally-v1/6  -
```

The candidate can no longer ship under a new name:

```sh
botty-shop publish stock rally-v1b
```

```text
Error: Release blocked
  open decision rally-v1/6 on car.engine (needs-review)
  required inspections without a live accepted decision: car.engine
```

`rally-v1` keeps its record and bytes. The candidate ships again only after fresh evidence and a new decision; `decide … --supersedes current` replaces whatever decision stands.

### Replaying the release

`why --at-release` explains an edition as its release record froze it: the review up to publication, under the policy and concessions in force then.

```sh
botty-shop why rally-v1 car.engine --at-release
```

```text
car.engine on rally-v1: required, covered, evidence gate open; as released (receipt 6a9ec42)
rally-v1/6  accept by reviewer; 2 of 2 cited observations live
  note: Drive test accepted
  rally-v1/drive-1  live, applicable, no dependents
    note: Four wheels turn under drive
    if withdrawn: no decision changes, car.engine stays covered, gate open
  rally-v1/drive-2  live, applicable, no dependents
    note: Steering returns to center
    if withdrawn: no decision changes, car.engine stays covered, gate open
```

At release both drive tests were live, and either alone kept the decision standing. `verify` replays the whole release from its record. It checks the BOM against the candidate and the GLB and export against their digest, cuts the review to the prefix the record froze, and runs the proved `replay` on it under the frozen policy and concessions: the gate must open and each decision must come out as recorded. It then reruns the effectivity and hold checks as of the transaction the record names:

```sh
botty-shop verify rally-v1
```

```text
ledger    12 transactions, hash chain intact, 35 records match their logged digests
head      bfa41e9f3bfe73207a68ee50c19c09c49b27eec562cfe1668138142daf79e4bd
signed    inspector 3 (key f599588), reviewer 2 (key 4c468d0), showcase maker 5 (key 0929500), tester 2 (key 28713a1), each trusted when it signed
catalog   signers or policy changed at tx:1 (init), tx:3 (trust)
release   rally-v1 replays from receipt 6a9ec42: 2 of 2 decisions match, gate open, 6 review records
verified  yes
```

Any difference fails the command with one line per problem and exit status 1; with `--json` and over MCP the report carries `code: "verification-failed"`. Without an edition, `verify` checks only the ledger. Verus [proves `replay`](verification.md#prove-the-code): a record replays exactly when it stores the gate's result on its frozen review, a record claiming an acceptance that review does not support never replays, and records appended after publication cannot change the answer.

`log --since rally-v1` lists what the ledger recorded after the release, one transaction per write command:

```sh
botty-shop log --since rally-v1
```

```text
TX  HASH     TIME                      COMMAND   CHANNEL  SIGNER          RECORDS
10  9d17214  2026-12-05T22:34:42.332Z  propose   cli      showcase maker  candidate street, proposal street/1, name street, part body.street@1
11  653d635  2026-12-05T22:34:42.353Z  withdraw  cli      inspector       withdrawal rally-v1/7 of rally-v1/drive-1
12  bfa41e9  2026-12-05T22:34:42.374Z  withdraw  cli      tester          withdrawal rally-v1/8 of rally-v1/drive-2
```

The refused publications wrote nothing and logged nothing. `why rally-v1 car.engine --as-of rally-v1` answers from the ledger as it stood at transaction 8, the publication.

## Two publishers, one name

When two makers publish different inspected candidates under one name, `BEGIN IMMEDIATE` serializes them: the first binds the name, the second gets `edition-immutable`. `python3 tests/publication_race.py` races a CLI writer against an MCP writer and checks that exactly one wins.

Because `publish` evaluates evidence itself, a withdrawal recorded after a maker's `coverage` check still blocks. [Verification](verification.md#check-the-design) models both cases.
