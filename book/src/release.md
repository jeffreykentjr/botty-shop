# Release gating

`publish` turns a candidate into a named edition, and it is the only operation that ships. It evaluates the evidence itself and succeeds only when live evidence satisfies the release policy. The result is an immutable release record of the BOM, GLB digest, policy and review history behind the decision.

## Worked example

The starter catalog requires two inspections. After `botty-shop --project garage init`, `garage/botty.json` contains:

```json
"policy": { "required": ["WheelFL.fit", "car.engine"] }
```

Work in `garage`. Propose the stock Rally build and check coverage:

```sh
cd garage
botty-shop propose rally --intent "Stock rally build" --name stock
botty-shop coverage stock
```

```json
{
  "candidate": "d390a5e707bd1ec950f1fbe496700eb6a5982ed5792d9e6d80dcf634325e4166",
  "scopes": [
    { "grounds": [], "requirement": null, "scope": "WheelFL.fit", "status": "uncovered" },
    { "grounds": [], "requirement": null, "scope": "car.engine", "status": "uncovered" }
  ]
}
```

Publishing is refused and names what is missing. Nothing is exported.

```sh
botty-shop publish stock rally-v1
```

```text
Error: Release blocked. Open inspection decisions []. Required inspections ["WheelFL.fit", "car.engine"]
```

Record observations and decisions citing them. The engine decision cites two independent observations:

```sh
botty-shop evidence stock WheelFL.fit inspector "Front tire clears the arch" \
  --method "Side-view fit inspection" --camera side --name fit-view
botty-shop decide stock WheelFL.fit reviewer accept "Arch clearance accepted" --support fit-view
botty-shop evidence stock car.engine inspector "Four wheels turn under drive" --method "Drive and steer" --name drive-1
botty-shop evidence stock car.engine tester "Steering returns to center" --method "Drive and steer" --name drive-2
botty-shop decide stock car.engine reviewer accept "Drive test accepted" --support drive-1 --support drive-2
```

With only the fit decision, `publish` fails with `Required inspections ["car.engine"]`. With both, `coverage` reports each requirement `covered` and publication succeeds.

```sh
botty-shop publish stock rally-v1
```

```json
{
  "bom": { "file": { "validation": { "errors": 0, "warnings": 0, … }, … }, "slots": { … }, "trim": "rally", … },
  "candidate": "d390a5e707bd1ec950f1fbe496700eb6a5982ed5792d9e6d80dcf634325e4166",
  "dispositions": [
    { "id": "4a94235…", "scope": "WheelFL.fit", "status": "accept" },
    { "id": "3d4c467…", "scope": "car.engine", "status": "accept" }
  ],
  "edition": "rally-v1",
  "glb": ".botty-shop/exports/rally-v1.glb",
  "ledger_root": "daade87…",
  "ledger_seq": 7,
  "policy": { "required": ["WheelFL.fit", "car.engine"] },
  "published_unix_ms": …,
  "receipt_id": "59343cf…",
  "review_order": ["5bfe616…", "63703f3…", "4a94235…", "516494c…", "7fff194…", "3d4c467…"],
  "sha256": "54695b3588b4f71284e204ded200dbe5ad7e79be26d79e76223d7cefc65ac544"
}
```

## What the gate checks

`publish` runs in one SQLite `BEGIN IMMEDIATE` transaction, so no writer can change evidence or claim the name between check and write. It checks, in order:

1. **Effectivity.** A targeted release (`--pack`, `--platform`, `--build`) must match every [effectivity record](change.md#effectivity) in force for that build.
2. **Holds.** No open [nonconformance](nonconformance.md) may hold the candidate or its baselines unless a concession covers this target.
3. **Blocking decisions.** Every standing decision must be an accept. Rejections and unsupported accepts are the `Open inspection decisions` in the error.
4. **Coverage.** Every required inspection needs an accept citing a live observation that meets the requirement. Gaps are the `Required inspections` in the error.
5. **Bytes.** The stored GLB must match its digest, and any file at the export path must be identical.

Checks 3 and 4 are one Rust function, `support::gate` in `crates/release`, shared by `publish`, `coverage`, `why` and `verify` and proved with Verus in [Verification](verification.md).

### Live evidence

An observation is live until withdrawn; one derived with `evidence --source-observation` is withdrawn with its source. A decision stands while any cited observation is live. When the last is withdrawn, it moves to `needs-review` and blocks the next release.

Any-one-live comes from the support logic in [De Lore Is](https://github.com/jeffreykentjr/deloreis). It rewards redundant evidence: losing one of two independent drive tests leaves the decision standing.

### Inspection requirements

`policy.requirements` sets conditions per required inspection, and `policy.roles` maps authors to roles:

```json
"policy": {
  "required": ["WheelFL.fit"],
  "requirements": {
    "WheelFL.fit": { "revision": "fit-2", "camera": "side",
                     "approver_role": "fit-reviewer", "independent": true }
  },
  "roles": { "dana": ["fit-reviewer"] }
}
```

Other conditions are `lighting`, `fit_plan` (a measured fit report against a named plan) and `loaded` (an observation of packaged bytes). `independent` bars the observer from approving. `decide` enforces the same conditions as `publish`, so a non-conforming accept is refused at entry. Try it in a second project: from the directory that holds `garage`, run `botty-shop --project review init`, put this policy in `review/botty.json`, and work in `review`, where `sam` records two views of the stock Rally:

```sh
botty-shop propose rally --name review
botty-shop evidence review WheelFL.fit sam "Tire clears the arch" --camera orbit --name orbit-view
botty-shop evidence review WheelFL.fit sam "Tire clears the arch in side view" \
  --camera side --requirement fit-2 --name side-view
botty-shop decide review WheelFL.fit dana accept "Looks fine" --support orbit-view
botty-shop decide review WheelFL.fit sam accept "Arch clearance accepted" --support side-view
```

```text
Error: Acceptance lacks applicable evidence or authority
Error: Acceptance lacks applicable evidence or authority
```

The first cites an observation without the side camera or requirement revision. The second has the right evidence, but `sam` lacks the `fit-reviewer` role and made the observation. `dana` accepting the side view covers the requirement, and `coverage` lists the evidence that met its conditions:

```sh
botty-shop decide review WheelFL.fit dana accept "Arch clearance accepted" --support side-view
botty-shop coverage review
```

```json
{
  "candidate": "caecdf4ebf6d46693eb2a6bc742f5cdb0da2ed29e6badcb0b118e16107d7e084",
  "scopes": [
    {
      "grounds": [
        { "camera": "side", "observation": "f222366…", "requirement": "fit-2", "ruling": "bc04c27…", "status": "applicable", … }
      ],
      "requirement": { "approver_role": "fit-reviewer", "camera": "side", "independent": true, "revision": "fit-2", … },
      "scope": "WheelFL.fit",
      "status": "covered"
    }
  ]
}
```

## The release record

Publication writes the release record, keyed by its digest (`receipt_id`), and binds the edition name to it. The record holds the candidate and resolved BOM (part bindings, source pins, validator report), the GLB path and SHA-256, the policy in force, `review_order` (every review event in append order) and `dispositions` (each standing decision's status). `ledger_seq` and `ledger_root` name the last [logged transaction](model.md#the-transaction-log) before publication and its hash, which pins the whole ledger the gate read. Targeted releases add the build, applied effectivity records (`orders`) and concessions.

Repeating a publication returns the same record and restores a deleted export byte for byte. Binding the name to anything else is refused. Back in `garage`:

```sh
cd ../garage
botty-shop publish stock rally-v1
botty-shop propose street --name street
botty-shop publish street rally-v1
```

The first prints the same record, `receipt_id` `59343cf…`. The last:

```text
Error: Edition is immutable
```

## Withdrawal after release

Review continues after release. Suppose the first engine observation captured the wrong build. `why` shows each decision's live support and what withdrawing each cited observation would change:

```sh
botty-shop withdraw stock drive-1 inspector "Captured the wrong build"
botty-shop why rally-v1 car.engine
```

```json
{
  "candidate": "d390a5e…",
  "covered": true,
  "decisions": [{
    "author": "reviewer",
    "cited": [
      { "applicable": true, "dependents": [], "if_withdrawn": null, "live": false, "observation": "516494c…", "source": null },
      { "applicable": true, "dependents": [],
        "if_withdrawn": {
          "decisions": [{ "decision": "3d4c467…", "from": "accept", "scope": "car.engine", "to": "needs-review" }],
          "editions": ["rally-v1"], "evidence_gate_open": false, "requirement_covered": false },
        "live": true, "observation": "7fff194…", "source": null }
    ],
    "decision": "3d4c467…", "live_support": ["7fff194…"], "status": "accept"
  }],
  "evidence_gate_open": true,
  "required": true,
  "requirement": "car.engine"
}
```

The decision stands on the second observation, whose withdrawal would send it to review and affect `rally-v1`. Withdraw it too, and `history` shows the edition at release and now:

```sh
botty-shop withdraw stock drive-2 tester "Steering test used the old build"
botty-shop history rally-v1
```

```json
{
  "at_release": {
    …
    "dispositions": [
      { "id": "4a94235…", "scope": "WheelFL.fit", "status": "accept" },
      { "id": "3d4c467…", "scope": "car.engine", "status": "accept" }
    ],
    …
  },
  …
  "current": [
    { "id": "4a94235…", "scope": "WheelFL.fit", "status": "accept" },
    { "id": "3d4c467…", "scope": "car.engine", "status": "needs-review" }
  ],
  …
}
```

The candidate can no longer ship under a new name:

```sh
botty-shop publish stock rally-v1b
```

```text
Error: Release blocked. Open inspection decisions ["3d4c467…"]. Required inspections ["car.engine"]
```

`rally-v1` keeps its record and bytes. The candidate ships again only after fresh evidence and a new decision.

### Replaying the release

`why --at-release` explains an edition as its release record froze it: the review up to publication, under the policy and concessions in force then.

```sh
botty-shop why rally-v1 car.engine --at-release
```

```json
{
  "at_release": { "edition": "rally-v1", "receipt_id": "59343cf…" },
  "candidate": "d390a5e…",
  "covered": true,
  "decisions": [{
    "author": "reviewer",
    "cited": [
      { "applicable": true, "dependents": [],
        "if_withdrawn": { "decisions": [], "editions": [], "evidence_gate_open": true, "requirement_covered": true },
        "live": true, "observation": "516494c…", "source": null },
      { …, "live": true, "observation": "7fff194…", … }
    ],
    "decision": "3d4c467…", "live_support": ["516494c…", "7fff194…"], "status": "accept"
  }],
  "evidence_gate_open": true,
  "required": true,
  "requirement": "car.engine"
}
```

At release both drive tests were live, and either alone kept the decision standing. `verify` replays the whole release from its record. It checks the BOM against the candidate and the GLB and export against their digest, cuts the review to the prefix the record froze, runs the gate on it under the frozen policy and concessions, and requires each decision to come out as recorded. It then reruns the effectivity and hold checks as of the transaction the record names:

```sh
botty-shop verify rally-v1
```

```json
{
  "ledger": { "altered": [], "chain": "intact", "head": "52f54f5…", "missing": [], "records": 35, "transactions": 11, "unstamped": [] },
  "problems": [],
  "release": {
    "candidate": "d390a5e…",
    "dispositions": [
      { "at_release": "accept", "decision": "4a94235…", "replayed": "accept", "scope": "WheelFL.fit" },
      { "at_release": "accept", "decision": "3d4c467…", "replayed": "accept", "scope": "car.engine" }
    ],
    "edition": "rally-v1",
    "evidence_gate_open": true,
    "holds": [],
    "ledger_root": { "hash": "daade87…", "published_tx": 8, "seq": 7 },
    "receipt_id": "59343cf…",
    "review_records": 6
  },
  "verified": true
}
```

Any difference fails the command: the CLI prints the report and exits 1 with one line per problem, and MCP returns it as `structuredContent` with `isError: true`. Without an edition, `verify` checks only the ledger. The Verus theorem [`release_replays`](verification.md#replaying-a-release) proves that records appended after publication cannot change that answer.

## Two publishers, one name

When two makers publish different inspected candidates under one name, `BEGIN IMMEDIATE` serializes them: the first binds the name, the second gets `Edition is immutable`. `python3 tests/publication_race.py` races a CLI writer against an MCP writer and checks that exactly one wins.

Because `publish` evaluates evidence itself, a withdrawal recorded after a maker's `coverage` check still blocks. [Verification](verification.md#the-race-model) models both cases and shows the counterexample from a weakened version.
