# Inspection and evidence

A GLB can be well formed, load in two engines and still be wrong. Inspection measures the actual file, records who observed what by which method, and stores the result where the [release gate](release.md) reads it. [Standard terms](intro.md#standard-terms) defines requirements, evidence and decisions.

For dimensional checks, a **fit plan** is a revisioned list of measured characteristics with inclusive limits. `inspect-fit` decodes the candidate's GLB, measures each characteristic in chassis coordinates and stores a report that an observation can cite.

## Worked example: tires that hit the arch

![Panel Van at 18° of steering lock. The stock tire clears the arch by 68 mm directly above the hub. The oversized tire overlaps it by 70 mm at the same point.](figures/arch-contact.png)

**Before you start:** run from the checkout after the [demo](demo.md), signing as its maker (`export BOTTY_SHOP_SIGNER="showcase maker"`).

The oversized tire renders and turns, and cuts 70 mm into every wheel arch. The supplier offers the Panel Van's herringbone tire in two larger sizes with the same bead and width: `tire.plus-size@1` raises the sidewall by 53 mm and `tire.oversize@1` by 138 mm. `tools/coachworks.py prepare` offers both alongside the shelf parts and writes `clearance.json`, a plan that measures each tire against the arch above its hub. Propose the van on its stock tires and on the oversized set, and measure both:

```sh
python3 tools/coachworks.py prepare panel-van arch
cd arch
botty-shop trust "showcase maker" --role release-manager
botty-shop propose panel-van --name stock-tires
botty-shop propose panel-van --name oversize-trial \
  --set WheelFL__Tire=tire.oversize@1 --set WheelFR__Tire=tire.oversize@1 \
  --set WheelRL__Tire=tire.oversize@1 --set WheelRR__Tire=tire.oversize@1
botty-shop inspect-fit stock-tires clearance.json
botty-shop inspect-fit oversize-trial clearance.json
```

`--name` names each candidate, so later commands use the name instead of its digest. The two reports:

```text
stock-tires  plan panel-van-clearance@1 (7613e2c)  sample 5efef64  pass
report a5fdfa8
STATUS  CHARACTERISTIC                  VALUE  MIN    MAX
pass    Front-left arch clearance (m)   0.068  0.025  0.12
pass    Front-right arch clearance (m)  0.068  0.025  0.12
pass    Rear-left arch clearance (m)    0.068  0.025  0.12
pass    Rear-right arch clearance (m)   0.068  0.025  0.12

oversize-trial  plan panel-van-clearance@1 (7613e2c)  sample 6bf944e  fail
report 52202e9
STATUS  CHARACTERISTIC                  VALUE  MIN    MAX
fail    Front-left arch clearance (m)   -0.07  0.025  0.12
fail    Front-right arch clearance (m)  -0.07  0.025  0.12
fail    Rear-left arch clearance (m)    -0.07  0.025  0.12
fail    Rear-right arch clearance (m)   -0.07  0.025  0.12
```

The arch underside sits 474 mm above each hub. The stock tire's top is 406 mm above it, 68 mm clear; the oversized tire's top is at 544 mm, a 70 mm overlap. Every corner reports the same. Both reports are stored; `--status fail` keeps only the failing rows, and `--json` prints the full report with the raw sample digest and the unrounded values.

To see the contact in 3D, stage both cars and check them at 18° of lock in Blender:

```sh
botty-shop stage stock-tires --to stock.glb
botty-shop stage oversize-trial --to oversize.glb
blender -b --factory-startup -P ../tools/coachworks/arch_probe.py -- stock.glb
blender -b --factory-startup -P ../tools/coachworks/arch_probe.py -- oversize.glb
```

`stage --to` writes an immutable copy of the candidate's GLB inside the project and prints its path. After Blender's import log, each probe prints one line:

```text
stock.glb: 0 intersecting triangle pairs at 18° lock; arch 474 mm, tire 406 mm above the hub: 68 mm clearance
oversize.glb: 441 intersecting triangle pairs at 18° lock; arch 474 mm, tire 544 mm above the hub: 70 mm overlap
```

The shop's measurement on the composed GLB and Blender's section agree. [`tools/coachworks/arch_plate.py`](https://github.com/jeffreykentjr/botty-shop/blob/main/tools/coachworks/arch_plate.py) reruns both cars and redraws the figure.

The plus-size tire clears the arch by 15 mm at rest, short of the plan's 25 mm minimum, and Blender finds 216 intersecting triangle pairs on it at full lock. The margin is there for steering and suspension travel. [Nonconformance](nonconformance.md#concession) ships it to a static garage preview under a concession.

## Every orderable car: the fit map

The plan measures the cars someone proposed, straight ahead. The catalog lets anyone order any tire on any hub with any nose, about 5.6 × 10¹⁸ Panel Vans, and the game steers the front wheels up to 0.36 rad. `fit-map` checks all of them at once:

```sh
botty-shop fit-map --replay
```

```text
orderable  5.564e18 cars
fitting    1.010e18 (18.2%)
base car   clashes

BASE CAR       PART                AGAINST           CLEARANCE
WheelFL__Tire  tire.herringbone@1  body.panel-van@1  -20.4 mm
WheelFR__Tire  tire.herringbone@1  body.panel-van@1  -20.4 mm

NEVER FITS            AT           BEST CLEARANCE
tire.block-trial@1    FL FR        -21.6 mm
tire.diamond@1        FL FR        -14.8 mm
tire.herringbone@1    FL FR        -20.4 mm
tire.oversize@1       FL FR RL RR  -130.1 mm
tire.plus-size@1      FL FR RL RR  -45.2 mm
...

12 orders would put a wheel assembly on another hub

36 exclusion rules would close the offer (fit-map --write-rules)

REPLAY                                            HUB      PREDICTED  INTERSECTING PAIRS  AGREES
base car                                          WheelFL  -20.4 mm   10                  yes
base car                                          WheelRL  7.7 mm     0                   yes
tire.oversize@1                                   WheelFR  -158.4 mm  310                 yes
front.billet@1, tire.paddle@1, tire.center-rib@1  WheelFL  5.5 mm     0                   yes
```

The van's own herringbone tire clears the arch by 68 mm above the hub, and at full lock its shoulder reaches 20 mm into the arch's front edge.

**How it counts.** Wheels are the only parts that move, and a spinning wheel can only reach the body and the parts fitted near its hub. `fit-map` measures each rim and tire once, as the largest radius it sweeps in each 2 mm lateral band, and each nearby obstacle once per hub, as its smallest radius in each band through the steering lock and travel in the catalog's `motion`. Steering moves a point on a circle about the vertical axis, so the worst angle in a band has a closed form and no angle is sampled. Once the body and nose are chosen, every hub's rim and tire choices are independent, so the fitting cars are a sum of products rather than a search. Every product and sum is checked, so each count is exact or refused with `The catalog builds more cars than the fit map can count`. The same pass gives each option's best clearance and a witness car.

**Checked independently.** `--replay` rebuilds the base car, the deepest clash and the tightest fit through the composer and counts intersecting triangle pairs with the wheel posed as the game poses it. A prediction the replay contradicts is a `replay-divergence` finding. Across all twelve Coachworks bodies, 68 of 68 replays agree ([`evidence/fitmap.json`](https://github.com/jeffreykentjr/botty-shop/blob/main/evidence/fitmap.json), from `tools/fit_fleet.py --replay`).

**Closing the offer.** Each clash becomes an option rule, `Body=body.panel-van@1 excludes WheelFL__Tire=tire.herringbone@1`. After `fit-map --write-rules` every orderable van fits, and `check` refuses the base car until its front tires change:

```text
Error: Preflight found 2 violations
  [excluded-option] rules.no-tire.herringbone@1-at-WheelFL__Tire-with-body.panel-van@1: Option rule no-tire.herringbone@1-at-WheelFL__Tire-with-body.panel-van@1: Body=body.panel-van@1 excludes WheelFL__Tire=tire.herringbone@1
  [excluded-option] rules.no-tire.herringbone@1-at-WheelFR__Tire-with-body.panel-van@1: Option rule no-tire.herringbone@1-at-WheelFR__Tire-with-body.panel-van@1: Body=body.panel-van@1 excludes WheelFR__Tire=tire.herringbone@1
```

The same pass reports trims that no longer resolve and rules that name a position or part the catalog lacks, so a rule with a typo is caught instead of silently never firing.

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

The showcase measured each Rally edition against [`kit/inspection/rally-fit.json`](https://github.com/jeffreykentjr/botty-shop/blob/main/kit/inspection/rally-fit.json), which checks rolling radius, ground clearance, axle alignment and the swept envelope of the front-left wheel, and cited each report from its fit observation. Run the plan again in `target/my-garage` against Rally v2:

```sh
cd ../target/my-garage
botty-shop inspect-fit rally-v2 rally-fit.json
```

```text
rally-v2  plan rally-front-v2 (f89aa39)  sample 55b74e0  pass
report cce88af
STATUS  CHARACTERISTIC                                     VALUE  MIN   MAX
pass    Front rolling radius (m)                           0.42   0.4   0.44
pass    Body ground clearance on front tire (m)            0.315  0.28  0.36
pass    Angular deviation from chassis axle (deg)          0      0     1
pass    Lateral half-envelope at 21 degrees lock (m)       0.268  0     0.285
pass    Vertical envelope including 50 mm bump travel (m)  0.47   0     0.49
```

Measurement is deterministic, so this is the report the showcase stored. It keeps the plan digest, method, raw coordinate sample and limits, so any finding can be recomputed. `list reports --candidate rally-v2` lists a candidate's stored reports.

## Recording evidence

`evidence CANDIDATE REQUIREMENT OBSERVER NOTE` appends an observation to the review chain. Options record method, engine, camera, lighting, attachment, requirement revision, fit report or package load, and input dependencies. Cite Rally v1's fit report and narrow the observation to the front-left wheel:

```sh
botty-shop evidence rally-v1 WheelFL.fit inspector "Front wheel measured in place" \
  --method "inspect-fit rally-front-v2" --fit-report rally-v1 \
  --depends-on part:WheelFL --depends-on mount:WheelFL --label hub
botty-shop show rally-v1/hub
```

```text
recorded rally-v1/hub (#6): WheelFL.fit observation by inspector, fit report 6c7d3e2

rally-v1/hub  observation #6 on rally-v1, live
scope         WheelFL.fit
by            inspector
note          Front wheel measured in place
method        inspect-fit rally-front-v2
parent        rally-v1/5
fit report    6c7d3e2
id            eb44a7c
```

`--fit-report rally-v1` names the candidate's one report on the observation's scope; a report prefix works too. Handles are resolved before the command runs, so the record stores the report's digest. `parent` is the previous record in the chain. A fit report must belong to the same candidate:

```text
Error: Fit report cce88af measures WheelFL.fit on rally-v2, not WheelFL.fit on rally-v1
```

Attachments are stored under their SHA-256 and rechecked whenever the chain is read.

## Reusing evidence

By default an observation depends on the whole export, so any GLB change makes it stale. `--depends-on part:ROLE` and `--depends-on mount:ROLE` narrow it to one occurrence. `compare` reports which observations still match:

```sh
botty-shop compare rally-v1 rally-v2
```

```text
changed inputs  export, part:Front
POSITION  BEFORE        AFTER
Front     nose.stock@1  nose.sport@2
OBSERVATION      SCOPE        DEPENDS ON                   INPUTS MATCH
rally-v1/engine  car.engine   export                       no
rally-v1/fit     WheelFL.fit  export                       no
rally-v1/hub     WheelFL.fit  part:WheelFL, mount:WheelFL  yes
```

Rally v2 changed only the nose, so the local front-left measurement still matches. A match makes the observation eligible for reuse; a reviewer still records evidence and a decision on the new candidate.

A fit sample can be reused under a revised plan when the meshes and mounts it measured are unchanged. Copy `rally-fit.json` to `fit2.json`, set its `revision` to `rally-front-v3` and tighten the 21° lateral half-envelope `max` from 0.285 to 0.27. `--reuse` takes a sample digest, a fit report or a candidate whose report holds the sample:

```sh
botty-shop inspect-fit rally-v2 fit2.json --reuse rally-v2
```

```text
rally-v2  plan rally-front-v3 (3afb667)  sample 55b74e0 (reused)  pass
report 4a6679a
STATUS  CHARACTERISTIC                                     VALUE  MIN   MAX
pass    Front rolling radius (m)                           0.42   0.4   0.44
pass    Body ground clearance on front tire (m)            0.315  0.28  0.36
pass    Angular deviation from chassis axle (deg)          0      0     1
pass    Lateral half-envelope at 21 degrees lock (m)       0.268  0     0.27
pass    Vertical envelope including 50 mm bump travel (m)  0.47   0     0.49
```

Street v1 has the same front wheel on a different body, and the plan measures ground clearance against the body, so reuse is refused there:

```sh
botty-shop inspect-fit street-v1 fit2.json --reuse rally-v2
```

```text
Error: New measurement required for part:Body
```

With `--json` the refusal is `{"code": "new-measurement-required", "input": "part:Body", …}`.

## Requirement conditions

A policy can attach conditions to a requirement. This one requires a chase-camera view at dusk under revision `night-1`, approved by an independent `quality` reviewer. A requirement can also pin a fit-plan digest (`fit_plan`) or require a registered package load (`loaded`). These requirements are gated like `required`. An interpretation cites its capture with `--source-observation`, and view and lighting must agree along the source chain, so a caption on a garage photo cannot satisfy a dusk requirement.

**Before you start:** this continues from [Change control](change.md), which made the `artist` key. From the checkout, start a project, make keys for two more observers and `lea` beside the artist's from [Change control](change.md), and pin them, with `lea` as the quality reviewer:

```sh
botty-shop --project dusk init
cd dusk
botty-shop key new one two lea
botty-shop trust artist one two
botty-shop trust lea --role quality
```

```text
catalog  botty.json
trims    street, rally

ffca452536da1c65ace638060bec3688c607f3337b39785d5e4cb1a382806dd1  one
63b241dbf6b0527d3229ec07c30a88098b6ad1a216d96d8ef732786505bbfca2  two
9059f1897118de5892dd7dd5e63c0c2cfd3bf0f5c219a0bd80dab677eeede8aa  lea

SIGNER          PUBLIC KEY        ROLES
artist          60b4c27e04274a1b  -
one             ffca452536da1c65  -
showcase maker  427d7e3b564ff54c  release-manager
two             63b241dbf6b0527d  -

SIGNER          PUBLIC KEY        ROLES
artist          60b4c27e04274a1b  -
lea             9059f1897118de58  quality
one             ffca452536da1c65  -
showcase maker  427d7e3b564ff54c  release-manager
two             63b241dbf6b0527d  -
```

Then set the requirement:

```sh
botty-shop policy --unrequire WheelFL.fit --unrequire car.engine \
  --condition car.dusk.revision=night-1 --condition car.dusk.camera=chase \
  --condition car.dusk.lighting=dusk --condition car.dusk.approver_role=quality \
  --condition car.dusk.independent=true
```

```text
required      -
rule          publish needs a live accept decision on each requirement, citing a live observation that meets it
requirements  car.dusk: approver_role quality, camera chase, independent yes, lighting dusk, revision night-1
```

A garage photo does not meet it:

```sh
botty-shop propose rally --intent "Stock rally for the night track" --name night
botty-shop evidence night car.dusk artist "Car reads clearly at dusk" \
  --camera garage --lighting dusk --requirement night-1 --label garage-shot
botty-shop decide night car.dusk lea accept "Dusk review" --support garage-shot
```

```text
Error: Acceptance lacks applicable evidence or authority for car.dusk
  night/garage-shot: camera garage, needs chase
```

Nor does a chase capture approved by `artist`, who has no role and took it, or one `lea` approves of her own. Two interpretations of one chase capture give `lea` something to accept:

```sh
botty-shop evidence night car.dusk artist "Car reads clearly at dusk" \
  --camera chase --lighting dusk --requirement night-1 --label chase-shot
botty-shop evidence night car.dusk one "Car reads clearly at dusk" \
  --camera chase --lighting dusk --requirement night-1 --source-observation chase-shot --label first-read
botty-shop evidence night car.dusk two "Car reads clearly at dusk" \
  --camera chase --lighting dusk --requirement night-1 --source-observation chase-shot --label second-read
botty-shop decide night car.dusk lea accept "Dusk review" --support first-read --support second-read
botty-shop coverage night
```

```text
recorded night/chase-shot (#3): car.dusk observation by artist
recorded night/first-read (#4): car.dusk observation by one, from night/chase-shot
recorded night/second-read (#5): car.dusk observation by two, from night/chase-shot
recorded night/6 (#6): accept car.dusk by lea, citing night/first-read, night/second-read

REQUIREMENT  STATUS   GROUNDS
car.dusk     covered  night/first-read ← night/chase-shot, night/second-read ← night/chase-shot (applicable)
```

Both grounds rest on one capture. Withdrawing it retires both:

```sh
botty-shop withdraw night/chase-shot artist "Capture came from another run"
botty-shop coverage night
```

```text
recorded night/7 (#7): withdraws night/chase-shot
night/6 on car.dusk  accept → needs-review

REQUIREMENT  STATUS     GROUNDS
car.dusk     uncovered  night/first-read ← night/chase-shot, night/second-read ← night/chase-shot (withdrawn)
```

Publication is refused until an independent dusk capture supports a fresh decision. [Release gating](release.md) shows how `why` explains this state.
