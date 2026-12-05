# Five-minute demo

One script runs the whole flow in a fresh directory: a Rally change order released through engine and fit inspections, then a supplier's oversized tires refused on the Panel Van before it ships on its stock tires. You then query the releases, replay one after its rules change, and drive the cars.

## Install

Requires stable Rust, Node.js 22.12+ or 24 and Python 3.11+. From the checkout:

```sh
cargo install --locked --path .
```

The executable embeds the starter kit, catalog schema and the geometry worker that Node runs to compose and measure each GLB.

## Run the showcase

```sh
python3 tools/showcase.py my-garage
```

```text
Released Street v1, Rally v1 and Rally v2. Rejected the oversized tires on the Panel Van and released it on its stock tires.
```

The script:

1. Installs the starter kit: three source GLBs, `street` and `rally` trims, and a policy requiring `WheelFL.fit` and `car.engine` inspections.
2. Confirms preflight refuses a wheel in the `Front` slot (`kind-mismatch`).
3. Proposes Street, stock Rally and Rally v2 with the supplier's revised nose, named `street`, `stock` and `sport-nose` so later commands can refer to them.
4. Tries to publish Street before inspection; the release is refused.
5. Records engine evidence from the Godot and Three.js captures in `evidence/inspections`, after confirming each capture matches the regenerated GLB, and measures each car against the Rally front fit plan.
6. Records a decision per requirement and publishes Street v1, Rally v1 and Rally v2.
7. Prepares the Coachworks Panel Van in `my-garage/van` with a policy requiring `car.clearance`, and trials the supplier's oversized tires on all four wheels. Each tire overlaps its arch by 70 mm; the trial is rejected and refused at publication.
8. Proposes the van again on its stock tires, measures 68 mm of clearance under every arch, accepts it and publishes `panel-van`.

![The Panel Van's front-left arch at 18° of lock: the stock tire clears it by 68 mm, the oversized tire cuts 70 mm into it.](figures/arch-contact.png)

The oversized tire renders and turns in any engine. The clearance measurement on the composed GLB catches the overlap and the gate holds the trial.

## Ask what shipped

```sh
cd my-garage
botty-shop show rally-v2
```

```text
rally-v2  candidate 569217f (trim rally)
glb       .botty-shop/exports/rally-v2.glb  sha256 9471898
receipt   53dbbf6
change    Fit the supplier's revised nose
          baseline rally-v1; preserves Body, WheelRR
REQUIREMENT  AT RELEASE  NOW
car.engine   accept      accept
WheelFL.fit  accept      accept
```

This is the release record: candidate, GLB digest, change order, and the decisions in force at release beside the decisions now. The change order names its baseline (Rally v1) and the occurrences it preserves. Candidate IDs and GLB digests are content hashes and will match your run; receipts and review records include timestamps and will differ.

Output shows each digest as a name, an edition or its first seven characters, and arguments that name a candidate or record accept any of those, a longer prefix or the full digest. `--json` prints the same result as JSON, and `--fields` picks values from it: `botty-shop show rally-v2 --fields sha256` prints the full GLB digest alone.

Which released cars still use the stock nose?

```sh
botty-shop where-used nose.stock@1
```

```text
EDITION    PATH   SOURCE
rally-v1   Front  parts/rally-v1.glb
street-v1  Front  parts/rally-v1.glb
```

`where-used` reads release records, so the answer holds after the catalog changes.

What changed between Rally v1 and v2, and can v1's inspections be reused?

```sh
botty-shop compare rally-v1 rally-v2
```

```text
changed inputs  export, part:Front
POSITION  BEFORE        AFTER
Front     nose.stock@1  nose.sport@2
OBSERVATION      SCOPE        DEPENDS ON  INPUTS MATCH
rally-v1/engine  car.engine   export      no
rally-v1/fit     WheelFL.fit  export      no
```

Only the front changed, but v1's observations cover the whole exported file, so Rally v2 needed its own inspections. `rally-v1/engine` is the observation the showcase labeled `engine` in Rally v1's review.

Why is Rally v2's wheel fit accepted, and what would a withdrawal do?

```sh
botty-shop why rally-v2 WheelFL.fit
```

```text
WheelFL.fit on rally-v2: required, covered, evidence gate open
rally-v2:WheelFL.fit  accept by showcase maker; 1 of 1 cited observation live
  rally-v2/fit  live, applicable, no dependents
    if withdrawn: decision → needs-review, WheelFL.fit uncovered, gate closed, flags rally-v2
```

`rally-v2:WheelFL.fit` is the decision standing on that requirement. It rests on one live, applicable observation with no dependents (derived observations a withdrawal would also remove). Withdrawing it returns the decision to review, uncovers the requirement, closes the gate and flags released Rally v2. [Release gating](release.md) walks the gate by hand, including a post-release withdrawal.

## Replay a release

Rules and evidence keep changing after a release. Require a side view under fit revision `fit-2`:

```sh
botty-shop policy --condition WheelFL.fit.revision=fit-2 --condition WheelFL.fit.camera=side
```

```text
required      WheelFL.fit, car.engine
requirements  WheelFL.fit: camera side, revision fit-2
```

`policy` rewrites `botty.json` and logs the catalog it wrote. Then withdraw the fit observation and ask again:

```sh
botty-shop withdraw rally-v2/fit "fit inspector" "Capture came from another car"
botty-shop why rally-v2 WheelFL.fit
```

```text
recorded rally-v2/6 (#6): withdraws rally-v2/fit
rally-v2:WheelFL.fit  accept → needs-review
flags rally-v2

WheelFL.fit on rally-v2: required, uncovered, evidence gate closed
rally-v2:WheelFL.fit  accept by showcase maker, now needs-review; 0 of 1 cited observation live
  rally-v2/fit  withdrawn, outside the requirement, no dependents
```

The withdrawal reports the decision it flipped and the released edition it affects. The observation is withdrawn and no longer meets the requirement. `--at-release` answers under the policy, review and concessions the release record froze:

```sh
botty-shop why rally-v2 WheelFL.fit --at-release
```

```text
WheelFL.fit on rally-v2: required, covered, evidence gate open; as released (receipt 53dbbf6)
rally-v2:WheelFL.fit  accept by showcase maker; 1 of 1 cited observation live
  rally-v2/fit  live, applicable, no dependents
    if withdrawn: decision → needs-review, WheelFL.fit uncovered, gate closed, flags rally-v2
```

That is the answer from before both changes. `verify` recomputes the release from its record and checks every record in the ledger against the transaction that wrote it:

```sh
botty-shop verify rally-v2
```

```text
ledger    24 transactions, hash chain intact, 56 records match their logged digests
release   rally-v2 replays from receipt 53dbbf6: 2 of 2 decisions match, gate open, 5 review records
verified  yes
```

The gate opens again on the frozen review and each decision replays as recorded. `log` shows what changed since:

```sh
botty-shop log --since rally-v2
```

```text
TX  TIME                      COMMAND   CHANNEL  CATALOG  WRITES
23  2026-12-05T14:59:05.828Z  policy    cli      78eadb3  catalogs 1
24  2026-12-05T14:59:05.854Z  withdraw  cli      78eadb3  events 1, heads 1
```

The policy edit stored the new catalog; the withdrawal ran under it. `why`, `history` and the other review and trace queries take `--as-of` with an edition, `tx:N` or a UTC time; `why rally-v2 WheelFL.fit --as-of rally-v2` prints the original answer, and with `--json` it matches byte for byte. [Core model](model.md#the-transaction-log) describes the log.

## Ask why the tire trial was refused

The van has its own project and ledger:

```sh
cd van
botty-shop list candidates
```

```text
CANDIDATE  NAMES           TRIM       STATUS    EDITIONS   INTENT
d161e87    oversize-trial  panel-van  rejected  -          Trial the supplier's oversized tires
2038670    stock-tires     panel-van  released  panel-van  Return to the stock herringbone tires
```

The trial still holds the rejection:

```sh
botty-shop publish oversize-trial trial-van
```

```text
Error: Release blocked
  open decision oversize-trial/3 on car.clearance (reject)
  required inspections without a live accepted decision: car.clearance
```

The released van differs from the trial only in its tires:

```sh
botty-shop compare oversize-trial panel-van
```

```text
changed inputs  export, part:WheelFL__Tire, part:WheelFR__Tire, part:WheelRL__Tire, part:WheelRR__Tire
POSITION       BEFORE           AFTER
WheelFL__Tire  tire.oversize@1  tire.herringbone@1
WheelFR__Tire  tire.oversize@1  tire.herringbone@1
WheelRL__Tire  tire.oversize@1  tire.herringbone@1
WheelRR__Tire  tire.oversize@1  tire.herringbone@1
OBSERVATION               SCOPE          DEPENDS ON  INPUTS MATCH
oversize-trial/clearance  car.clearance  export      no
```

[Inspection and evidence](inspection.md) measures both tire sizes step by step.

## Drive the cars

```sh
cd ../..
python3 tools/drive.py
```

Open <http://127.0.0.1:8040/> (or `--port N`) and choose an edition. W/S accelerate and reverse, A/D steer, P repaints, R resets; touch controls are on screen. The server checks each GLB against its release digest before serving, and the bundle runs offline.

![Every released edition in the garage](figures/fleet.webp)

In <http://127.0.0.1:8040/garage>, choose **Rally V1**, select **Front** and set **Compare with** to Rally V2 to see both noses under one camera.

![Rally v1 and v2 with their noses installed. The lower row isolates nose.stock@1 and nose.sport@2 from the same released cars.](figures/matched-noses.png)

<video controls preload="metadata" width="100%"><source src="figures/rally-swap.webm" type="video/webm"></video>

To drive an edition from your own project:

```sh
python3 tools/drive.py --project my-garage --edition rally-v2
```

In Godot 4.7, run `demos/godot/track/project.godot`; Rally v2 is the default car and arrow keys drive.

## Fit a part from the shelf

At <http://127.0.0.1:8040/shelf>, pick **Panel Van**, open **Racks & cargo** and choose the extension ladder. **Explode assembly** shows the mount; the URL restores the trial.

![Exploded Panel Van with a trial ladder fitted](figures/van-exploded.png)

To release it, prepare the Coachworks kit and propose the change at `Equipment__Cargo`, the roof fitting:

```sh
python3 tools/coachworks.py prepare panel-van my-van
cd my-van
botty-shop propose panel-van --set Equipment__Cargo=cargo.extension-ladder@1 --name ladder
botty-shop publish ladder ladder-van
botty-shop where-used cargo.extension-ladder@1
```

```text
stored ladder (trim panel-van)
candidate   ff484a0
sha256      7a15c80 (213608 bytes)
validation  0 errors, 0 warnings (Khronos glTF Validator 2.0.0-dev.3.10)
POSITION              PART
Body                  body.panel-van@1
Equipment__Cargo      cargo.extension-ladder@1
…

edition    ladder-van
candidate  ff484a0, trim panel-van
glb        .botty-shop/exports/ladder-van.glb
sha256     7a15c80
receipt    9ee0bfc after ledger tx 1
no decisions

EDITION     PATH             SOURCE
ladder-van  Equipment/Cargo  parts/cargo-extension-ladder.glb
```

Coachworks kits require no inspections, so a valid candidate publishes directly. Every chassis takes the same shelf of rims, tires, axles, front fittings, lamps, wings and cargo; `kits/coachworks/README.md` describes the kit.

![Twelve released Coachworks cars with their fitted equipment](figures/shelf-bodies.webp)

Next, [Core model](model.md) defines the records this run created.
