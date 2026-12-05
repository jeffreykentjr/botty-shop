# Nonconformance

A **nonconformance (NCR)** keeps a measured failure attached to the candidate that failed, and puts it on **hold**. Candidates proposed against a held baseline inherit the hold until `reinspect` records a pass against the same fit plan. A **concession** ships a held, rejected candidate to one pack, platform and build range, a **first article inspection (FAI)** qualifies a supplier substitute as an approved alternate at one position, and a **supersession** names a revision's successor. Each records who decided and on what evidence.

## Worked example: oversized tires

Continue in `arch` with `oversize-trial` and its report `oversize-fit` from [the tire worked example](inspection.md#worked-example-tires-that-hit-the-arch): each tire overlaps its arch by 70 mm, where the plan asks for at least 25 mm of clearance. Give the van the policy the showcase uses, with the clearance inspection required and `quality` allowed to concede it. In `arch/botty.json`:

```json
"policy": {
  "required": ["car.clearance"],
  "concessions": {"car.clearance": "quality"},
  "roles": {"lea": ["quality"]}
}
```

### Open the NCR

```sh
botty-shop open-ncr oversize-tires oversize-fit "Front-left arch clearance (m)" "Fit tires that clear the arches"
```

```json
{
  "candidate": "196b46ab0e22231a3a2234363203ddd0d3f5c9a888670f79a45fbcbf5a63f595",
  "characteristic": "Front-left arch clearance (m)",
  "ncr": "oversize-tires",
  "plan": "7613e2ca3fa880dcf613ecc2c952dfc2b100830ae06052697413f07e26d68083",
  "reason": "Fit tires that clear the arches",
  "report": "52202e9077c3d025ea9338e39bf7ead27bf79e56672e698b0e72e1ba095f0162"
}
```

Reinspection must use the plan named here.

### Propose the repair

The repair is a change order against the held trial that drops the oversized tires, returning all four wheels to the trim's stock herringbone:

```sh
botty-shop propose panel-van --baseline oversize-trial --name repair --intent "Refit the stock tires"
botty-shop holds repair
botty-shop publish repair panel-van-v2
```

```text
[
  {
    "candidate": "196b46ab0e22231a3a2234363203ddd0d3f5c9a888670f79a45fbcbf5a63f595",
    "characteristic": "Front-left arch clearance (m)",
    "ncr": "oversize-tires",
    …
  }
]
Error: Open nonconformances: oversize-tires
```

The repair inherits the hold, so publication is refused before inspection is considered.

### Reinspect

Measure the repair against the same plan and close the rework:

```sh
botty-shop inspect-fit repair clearance.json --name repair-fit
botty-shop reinspect oversize-tires repair-fit "Refitted the stock tires and remeasured"
```

The report passes at 68 mm on every corner, and `reinspect` records the closure:

```json
{
  "candidate": "785c020e39f7feae41bb3bd0bc5014c5000554829c2bea74437b57d1a1838217",
  "instruction": "Refitted the stock tires and remeasured",
  "ncr": "oversize-tires",
  "report": "fe8bb1469eaaca3139ecb5c2492ef6264bdd4b29bfa58cf644106adc6dd900f0"
}
```

```sh
botty-shop holds repair
botty-shop holds oversize-trial
botty-shop publish repair panel-van-v2
```

The repair's holds are `[]`, the trial still lists `oversize-tires`, and:

```text
Error: Release blocked. Open inspection decisions []. Required inspections ["car.clearance"]
```

The repair is clear and the trial keeps its NCR. The repair now needs its own evidence and decision at the [release gate](release.md). `reinspect` accepts only a fresh passing report against the NCR's plan, on a descendant of the failed candidate.

## Concession

A concession needs an open NCR, a current reject decision citing the failed report, and an author with the policy's concession role. It covers one candidate, pack and platform over an inclusive build range.

The plus-size tires clear each arch by 15 mm at rest, 10 mm short of the plan's minimum, and touch the body at full lock. A static garage preview never steers or compresses its suspension. Propose them, measure, open the NCR and reject:

```sh
botty-shop propose panel-van --name plus-size \
  --set WheelFL__Tire=tire.plus-size@1 --set WheelFR__Tire=tire.plus-size@1 \
  --set WheelRL__Tire=tire.plus-size@1 --set WheelRR__Tire=tire.plus-size@1
botty-shop inspect-fit plus-size clearance.json --name plus-size-fit
botty-shop open-ncr tight-arches plus-size-fit "Front-left arch clearance (m)" "Fit tires that keep 25 mm of clearance"
botty-shop evidence plus-size car.clearance tester "Clears each arch by 15 mm at rest" \
  --fit-report plus-size-fit --name plus-size-reading
botty-shop decide plus-size car.clearance reviewer reject "15 mm of clearance against a 25 mm minimum" \
  --support plus-size-reading
```

`maker` lacks the `quality` role:

```sh
botty-shop concession tight-arches plus-size maker "Static garage preview" --pack preview --platform desktop --first 4 --last 5
```

```text
Error: Reviewer lacks concession authority
```

```sh
botty-shop concession tight-arches plus-size lea "Static garage preview" --pack preview --platform desktop --first 4 --last 5
botty-shop publish plus-size preview4 --pack preview --platform desktop --build 4
```

The release record keeps both the rejection and the concession (abridged):

```json
{
  …
  "concessions": [
    {
      "author": "lea",
      "candidate": "3c45b459431a7bfb62ccf5c0a3e662f0691b86a9e6a3f7f6248f716027fc97d0",
      "first": 4,
      "last": 5,
      "ncr": "tight-arches",
      "pack": "preview",
      "platform": "desktop",
      "policy": "92c18ce…",
      "reason": "Static garage preview",
      "ruling": "63ec97b…",
      "scope": "car.clearance"
    }
  ],
  "dispositions": [
    { "id": "63ec97b…", "scope": "car.clearance", "status": "reject" }
  ],
  "edition": "preview4",
  …
}
```

`ruling` is the decision the concession answers. Outside the range the hold still applies: preview build 6 and retail build 4 are refused with `Open nonconformances: tight-arches`.

## First article inspection

An FAI takes a passing fit report and an accepted engine review of one trial candidate. `substitutes` then offers the part at that position on candidates with the same mount and mating parts. From the checkout, prepare a fresh van and propose a baseline and a rear-left turbine rim trial:

```sh
cd ..
python3 tools/coachworks.py prepare panel-van van
cd van
botty-shop propose panel-van --intent "Panel Van baseline" --name base
botty-shop propose panel-van --baseline base --set WheelRL__Rim=rim.turbine@1 \
  --intent "Trial the turbine rim at the rear left" --name rim-trial
```

Write `fit.json` for the rear-left rim:

```json
{"scope": "WheelRL__Rim.fit", "revision": "rear-mount@1", "checks": [
  {"characteristic": "Rim outer radius (m)", "measure": "rolling-radius", "role": "WheelRL__Rim", "min": 0.25, "max": 0.27},
  {"characteristic": "Hub to rear datum (m)", "measure": "mount-distance", "role": "WheelRL__Rim", "datum_m": [-0.86, 0.42, 1.27], "min": 0, "max": 0.001},
  {"characteristic": "Axle axis (deg)", "measure": "axis-error", "role": "WheelRL__Rim", "axis": [1, 0, 0], "min": 0, "max": 0.1}]}
```

```sh
botty-shop inspect-fit rim-trial fit.json --name rim-fit
```

The report passes: rim outer radius 0.26 m, hub on its rear datum and the axle axis exact. Stage the trial and load it headless in Godot 4.7, which writes a JSON load report:

```sh
botty-shop stage rim-trial --output trial.glb
godot --headless --fixed-fps 60 --path ../demos/godot/track -- "$PWD/trial.glb" "$PWD/drive.json"
```

Record the run, accept the engine review and qualify the first article (`tests/supplier.py` runs this example):

```sh
botty-shop evidence rim-trial car.engine inspector "Imported staged car and exercised four wheels" \
  --engine "Godot 4.7" --attachment drive.json --name drive
botty-shop decide rim-trial car.engine inspector accept "Rear binding works" --support drive --name engine-review
botty-shop first-article rear-turbine WheelRL__Rim rim-fit engine-review maker
```

```json
{
  "author": "maker",
  "baseline_mount": "169b545…",
  "candidate": "7ca2aa5…",
  "interfaces": {
    "Body": { "mount": "0f36cca…", "part": "body.panel-van@1" }
  },
  "name": "rear-turbine",
  "plan": "7db56bc…",
  "replaces": "rim.basket@1",
  "report": "b5cd83e…",
  "review": "6141543…",
  "role": "WheelRL__Rim",
  "selection": { "id": "rim.turbine@1", … },
  "substitute": "rim.turbine@1",
  "trial_mount": "169b545…",
  "trim": "panel-van"
}
```

The record pins the trial, plan, mount and mating body. It approves the rear-left position only:

```sh
botty-shop substitutes base WheelRL__Rim
botty-shop substitutes base WheelFL__Rim
```

The first lists `rear-turbine`, offering `rim.turbine@1` in place of `rim.basket@1`. The second returns `"approved": []`. Withdrawing the engine observation removes the offer:

```sh
botty-shop withdraw rim-trial drive inspector "Import was from a stale export"
botty-shop substitutes base WheelRL__Rim
```

```json
{
  "approved": [],
  "candidate": "5294a535e6720c47567c0d350acafc82a425599fb5abf25d91618c71b5da8082",
  "role": "WheelRL__Rim"
}
```

So does a lowered stance that moves the rear hub, or a change to a checked mating part.

## Supersession

`supersede` recommends a successor revision for the next change order; releases are unchanged. Both revisions must be the same part kind and already bound by a proposal.

```sh
botty-shop propose panel-van --baseline base --intent "Reissued basket rims" \
  --set WheelFL__Rim=rim.basket@2 --set WheelFR__Rim=rim.basket@2 \
  --set WheelRL__Rim=rim.basket@2 --set WheelRR__Rim=rim.basket@2
botty-shop supersede rim.basket@1 rim.basket@2 "Supplier reissued the basket rim"
botty-shop successor rim.basket@1
botty-shop supersede rim.basket@2 rim.basket@1 "Reverse"
```

`supersede` and `successor` both print the link:

```json
{
  "previous": "rim.basket@1",
  "reason": "Supplier reissued the basket rim",
  "successor": "rim.basket@2"
}
```

The reverse link is refused:

```text
Error: Cyclic supersession
```

Finishes use a `finish:` prefix, as in `supersede finish:mint@1 finish:blue@2 "Summer palette"`. Editions released with the old finish keep the original swatch.
