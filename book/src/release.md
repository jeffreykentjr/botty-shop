# Release gating

`publish` turns a candidate into a named edition, and it is the only operation that ships. It evaluates the evidence itself and succeeds only when live evidence satisfies the release policy. The result is an immutable release record of the BOM, GLB digest, policy and review history behind the decision.

## Worked example

The starter catalog requires two inspections:

```sh
botty-shop --project garage init
cd garage
jq .policy botty.json
```

```json
{ "required": ["WheelFL.fit", "car.engine"] }
```

Propose the stock Rally build and check coverage:

```sh
c=$(botty-shop propose rally --intent "Stock rally build" | jq -r .candidate)
botty-shop coverage $c
```

```json
{
  "candidate": "d390a5e7…",
  "scopes": [
    { "scope": "WheelFL.fit", "status": "uncovered", "grounds": [], "requirement": null },
    { "scope": "car.engine",  "status": "uncovered", "grounds": [], "requirement": null }
  ]
}
```

Publishing is refused and names what is missing. Nothing is exported.

```sh
botty-shop publish $c rally-v1
```

```text
Error: Release blocked. Open inspection decisions []. Required inspections ["WheelFL.fit", "car.engine"]
```

Record observations and decisions citing them. The engine decision cites two independent observations:

```sh
fit=$(botty-shop evidence $c WheelFL.fit inspector "Hub centered in the arch" \
  --method "Top-view fit inspection" --camera plan | jq -r .id)
botty-shop decide $c WheelFL.fit reviewer accept "Track width accepted" --support $fit

e1=$(botty-shop evidence $c car.engine inspector "Four wheels turn under drive" --method "Drive and steer" | jq -r .id)
e2=$(botty-shop evidence $c car.engine tester "Steering returns to center" --method "Drive and steer" | jq -r .id)
botty-shop decide $c car.engine reviewer accept "Drive test accepted" --support $e1 --support $e2
```

With only the fit decision, `publish` fails with `Required inspections ["car.engine"]`. With both, `coverage` reports each requirement `covered` and publication succeeds.

```sh
botty-shop publish $c rally-v1
```

```json
{
  "edition": "rally-v1",
  "candidate": "d390a5e7…",
  "glb": ".botty-shop/exports/rally-v1.glb",
  "sha256": "54695b35…",
  "policy": { "required": ["WheelFL.fit", "car.engine"] },
  "dispositions": [
    { "id": "7b990509…", "scope": "WheelFL.fit", "status": "accept" },
    { "id": "b387cef3…", "scope": "car.engine", "status": "accept" }
  ],
  "review_order": ["41698cfe…", "e4dc52e8…", "7b990509…", "0a20e58c…", "cfd34b95…", "b387cef3…"],
  "receipt_id": "0fe079dc…",
  "bom": { "trim": "rally", "slots": { … }, "file": { "validation": { "errors": 0, "warnings": 0, … }, … } },
  …
}
```

## What the gate checks

`publish` runs in one SQLite `BEGIN IMMEDIATE` transaction, so no writer can change evidence or claim the name between check and write. It checks, in order:

1. **Effectivity.** A targeted release (`--pack`, `--platform`, `--build`) must match every [effectivity record](change.md#effectivity) in force for that build.
2. **Holds.** No open [nonconformance](nonconformance.md) may hold the candidate or its baselines unless a concession covers this target.
3. **Blocking decisions.** Every standing decision must be an accept. Rejections and unsupported accepts are the `Open inspection decisions` in the error.
4. **Coverage.** Every required inspection needs an accept citing a live observation that meets the requirement. Gaps are the `Required inspections` in the error.
5. **Bytes.** The stored GLB must match its digest, and any file at the export path must be identical.

Checks 3 and 4 are one Rust function, `support::gate` in `crates/release`, shared by `publish`, `coverage` and `why` and proved with Verus in [Verification](verification.md).

### Live evidence

An observation is live until withdrawn; one derived with `evidence --source-observation` is withdrawn with its source. A decision stands while any cited observation is live. When the last is withdrawn, it moves to `needs-review` and blocks the next release.

Any-one-live comes from the support logic in [De Lore Is](https://github.com/jeffreykentjr/deloreis). It rewards redundant evidence: losing one of two independent drive tests leaves the decision standing.

### Inspection requirements

`policy.requirements` sets conditions per required inspection, and `policy.roles` maps authors to roles:

```json
"policy": {
  "required": ["WheelFL.fit"],
  "requirements": {
    "WheelFL.fit": { "revision": "fit-2", "camera": "plan",
                     "approver_role": "fit-reviewer", "independent": true }
  },
  "roles": { "dana": ["fit-reviewer"] }
}
```

Other conditions are `lighting`, `fit_plan` (a measured fit report against a named plan) and `loaded` (an observation of packaged bytes). `independent` bars the observer from approving. `decide` enforces the same conditions as `publish`, so a non-conforming accept is refused at entry. With this policy, `sam` records two views of the stock Rally:

```sh
c=$(botty-shop propose rally | jq -r .candidate)
orbit_view=$(botty-shop evidence $c WheelFL.fit sam "Hub looks centered" --camera orbit | jq -r .id)
plan_view=$(botty-shop evidence $c WheelFL.fit sam "Hub centered from above" \
  --camera plan --requirement fit-2 | jq -r .id)
botty-shop decide $c WheelFL.fit dana accept "Looks fine" --support $orbit_view
botty-shop decide $c WheelFL.fit sam accept "Track width accepted" --support $plan_view
```

```text
Error: Acceptance lacks applicable evidence or authority
Error: Acceptance lacks applicable evidence or authority
```

The first cites an observation without the plan camera or requirement revision. The second has the right evidence, but `sam` lacks the `fit-reviewer` role and made the observation. `dana` accepting the plan view covers the requirement, and `coverage` lists the evidence that met its conditions:

```sh
botty-shop decide $c WheelFL.fit dana accept "Track width accepted" --support $plan_view > /dev/null
botty-shop coverage $c | jq -c '.scopes[] | {scope, status, grounds: [.grounds[] | {observation, status}]}'
```

```text
{"scope":"WheelFL.fit","status":"covered","grounds":[{"observation":"8ade07c4…","status":"applicable"}]}
```

## The release record

Publication writes the release record, keyed by its digest (`receipt_id`), and binds the edition name to it. The record holds the candidate and resolved BOM (part bindings, source pins, validator report), the GLB path and SHA-256, the policy in force, `review_order` (every review event in append order) and `dispositions` (each standing decision's status). Targeted releases add the build, applied effectivity records (`orders`) and concessions.

Repeating a publication returns the same record and restores a deleted export byte for byte. Binding the name to anything else is refused:

```sh
botty-shop publish $c rally-v1 | jq -c '{edition, receipt_id, sha256}'
street=$(botty-shop propose street | jq -r .candidate)
botty-shop publish $street rally-v1
```

```text
{"edition":"rally-v1","receipt_id":"0fe079dc…","sha256":"54695b35…"}
Error: Edition is immutable
```

## Withdrawal after release

Review continues after release. Suppose the first engine observation captured the wrong build. `why` shows each decision's live support and what withdrawing each cited observation would change:

```sh
botty-shop withdraw $c $e1 inspector "Captured the wrong build" > /dev/null
botty-shop why rally-v1 car.engine
```

```json
{
  "requirement": "car.engine", "required": true, "covered": true, "evidence_gate_open": true,
  "decisions": [{
    "decision": "b387cef3…", "status": "accept", "author": "reviewer",
    "live_support": ["cfd34b95…"],
    "cited": [
      { "observation": "0a20e58c…", "live": false, "applicable": true, "if_withdrawn": null, … },
      { "observation": "cfd34b95…", "live": true, "applicable": true,
        "if_withdrawn": {
          "decisions": [{ "decision": "b387cef3…", "scope": "car.engine", "from": "accept", "to": "needs-review" }],
          "requirement_covered": false, "evidence_gate_open": false, "editions": ["rally-v1"] } }
    ]
  }]
}
```

The decision stands on the second observation, whose withdrawal would send it to review and affect `rally-v1`. Withdraw it too, and `history` shows the edition at release and now:

```sh
botty-shop withdraw $c $e2 tester "Steering test used the old build" > /dev/null
botty-shop history rally-v1 | jq '{at_release: .at_release.dispositions, current}'
```

```json
{
  "at_release": [
    { "id": "7b990509…", "scope": "WheelFL.fit", "status": "accept" },
    { "id": "b387cef3…", "scope": "car.engine", "status": "accept" }
  ],
  "current": [
    { "id": "7b990509…", "scope": "WheelFL.fit", "status": "accept" },
    { "id": "b387cef3…", "scope": "car.engine", "status": "needs-review" }
  ]
}
```

The candidate can no longer ship under a new name:

```sh
botty-shop publish $c rally-v1b
```

```text
Error: Release blocked. Open inspection decisions ["b387cef3…"]. Required inspections ["car.engine"]
```

`rally-v1` keeps its record and bytes. The candidate ships again only after fresh evidence and a new decision.

## Two publishers, one name

When two makers publish different inspected candidates under one name, `BEGIN IMMEDIATE` serializes them: the first binds the name, the second gets `Edition is immutable`. `python3 tests/publication_race.py` races a CLI writer against an MCP writer and checks that exactly one wins.

Because `publish` evaluates evidence itself, a withdrawal recorded after a maker's `coverage` check still blocks. [Verification](verification.md#the-race-model) models both cases and shows the counterexample from a weakened version.
