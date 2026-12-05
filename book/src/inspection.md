# Inspection and evidence

A GLB can be well formed, load in two engines and still be wrong. Inspection measures the actual file, records who observed what by which method, and stores the result where the [release gate](release.md) reads it. [Standard terms](intro.md#standard-terms) defines requirements, evidence and decisions.

For dimensional checks, a **fit plan** is a revisioned list of measured characteristics with inclusive limits. `inspect-fit` decodes the candidate's GLB, measures each characteristic in chassis coordinates and stores a report that an observation can cite.

## Worked example: tires that hit the arch

![Panel Van at 18° of steering lock. The stock tire clears the arch by 68 mm directly above the hub. The oversized tire overlaps it by 70 mm at the same point.](figures/arch-contact.png)

The oversized tire renders and turns, and cuts 70 mm into every wheel arch. The supplier offers the Panel Van's herringbone tire in two larger sizes with the same bead and width: `tire.plus-size@1` raises the sidewall by 53 mm and `tire.oversize@1` by 138 mm. `tools/coachworks.py prepare` offers both alongside the shelf parts and writes `clearance.json`, a plan that measures each tire against the arch above its hub. Propose the van on its stock tires and on the oversized set, and measure both:

```sh
python3 tools/coachworks.py prepare panel-van arch
cd arch
botty-shop propose panel-van --name stock-tires
botty-shop propose panel-van --name oversize-trial \
  --set WheelFL__Tire=tire.oversize@1 --set WheelFR__Tire=tire.oversize@1 \
  --set WheelRL__Tire=tire.oversize@1 --set WheelRR__Tire=tire.oversize@1
botty-shop inspect-fit stock-tires clearance.json --name stock-fit
botty-shop inspect-fit oversize-trial clearance.json --name oversize-fit
```

`--name` labels the candidate or report, so later commands name it instead of its digest. The stock report passes at 0.068 m on all four corners. The oversized report:

```json
{
  "id": "52202e9077c3d025ea9338e39bf7ead27bf79e56672e698b0e72e1ba095f0162",
  "report": {
    "candidate": "196b46ab0e22231a3a2234363203ddd0d3f5c9a888670f79a45fbcbf5a63f595",
    "findings": [
      {
        "characteristic": "Front-left arch clearance (m)",
        "max": 0.12,
        "min": 0.025,
        "roles": ["WheelFL__Tire", "Body"],
        "status": "fail",
        "value": -0.07000003827385542
      },
      …
    ],
    "plan": "7613e2ca3fa880dcf613ecc2c952dfc2b100830ae06052697413f07e26d68083",
    "revision": "panel-van-clearance@1",
    "sample": "6bf944e4f42049ef2a23fe7c085f92f0f538727e26f31ae31dc20aad1c580523",
    "scope": "car.clearance",
    "status": "fail"
  }
}
```

The arch underside sits 474 mm above each hub. The stock tire's top is 406 mm above it, 68 mm clear; the oversized tire's top is at 544 mm, a 70 mm overlap. The other three corners report the same.

To see the contact in 3D, stage both cars and check them at 18° of lock in Blender:

```sh
botty-shop stage stock-tires --output stock.glb
botty-shop stage oversize-trial --output oversize.glb
blender -b --factory-startup -P ../tools/coachworks/arch_probe.py -- stock.glb
blender -b --factory-startup -P ../tools/coachworks/arch_probe.py -- oversize.glb
```

After Blender's import log, each run prints one line:

```text
stock.glb: 0 intersecting triangle pairs at 18° lock; arch 474 mm, tire 406 mm above the hub: 68 mm clearance
oversize.glb: 441 intersecting triangle pairs at 18° lock; arch 474 mm, tire 544 mm above the hub: 70 mm overlap
```

The shop's measurement on the composed GLB and Blender's section agree. `tools/coachworks/arch_plate.py` reruns both cars and redraws the figure.

The plus-size tire clears the arch by 15 mm at rest, short of the plan's 25 mm minimum, and Blender finds 216 intersecting triangle pairs on it at full lock. The margin is there for steering and suspension travel. [Nonconformance](nonconformance.md#concession) ships it to a static garage preview under a concession.

## Fit plans

A plan names its requirement, its revision and a list of checks, each with a characteristic, a measure and inclusive limits in meters or degrees. The start of `clearance.json`:

```json
{
  "revision": "panel-van-clearance@1",
  "scope": "car.clearance",
  "checks": [
    {
      "characteristic": "Front-left arch clearance (m)",
      "measure": "arch-clearance",
      "wheel": "WheelFL__Tire",
      "body": "Body",
      "min": 0.025,
      "max": 0.12
    },
    …
  ]
}
```

| Measure | What it measures |
| --- | --- |
| `arch-clearance` | Gap between the top of a rotating tire and the body directly above its hub; negative where they overlap |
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

`arch-clearance` sections the tire in its own center plane and takes the largest radius its surface reaches there, so the reading does not depend on where the tread blocks sit as the wheel turns. Interface measures read supplier declarations such as bead diameter; a part without them gives an `unmeasured` finding.

The showcase measured each Rally edition against `kit/inspection/rally-fit.json`, which checks rolling radius, ground clearance, axle alignment and the swept envelope of the front-left wheel, and labeled each report after its edition. Run the plan again in `my-garage` against Rally v2:

```sh
cd ../my-garage
botty-shop inspect-fit rally-v2 rally-fit.json
```

```json
{
  "id": "cce88af17741b52f963d856bd66a674dd732c8dd6910c807b4f3f2b13e4c36f5",
  "report": {
    "candidate": "569217ffaa3b69116c157af05db4b005554d45d399e7c2dc2a82090cab7ea388",
    "findings": [
      { "characteristic": "Front rolling radius (m)", "max": 0.44, "min": 0.4, "roles": ["WheelFL"], "status": "pass", "value": 0.4200000762939453 },
      …
    ],
    "plan": "f89aa397a236673a6c556d7cc0791b3d913f01142b8d2e01d889660f2c3b6097",
    "revision": "rally-front-v2",
    "sample": "55b74e0169a05ddf4ce8fa5cfee6edfecec39baa893d6eac1767b61bcd86a553",
    "scope": "WheelFL.fit",
    "status": "pass"
  }
}
```

The report keeps the plan digest, method, raw coordinate sample and limits, so any finding can be recomputed.

## Recording evidence

`evidence CANDIDATE REQUIREMENT OBSERVER NOTE` appends an observation to the review chain. Options record method, engine, camera, lighting, attachment, requirement revision, fit report or package load, and input dependencies. Cite the showcase's Rally v1 report and narrow the observation to the front-left wheel:

```sh
botty-shop evidence rally-v1 WheelFL.fit inspector "Front wheel measured in place" \
  --method "inspect-fit rally-front-v2" --fit-report rally-v1-fit \
  --depends-on part:WheelFL --depends-on mount:WheelFL
```

```json
{
  "id": "53e92eaa4b0e0f04cb8cd2853aa83502a3995394d6643c3ed25b0ffd77b81d0a",
  "record": {
    "attachment": null,
    "camera": null,
    "candidate": "b7f3eae20f7371cba21ec80582571f096c44ac93a369e1abab894cd9fd1a3b79",
    "depends_on": ["part:WheelFL", "mount:WheelFL"],
    "engine": null,
    "fit_report": "6c7d3e29f8b99647c42fba35eed177489b3e428a347ac04fc5866c5f446a4e0e",
    "lighting": null,
    "method": "inspect-fit rally-front-v2",
    "note": "Front wheel measured in place",
    "observer": "inspector",
    "parent": "447402d3d587ada984fb8134bc0f2b7a6f76eeac164b382ca572d2917ac695a8",
    "recorded_unix_ms": 1796476250461,
    "scope": "WheelFL.fit",
    "type": "observation"
  }
}
```

Labels are resolved before the command runs, so the record stores the report's digest. `parent` is the previous record in the chain. A fit report must belong to the same candidate; citing `rally-v2-fit` on Rally v1 fails with `Fit report has a different subject`. Attachments are stored under their SHA-256 and rechecked whenever the chain is read.

## Reusing evidence

By default an observation depends on the whole export, so any GLB change makes it stale. `--depends-on part:ROLE` and `--depends-on mount:ROLE` narrow it to one occurrence. `compare` reports which observations still match:

```sh
botty-shop compare rally-v1 rally-v2
```

```json
{
  …
  "observations": [
    { "asset_inputs_match": false, "depends_on": ["export"], "scope": "car.engine", … },
    { "asset_inputs_match": false, "depends_on": ["export"], "scope": "WheelFL.fit", … },
    { "asset_inputs_match": true, "depends_on": ["part:WheelFL", "mount:WheelFL"], "scope": "WheelFL.fit", … }
  ],
  …
}
```

Rally v2 changed only the nose, so the local front-left measurement still matches. A match makes the observation eligible for reuse; a reviewer still records evidence and a decision on the new candidate.

A fit sample can be reused under a revised plan when the meshes and mounts it measured are unchanged. Copy `rally-fit.json` to `fit2.json`, set its `revision` to `rally-front-v3` and tighten the 21° lateral half-envelope `max` from 0.285 to 0.27. `--reuse` takes a sample digest or a fit report, here by its label:

```sh
botty-shop inspect-fit rally-v2 fit2.json --reuse rally-v2-fit
```

The new report passes under `rally-front-v3` with the earlier sample, `55b74e0…`. Street v1 has the same front wheel on a different body, and the plan measures ground clearance against the body, so reuse is refused there:

```sh
botty-shop inspect-fit street-v1 fit2.json --reuse rally-v2-fit
```

```text
Error: New measurement required for part:Body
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

From the checkout, run `botty-shop --project dusk init`, put the policy above in `dusk/botty.json` and work in `dusk`:

```sh
botty-shop propose rally --intent "Stock rally for the night track" --name night
botty-shop evidence night car.dusk artist "Car reads clearly at dusk" \
  --camera garage --lighting dusk --requirement night-1 --name garage-shot
botty-shop decide night car.dusk lea accept "Dusk review" --support garage-shot
```

```text
Error: Acceptance lacks applicable evidence or authority
```

The same error comes back when `artist` (no role) approves a chase capture, or `lea` approves her own. Two interpretations of one chase capture give `lea` something to accept:

```sh
botty-shop evidence night car.dusk artist "Car reads clearly at dusk" \
  --camera chase --lighting dusk --requirement night-1 --name chase-shot
botty-shop evidence night car.dusk one "Car reads clearly at dusk" \
  --camera chase --lighting dusk --requirement night-1 --source-observation chase-shot --name first-read
botty-shop evidence night car.dusk two "Car reads clearly at dusk" \
  --camera chase --lighting dusk --requirement night-1 --source-observation chase-shot --name second-read
botty-shop decide night car.dusk lea accept "Dusk review" --support first-read --support second-read
botty-shop coverage night
```

```json
{
  "candidate": "39cfad19cb0af91fc46a6c1c19b4cdf22acb52b56ebd2502236423c5ce6e4189",
  "scopes": [
    {
      "grounds": [
        { "camera": "chase", "lighting": "dusk", "observation": "5b82074…", "source": "5d15f61…", "status": "applicable", … },
        { "camera": "chase", "lighting": "dusk", "observation": "5f4aa4a…", "source": "5d15f61…", "status": "applicable", … }
      ],
      "requirement": { "approver_role": "quality", "camera": "chase", "independent": true, … },
      "scope": "car.dusk",
      "status": "covered"
    }
  ]
}
```

Both grounds rest on one capture. Withdrawing it retires both:

```sh
botty-shop withdraw night chase-shot artist "Capture came from another run"
botty-shop coverage night
```

The scope is now `"uncovered"` and both grounds are `"withdrawn"`. Publication is refused until an independent dusk capture supports a fresh decision. [Release gating](release.md) shows how `why` explains this state.
