# Inspection and evidence

A GLB can be well formed, load in two engines and still be wrong. Inspection measures the actual file, records who observed what by which method, and stores the result where the [release gate](release.md) reads it. [Standard terms](intro.md#standard-terms) defines requirements, evidence and decisions.

For dimensional checks, a **fit plan** is a revisioned list of measured characteristics with inclusive limits. `inspect-fit` decodes the candidate's GLB, measures each characteristic in chassis coordinates and stores a report that an observation can cite.

## Worked example: a tire that hits the arch

![Panel Van at 18° of steering lock. The stock tire clears the arch by 68 mm directly above the hub. The taller tire overlaps it by 70 mm at the same point.](figures/arch-contact.png)

This tire renders and turns, and cuts 70 mm into the wheel arch. Both trials fit a turbine rim at the Panel Van's front-left hub. The stock tire has a 406 mm radius; the trial extends the sidewall to 544 mm with the same bead and width. Build it as `tire.tall@1` (needs `npm ci --prefix demos/web` once):

```sh
python3 tools/coachworks.py prepare panel-van arch
node tools/coachworks/arch_tire.mjs "$PWD/arch/oversize.glb"
cd arch
pin=$(sha256sum oversize.glb | cut -d' ' -f1)
jq --arg pin "$pin" '.parts["tire.tall@1"] = (.parts["tire.slick@2"] + {source: {type: "whole", file: "oversize.glb"}})
  | .pins["oversize.glb"] = $pin' botty.json > next.json && mv next.json botty.json
```

Measure both against the front fit plan:

```sh
stock=$(botty-shop propose panel-van --set WheelFL__Rim=rim.turbine@2 --set WheelFL__Tire=tire.slick@2 | jq -r .candidate)
tall=$(botty-shop propose panel-van --set WheelFL__Rim=rim.turbine@2 --set WheelFL__Tire=tire.tall@1 | jq -r .candidate)
for car in "$stock" "$tall"; do
  botty-shop inspect-fit "$car" front-fit.json \
    | jq -r '.report.findings[] | "\(.status)  \(.characteristic)  \(.value*1000|round/1000)"'
done
```

```text
pass  Front axle outer face span (m)  1.672
pass  Front rolling radius (m)  0.406
pass  Front-left joint to chassis datum (m)  0
pass  Lateral half-envelope at 18 degrees lock (m)  0.251
pass  Height including 5 mm travel (m)  0.411
pass  Bead seat mismatch (m)  0
pass  Rim width margin to tire limits (m)  0.02

pass  Front axle outer face span (m)  1.672
fail  Front rolling radius (m)  0.544
pass  Front-left joint to chassis datum (m)  0
fail  Lateral half-envelope at 18 degrees lock (m)  0.294
fail  Height including 5 mm travel (m)  0.549
pass  Bead seat mismatch (m)  0
pass  Rim width margin to tire limits (m)  0.02
```

The trial fails rolling radius (limits 0.39–0.43 m), swept half-width at 18° lock (limit 0.27 m) and height with 5 mm travel (limit 0.432 m). Bead seat and rim width pass because only the sidewall changed.

To see the contact itself, stage each car and section it through the hub in Blender:

```sh
for car in "$stock" "$tall"; do
  glb=$(botty-shop stage "$car" | jq -r .glb)
  blender -b --factory-startup --python-exit-code 1 -P ../tools/coachworks/arch_probe.py -- \
    "$PWD/$glb" "$PWD/$car.json" "$PWD/$car.png"
  jq -c '{intersections, crown_mm: (.profile[] | select(.[0] == 0) | map(round))}' "$car.json"
done
```

```text
{"intersections":0,"crown_mm":[0,474,406]}
{"intersections":241,"crown_mm":[0,474,544]}
```

`crown_mm` is the section above the hub: forward offset, arch underside and top of tread, in millimeters above hub center. The stock tread clears the 474 mm arch by 68 mm; the trial overlaps it by 70 mm. At 18° lock Blender finds 0 intersecting triangle pairs on the stock car and 241 on the trial. `tools/coachworks/arch_plate.py` reruns both and redraws the figure.

## Fit plans

A plan names its requirement, its revision and a list of checks, each with a characteristic, a measure and inclusive limits in meters or degrees. The start of `kit/inspection/rally-fit.json`:

```json
{
  "revision": "rally-front-v1",
  "scope": "WheelFL.fit",
  "checks": [
    {"characteristic": "Front rolling radius (m)", "measure": "rolling-radius",
     "role": "WheelFL", "min": 0.40, "max": 0.44},
    {"characteristic": "Front-left joint to its chassis datum (m)", "measure": "mount-distance",
     "role": "WheelFL", "datum_m": [-0.987, 0.42, -1.47], "min": 0, "max": 0.002}
  ]
}
```

| Measure | What it measures |
| --- | --- |
| `rolling-radius` | Radius of the fitted wheel or tire about its rotation axis |
| `mount-distance` | Distance from the fitted joint to a chassis datum |
| `axle-span` | Distance between two hub centers |
| `lateral-extent` | Leftmost to rightmost vertex of one part, such as an axle |
| `ground-clearance` | Height of the body above the bottom of a tire |
| `axis-error` | Angle between the wheel's rotation axis and the chassis axle |
| `swept-half-width` | Lateral reach of the tire cylinder through a steering angle |
| `swept-height` | Height of the tire including suspension travel |
| `interface-difference` | Difference between declared supplier dimensions on two mating parts |
| `interface-range` | Margin of one part's dimension inside the limits its mate declares |

Interface measures read supplier declarations such as bead diameter; a part without them gives an `unmeasured` finding. Run the plan in `my-garage` against Rally v2:

```sh
cp ../kit/inspection/rally-fit.json fit.json
v1=$(botty-shop history rally-v1 | jq -r .candidate)
v2=$(botty-shop history rally-v2 | jq -r .candidate)
botty-shop inspect-fit "$v2" fit.json > result.json
jq -c '.report | {status, revision, plan, sample}' result.json
```

```text
{"status":"pass","revision":"rally-front-v1","plan":"4dc9a40…","sample":"c0c534c…"}
```

The demo's trial moved the front-left wheel 550 mm outboard. Proposing the same change order returns that candidate:

```sh
trial=$(botty-shop propose rally --baseline "$v1" --preserve Body --preserve WheelRR \
  --set Front=nose.sport@2 --mount WheelFL=-1.537,0.42,-1.47 \
  --intent "Trial fit the replacement front" | jq -r .candidate)
botty-shop inspect-fit "$trial" fit.json > trial-fit.json
jq -r '.report.findings[] | select(.status == "fail") | "\(.characteristic)  \(.value*1000|round/1000)  [\(.min), \(.max)]"' trial-fit.json
```

```text
Front-left joint to its chassis datum (m)  0.55  [0.0, 0.002]
Distance between front hub centers (m)  2.524  [1.95, 2.0]
```

Only the two characteristics that locate the hub fail, which is why both engines loaded and spun the wheel. The report keeps the plan digest, method, raw coordinate sample and limits, so any finding can be recomputed.

## Recording evidence

`evidence CANDIDATE REQUIREMENT OBSERVER NOTE` appends an observation to the review chain. Options record method, engine, camera, lighting, attachment, requirement revision, fit report or package load, and input dependencies.

```sh
botty-shop inspect-fit "$v1" fit.json > stock-fit.json
botty-shop evidence "$v1" WheelFL.fit inspector "Front-left hub on its datum" \
  --method "inspect-fit rally-front-v1" --fit-report "$(jq -r .id stock-fit.json)" \
  --depends-on part:WheelFL --depends-on mount:WheelFL
```

```json
{
  "id": "da9df77…",
  "record": {
    "candidate": "b7f3eae…",
    "depends_on": ["part:WheelFL", "mount:WheelFL"],
    "fit_report": "4a903a7…",
    "method": "inspect-fit rally-front-v1",
    "note": "Front-left hub on its datum",
    "observer": "inspector",
    "parent": "824b054…",
    "scope": "WheelFL.fit",
    "type": "observation"
  }
}
```

`parent` is the previous record in the chain. A fit report must belong to the same candidate; citing Rally v2's report on Rally v1 fails with `Fit report has a different subject`. Attachments are stored under their SHA-256 and rechecked whenever the chain is read.

## Reusing evidence

By default an observation depends on the whole export, so any GLB change makes it stale. `--depends-on part:ROLE` and `--depends-on mount:ROLE` narrow it to one occurrence. `compare` reports which observations still match:

```sh
botty-shop compare "$v1" "$v2" | jq -c '.observations[] | {scope, depends_on, asset_inputs_match}'
```

```text
{"scope":"car.engine","depends_on":["export"],"asset_inputs_match":false}
{"scope":"WheelFL.fit","depends_on":["export"],"asset_inputs_match":false}
{"scope":"WheelFL.fit","depends_on":["part:WheelFL","mount:WheelFL"],"asset_inputs_match":true}
```

Rally v2 changed only the nose, so the local front-left measurement still matches. A match makes the observation eligible for reuse; a reviewer still records evidence and a decision on the new candidate.

A fit sample can be reused under a revised plan when its mesh and mount are unchanged. Revise the plan, tighten one limit and pass the earlier sample:

```sh
jq '.revision = "rally-front-v2" | .checks[5].max = 0.27' fit.json > fit2.json
botty-shop inspect-fit "$v2" fit2.json --reuse "$(jq -r .report.sample result.json)" \
  | jq -c '.report | {status, revision, sample}'
```

```text
{"status":"pass","revision":"rally-front-v2","sample":"c0c534c…"}
```

On the outboard trial, whose mount differs, it is refused:

```text
Error: New measurement required for mount:WheelFL
```

## Requirement conditions

A policy can attach conditions to a requirement. This one requires a chase-camera view at dusk under revision `night-1`, approved by an independent `quality` reviewer:

```json
{
  "required": [],
  "roles": {"lea": ["quality"]},
  "requirements": {
    "car.dusk": {"revision": "night-1", "camera": "chase", "lighting": "dusk",
                 "approver_role": "quality", "independent": true}
  }
}
```

A requirement can also pin a fit-plan digest (`fit_plan`) or require a registered package load (`loaded: true`). These requirements are gated like `required`. An interpretation cites its capture with `--source-observation`, and view and lighting must agree along the source chain, so a caption on a garage photo cannot satisfy a dusk requirement.

Run `botty-shop --project dusk init`, put the policy above in `dusk/botty.json` and work in `dusk`:

```sh
car=$(botty-shop propose rally --intent "Stock rally for the night track" | jq -r .candidate)
photo() {
  botty-shop evidence "$car" car.dusk "$1" "Car reads clearly at dusk" --camera "$2" \
    --lighting dusk --requirement night-1 ${3:+--source-observation $3} | jq -r .id
}
garage=$(photo artist garage)
botty-shop decide "$car" car.dusk lea accept "Dusk review" --support "$garage"
```

```text
Error: Acceptance lacks applicable evidence or authority
```

The same error comes back when `artist` (no role) approves a chase capture, or `lea` approves her own. Two interpretations of one chase capture give `lea` something to accept:

```sh
original=$(photo artist chase)
a=$(photo one chase "$original")
b=$(photo two chase "$original")
botty-shop decide "$car" car.dusk lea accept "Dusk review" --support "$a" --support "$b" > /dev/null
botty-shop coverage "$car" | jq -c '.scopes[] | {scope, status, grounds: [.grounds[] | {source, status}]}'
```

```text
{"scope":"car.dusk","status":"covered","grounds":[{"source":"af75f44…","status":"applicable"},{"source":"af75f44…","status":"applicable"}]}
```

Both grounds rest on one capture. Withdrawing it retires both:

```sh
botty-shop withdraw "$car" "$original" artist "Capture came from another run" > /dev/null
botty-shop coverage "$car" | jq -c '.scopes[] | {scope, status, grounds: [.grounds[] | .status]}'
```

```text
{"scope":"car.dusk","status":"uncovered","grounds":["withdrawn","withdrawn"]}
```

Publication is refused until an independent dusk capture supports a fresh decision. [Release gating](release.md) shows how `why` explains this state.
