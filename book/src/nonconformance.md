# Nonconformance

A failed measurement has to stay with the car that failed, and with every change built on it, until a repair passes the same check. A **nonconformance (NCR)** attaches the failure to the candidate and puts it on **hold**. Candidates proposed against a held baseline inherit the hold until `reinspect` records a pass against the same fit plan.

## Worked example: oversized tires

**Before you start:** make keys for the five people this example pins, `botty-shop key new tester reviewer maker inspector lea`, leaving out any you already have.

Continue in `arch` with `oversize-trial` from [the tire worked example](inspection.md#worked-example-tires-that-hit-the-arch): each tire overlaps its arch by 70 mm, where the plan asks for at least 25 mm of clearance. Pin the people who will measure, rule and concede, with `lea` holding the `quality` role, and give the van the policy the showcase uses, with the clearance inspection required and `quality` allowed to concede it:

```sh
botty-shop trust tester reviewer maker inspector
botty-shop trust lea --role quality
botty-shop policy --require car.clearance --concession car.clearance=quality
```

```text
SIGNER          PUBLIC KEY        ROLES
inspector       96fd738fa93abcc4  -
maker           b5a5556292fdf85c  -
reviewer        7a6840119d892f55  -
showcase maker  427d7e3b564ff54c  release-manager
tester          23d88d353795ad06  -

SIGNER          PUBLIC KEY        ROLES
inspector       96fd738fa93abcc4  -
lea             9059f1897118de58  quality
maker           b5a5556292fdf85c  -
reviewer        7a6840119d892f55  -
showcase maker  427d7e3b564ff54c  release-manager
tester          23d88d353795ad06  -

required     car.clearance
rule         publish needs a live accept decision on each requirement, citing a live observation that meets it
concessions  car.clearance: quality
```

### Open the NCR

```sh
botty-shop open-ncr oversize-tires oversize-trial "Front-left arch clearance (m)" "Fit tires that clear the arches"
```

```text
opened oversize-tires on oversize-trial: Front-left arch clearance (m) failed in report 52202e9; reinspect against plan 7613e2c
```

`open-ncr` takes the candidate and finds its report that fails the named characteristic. Reinspection must use the plan named here.

### Propose the repair

The repair is a change order against the held trial that drops the oversized tires, returning all four wheels to the trim's stock herringbone:

```sh
botty-shop propose panel-van --baseline oversize-trial --name repair --intent "Refit the stock tires"
botty-shop holds repair
botty-shop publish repair panel-van-v2
```

```text
stored repair (trim panel-van)
candidate   785c020
change      Refit the stock tires
            baseline oversize-trial
…

NCR             HELD ON         CHARACTERISTIC                 REASON
oversize-tires  oversize-trial  Front-left arch clearance (m)  Fit tires that clear the arches

Error: Open nonconformances: oversize-tires
```

The repair inherits the hold, so publication is refused before inspection is considered. With `--json` the refusal is `{"code": "open-nonconformance", "ncrs": ["oversize-tires"], …}`.

### Reinspect

`reinspect` accepts only a fresh passing report against the NCR's plan, on a descendant of the failed candidate. Measure the repair against the same plan and close the rework:

```sh
botty-shop inspect-fit repair clearance.json
botty-shop reinspect oversize-tires repair "Refitted the stock tires and remeasured"
```

```text
repair  plan panel-van-clearance@1 (7613e2c)  sample 092a6e8  pass
report fe8bb14
…

closed oversize-tires for repair: fit report fe8bb14 passes
```

The report passes at 68 mm on every corner. The trial keeps its NCR, the repair is clear, and it now needs its own evidence and decision at the [release gate](release.md):

```sh
botty-shop holds repair
botty-shop holds oversize-trial
botty-shop publish repair panel-van-v2
```

```text
no holds

NCR             HELD ON         CHARACTERISTIC                 REASON
oversize-tires  oversize-trial  Front-left arch clearance (m)  Fit tires that clear the arches

Error: Release blocked
  required inspections without a live accepted decision: car.clearance
```

## Concession

A **concession** ships a held, rejected candidate to one pack and platform over an inclusive build range. It needs an open NCR, a current reject decision citing the failed report, and an author with the policy's concession role.

The plus-size tires clear each arch by 15 mm at rest, 10 mm short of the plan's minimum, and touch the body at full lock. A static garage preview never steers or compresses its suspension. Propose them, measure, open the NCR and reject:

```sh
botty-shop propose panel-van --name plus-size \
  --set WheelFL__Tire=tire.plus-size@1 --set WheelFR__Tire=tire.plus-size@1 \
  --set WheelRL__Tire=tire.plus-size@1 --set WheelRR__Tire=tire.plus-size@1
botty-shop inspect-fit plus-size clearance.json
botty-shop open-ncr tight-arches plus-size "Front-left arch clearance (m)" "Fit tires that keep 25 mm of clearance"
botty-shop evidence plus-size car.clearance tester "Clears each arch by 15 mm at rest" \
  --fit-report plus-size --label reading
botty-shop decide plus-size car.clearance reviewer reject "15 mm of clearance against a 25 mm minimum" \
  --support reading
```

```text
stored plus-size (trim panel-van)
…
plus-size  plan panel-van-clearance@1 (7613e2c)  sample 2a0a156  fail
report 95a9d2b
STATUS  CHARACTERISTIC                  VALUE  MIN    MAX
fail    Front-left arch clearance (m)   0.015  0.025  0.12
fail    Front-right arch clearance (m)  0.015  0.025  0.12
fail    Rear-left arch clearance (m)    0.015  0.025  0.12
fail    Rear-right arch clearance (m)   0.015  0.025  0.12
opened tight-arches on plus-size: Front-left arch clearance (m) failed in report 95a9d2b; reinspect against plan 7613e2c
recorded plus-size/reading (#2): car.clearance observation by tester, fit report 95a9d2b
recorded plus-size/3 (#3): reject car.clearance by reviewer, citing plus-size/reading
```

A concession applies to the NCR's own candidate unless `--candidate` names a descendant. `maker` lacks the `quality` role:

```sh
botty-shop concession tight-arches maker "Static garage preview" --pack preview --platform desktop --first 4 --last 5
```

```text
Error: maker lacks concession authority: car.clearance needs the quality role
```

```sh
botty-shop concession tight-arches lea "Static garage preview" --pack preview --platform desktop --first 4 --last 5
botty-shop publish plus-size preview4 --pack preview --platform desktop --build 4
```

```text
granted a concession on tight-arches for preview desktop builds 4-5 by lea

edition    preview4
candidate  3c45b45, trim panel-van
glb        .botty-shop/exports/preview4.glb
sha256     8365feb
receipt    454d8a4 after ledger tx 18
target     preview desktop build 4
DECISION    SCOPE          STATUS
preview4/3  car.clearance  reject
CONCESSION    SCOPE          BUILDS               BY   REASON
tight-arches  car.clearance  preview desktop 4-5  lea  Static garage preview
```

The release record keeps both the rejection and the concession that answers it. Outside the range the hold still applies: preview build 6 and retail build 4 are refused with `Open nonconformances: tight-arches`.

## First article inspection

A **first article inspection (FAI)** qualifies a supplier substitute as an approved alternate at one position. It takes a passing fit report and an accepted engine review of one trial candidate. `substitutes` then offers the part at that position on candidates with the same mount and mating parts. From the checkout, prepare a fresh van and propose a baseline and a rear-left turbine rim trial:

```sh
cd ..
python3 tools/coachworks.py prepare panel-van van
cd van
botty-shop trust "showcase maker" --role release-manager
botty-shop trust inspector maker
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
botty-shop inspect-fit rim-trial fit.json
```

```text
rim-trial  plan rear-mount@1 (7db56bc)  sample 26c13f6  pass
report b5cd83e
STATUS  CHARACTERISTIC         VALUE  MIN   MAX
pass    Rim outer radius (m)   0.26   0.25  0.27
pass    Hub to rear datum (m)  0      0     0.001
pass    Axle axis (deg)        0      0     0.1
```

Stage the trial and load it headless in Godot 4.7, which writes a JSON load report:

```sh
botty-shop stage rim-trial --to trial.glb
godot --headless --fixed-fps 60 --path ../demos/godot/track -- "$PWD/trial.glb" "$PWD/drive.json"
```

Record the run, accept the engine review and qualify the first article ([`tests/supplier.py`](https://github.com/jeffreykentjr/botty-shop/blob/main/tests/supplier.py) runs this example). `first-article` takes the trial's passing report for the position and its standing engine decision; `--report` and `--review` name others:

```sh
botty-shop evidence rim-trial car.engine inspector "Imported staged car and exercised four wheels" \
  --engine "Godot 4.7" --attachment drive.json --label drive
botty-shop decide rim-trial car.engine inspector accept "Rear binding works" --support drive
botty-shop first-article rear-turbine rim-trial WheelRL__Rim maker
```

```text
recorded rim-trial/drive (#2): car.engine observation by inspector
recorded rim-trial/3 (#3): accept car.engine by inspector, citing rim-trial/drive
qualified rear-turbine: rim.turbine@1 replaces rim.basket@1 at WheelRL__Rim on trim panel-van
trial rim-trial, fit report b5cd83e, engine review rim-trial/3
```

The record pins the trial, plan, mount and mating body. It approves the rear-left position only:

```sh
botty-shop substitutes base WheelRL__Rim
botty-shop substitutes base WheelFL__Rim
```

```text
NAME          SUBSTITUTE     REPLACES
rear-turbine  rim.turbine@1  rim.basket@1

none
```

Withdrawing the engine observation removes the offer:

```sh
botty-shop withdraw rim-trial/drive inspector "Import was from a stale export"
botty-shop substitutes base WheelRL__Rim
```

```text
recorded rim-trial/4 (#4): withdraws rim-trial/drive
rim-trial/3 on car.engine  accept → needs-review

none
```

So does a lowered stance that moves the rear hub, or a change to a checked mating part.

## Supersession

A **supersession** names a revision's successor. `supersede` records it as the recommended revision for the next change order, and released editions keep the revisions they froze. Both revisions must be the same part kind and already bound by a proposal.

```sh
botty-shop propose panel-van --baseline base --intent "Reissued basket rims" \
  --set WheelFL__Rim=rim.basket@2 --set WheelFR__Rim=rim.basket@2 \
  --set WheelRL__Rim=rim.basket@2 --set WheelRR__Rim=rim.basket@2
botty-shop supersede rim.basket@1 rim.basket@2 "Supplier reissued the basket rim"
botty-shop successor rim.basket@1
botty-shop supersede rim.basket@2 rim.basket@1 "Reverse"
```

`supersede` and `successor` both print the link, and the reverse link is refused:

```text
rim.basket@1 → rim.basket@2: Supplier reissued the basket rim
rim.basket@1 → rim.basket@2: Supplier reissued the basket rim
Error: Cyclic supersession: rim.basket@1 already leads back to rim.basket@2
```

Finishes use a `finish:` prefix, as in `supersede finish:mint@1 finish:blue@2 "Summer palette"`. Editions released with the old finish keep the original swatch.
