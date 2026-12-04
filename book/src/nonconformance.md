# Nonconformance

A **nonconformance (NCR)** keeps a measured failure attached to the candidate that failed, and puts it on **hold**. Candidates proposed against a held baseline inherit the hold until `reinspect` records a pass against the same fit plan. A **concession** ships a held, rejected candidate to one pack, platform and build range, a **first article inspection (FAI)** qualifies a supplier substitute as an approved alternate at one position, and a **supersession** names a revision's successor. Each records who decided and on what evidence.

## Worked example: the outboard hub

Continue in `my-garage` with `trial` and `trial-fit.json` from [Fit plans](inspection.md#fit-plans): the front-left joint is 0.55 m from its datum against a 2 mm limit.

### Open the NCR

```sh
botty-shop open-ncr outboard-hub "$(jq -r .id trial-fit.json)" \
  "Front-left joint to its chassis datum (m)" "Return the front-left hub to its datum"
```

```json
{
  "candidate": "88fee38…",
  "characteristic": "Front-left joint to its chassis datum (m)",
  "ncr": "outboard-hub",
  "plan": "4dc9a40…",
  "reason": "Return the front-left hub to its datum",
  "report": "76df60e…"
}
```

Reinspection must use the plan named here.

### Propose the repair

The repair is a change order against the held trial that drops the mount override, returning the wheel to its catalog position:

```sh
repair=$(botty-shop propose rally --baseline "$trial" --preserve Body --set Front=nose.sport@2 \
  --intent "Return the front-left hub to its datum" | jq -r .candidate)
botty-shop holds "$repair" | jq -c '.[] | {ncr, candidate}'
botty-shop publish "$repair" rally-v3
```

```text
{"ncr":"outboard-hub","candidate":"88fee38…"}
Error: Open nonconformances: outboard-hub
```

The repair inherits the hold, so publication is refused before inspection is considered.

### Reinspect

Measure the repair against the same plan and close the rework:

```sh
botty-shop inspect-fit "$repair" fit.json > repair-fit.json
jq -c .report.status repair-fit.json
botty-shop reinspect outboard-hub "$(jq -r .id repair-fit.json)" "Returned the hub to its datum and remeasured" | jq -c .
```

```text
"pass"
{"candidate":"f6a47de…","instruction":"Returned the hub to its datum and remeasured","ncr":"outboard-hub","report":"10a6168…"}
```

```sh
botty-shop holds "$repair"                                  # []
botty-shop holds "$trial" | jq -c '.[] | {ncr, candidate}'
botty-shop publish "$repair" rally-v3
```

```text
{"ncr":"outboard-hub","candidate":"88fee38…"}
Error: Release blocked. Open inspection decisions []. Required inspections ["WheelFL.fit", "car.engine"]
```

The repair is clear and the trial keeps its NCR. The repair now needs its own evidence and decisions at the [release gate](release.md). `reinspect` accepts only a fresh passing report against the NCR's plan, on a descendant of the failed candidate.

## Concession

A concession needs an open NCR, a current reject decision citing the failed report, and an author with the policy's concession role. It covers one candidate, pack and platform over an inclusive build range. Set up a policy where `quality` can concede `WheelFL.fit`:

```sh
botty-shop --project preview init
cd preview
jq '.policy = {"required": ["WheelFL.fit"], "concessions": {"WheelFL.fit": "quality"}, "roles": {"lea": ["quality"]}}' \
  botty.json > next.json && mv next.json botty.json
cp ../kit/inspection/rally-fit.json fit.json
```

Propose a wider front track, measure it, open the NCR and reject:

```sh
wide=$(botty-shop propose rally --mount WheelFL=-1.2,0.42,-1.47 --intent "Trial a wider front track" | jq -r .candidate)
botty-shop inspect-fit "$wide" fit.json > wide-fit.json
report=$(jq -r .id wide-fit.json)
botty-shop open-ncr wide-track "$report" "Front-left joint to its chassis datum (m)" "Reinstall the wheel at the approved mount" > /dev/null
obs=$(botty-shop evidence "$wide" WheelFL.fit tester "Failed the Rally front plan" --fit-report "$report" | jq -r .id)
botty-shop decide "$wide" WheelFL.fit reviewer reject "Front-left hub 213 mm outboard" --support "$obs" > /dev/null
```

`maker` lacks the `quality` role:

```sh
botty-shop concession wide-track "$wide" maker "Static garage preview" --pack preview --platform desktop --first 4 --last 5
```

```text
Error: Reviewer lacks concession authority
```

```sh
botty-shop concession wide-track "$wide" lea "Static garage preview" --pack preview --platform desktop --first 4 --last 5 > /dev/null
botty-shop publish "$wide" preview4 --pack preview --platform desktop --build 4 \
  | jq '{edition, dispositions, concessions: [.concessions[] | {ncr, author, pack, first, last, ruling}]}'
```

```json
{
  "edition": "preview4",
  "dispositions": [
    { "id": "6c5e553…", "scope": "WheelFL.fit", "status": "reject" }
  ],
  "concessions": [
    { "ncr": "wide-track", "author": "lea", "pack": "preview", "first": 4, "last": 5, "ruling": "6c5e553…" }
  ]
}
```

The release record keeps the rejection and the concession; `ruling` is the decision it answers. Outside the range the hold still applies: preview build 6 and retail build 4 are refused with `Open nonconformances`.

## First article inspection

An FAI takes a passing fit report and an accepted engine review of one trial candidate. `substitutes` then offers the part at that position on candidates with the same mount and mating parts. Propose a Panel Van baseline and a rear-left turbine rim trial:

```sh
python3 tools/coachworks.py prepare panel-van van
cd van
base=$(botty-shop propose panel-van --intent "Panel Van baseline" | jq -r .candidate)
trial=$(botty-shop propose panel-van --baseline "$base" --set WheelRL__Rim=rim.turbine@1 \
  --intent "Trial the turbine rim at the rear left" | jq -r .candidate)
```

Write `fit.json` for the rear-left rim:

```json
{"scope": "WheelRL__Rim.fit", "revision": "rear-mount@1", "checks": [
  {"characteristic": "Rim outer radius (m)", "measure": "rolling-radius", "role": "WheelRL__Rim", "min": 0.25, "max": 0.27},
  {"characteristic": "Hub to rear datum (m)", "measure": "mount-distance", "role": "WheelRL__Rim", "datum_m": [-0.86, 0.42, 1.27], "min": 0, "max": 0.001},
  {"characteristic": "Axle axis (deg)", "measure": "axis-error", "role": "WheelRL__Rim", "axis": [1, 0, 0], "min": 0, "max": 0.1}]}
```

```sh
botty-shop inspect-fit "$trial" fit.json > rim.json
jq -r '.report.findings[] | "\(.status)  \(.characteristic)  \(.value*1000|round/1000)"' rim.json
```

```text
pass  Rim outer radius (m)  0.26
pass  Hub to rear datum (m)  0
pass  Axle axis (deg)  0
```

Load the staged trial headless in Godot 4.7, which writes a JSON load report:

```sh
glb=$(botty-shop stage "$trial" | jq -r .glb)
godot --headless --fixed-fps 60 --path ../demos/godot/track -- "$PWD/$glb" "$PWD/drive.json"
```

Record the run, accept the engine review and qualify the first article (`tests/supplier.py` runs this example):

```sh
obs=$(botty-shop evidence "$trial" car.engine inspector "Imported staged car and exercised four wheels" \
  --engine "Godot 4.7" --attachment drive.json | jq -r .id)
review=$(botty-shop decide "$trial" car.engine inspector accept "Rear binding works" --support "$obs" | jq -r .id)
botty-shop first-article rear-turbine WheelRL__Rim "$(jq -r .id rim.json)" "$review" maker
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
  "report": "85a4966…",
  "review": "89264c9…",
  "role": "WheelRL__Rim",
  "selection": { "id": "rim.turbine@1", … },
  "substitute": "rim.turbine@1",
  "trial_mount": "169b545…",
  "trim": "panel-van"
}
```

The record pins the trial, plan, mount and mating body. It approves the rear-left position only:

```sh
botty-shop substitutes "$base" WheelRL__Rim | jq -c '[.approved[] | {name, substitute, replaces}]'
botty-shop substitutes "$base" WheelFL__Rim | jq -c .approved
```

```text
[{"name":"rear-turbine","substitute":"rim.turbine@1","replaces":"rim.basket@1"}]
[]
```

Withdrawing the engine observation removes the offer:

```sh
botty-shop withdraw "$trial" "$obs" inspector "Import was from a stale export" > /dev/null
botty-shop substitutes "$base" WheelRL__Rim | jq -c .approved    # []
```

So does moving the rear mount or changing a checked mating part.

## Supersession

`supersede` recommends a successor revision for the next change order; releases are unchanged. Both revisions must be the same part kind and already bound by a proposal.

```sh
botty-shop propose panel-van --baseline "$base" \
  --set WheelFL__Rim=rim.basket@2 --set WheelFR__Rim=rim.basket@2 \
  --set WheelRL__Rim=rim.basket@2 --set WheelRR__Rim=rim.basket@2 --intent "Reissued basket rims" > /dev/null
botty-shop supersede rim.basket@1 rim.basket@2 "Supplier reissued the basket rim" | jq -c .
botty-shop successor rim.basket@1 | jq -c .
botty-shop supersede rim.basket@2 rim.basket@1 "Reverse"
```

```text
{"previous":"rim.basket@1","reason":"Supplier reissued the basket rim","successor":"rim.basket@2"}
{"previous":"rim.basket@1","reason":"Supplier reissued the basket rim","successor":"rim.basket@2"}
Error: Cyclic supersession
```

Finishes use a `finish:` prefix, as in `supersede finish:mint@1 finish:blue@2 "Summer palette"`. Editions released with the old finish keep the original swatch.
