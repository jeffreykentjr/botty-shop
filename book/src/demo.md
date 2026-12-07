# Five-minute demo

A supplier sends oversized tires for the Panel Van. Each one is a well-formed GLB that renders and turns in the engine, yet at 18° of steering lock it cuts 70 mm into the wheel arch above it, where the stock tire clears the arch by 68 mm. In this demo the fit inspection measures that overlap, the inspector rejects the trial, `publish` refuses it, and the van ships on its stock tires.

One script runs the whole flow in a fresh directory. Before the van, it releases a Street car and two Rally editions through engine and fit inspections. You then ask what shipped, replay a release after its rules change, and drive the cars.

## Install

The demo runs scripts from the repository, so it needs a checkout as well as the binary: Rust 1.89+, Node.js 22.12+ and Python 3.11+ ([Install](install.md) lists what each is for).

```sh
git clone https://github.com/jeffreykentjr/botty-shop
cd botty-shop
cargo install --locked --path .
```

Run the demo from the checkout; it writes its projects under `target/`.

## Run the showcase

```sh
python3 tools/showcase.py target/my-garage
```

```text
Released Street v1, Rally v1 and Rally v2 in target/my-garage.
Rejected the oversized tires on the Panel Van and released it on its stock tires in target/my-garage/van:
  botty-shop --project target/my-garage/van list candidates
```

The script:

1. Creates signing keys for its four signers, `showcase maker`, `engine rehearsal`, `fit inspector` and `track packager`, in your keys directory (`~/.config/botty-shop/keys` unless `BOTTY_SHOP_KEYS` names another), and keeps any it finds there. Every write is signed by one of them.
2. Installs the starter kit: three source GLBs, `street` and `rally` trims, and a policy requiring `WheelFL.fit` and `car.engine` inspections. It pins the four signers in `botty.json`: the maker as maker and release manager, the rehearsal and the fit inspector as inspectors, and the packager, who signs game package loads, as packager.
3. Confirms preflight refuses a wheel in the `Front` slot (`kind-mismatch`).
4. Proposes Street, stock Rally and Rally v2 with the supplier's revised nose, named `street`, `stock` and `sport-nose` so later commands can refer to them.
5. Tries to publish Street before inspection; the release is refused.
6. Records engine evidence from the Godot and Three.js captures in `evidence/inspections`, after confirming each capture matches the regenerated GLB, and measures each car against the Rally front fit plan.
7. Records a decision per requirement, publishes Street v1, Rally v1 and Rally v2, and attests each release with a signed in-toto statement ([Release attestations](provenance.md#release-attestations)).
8. Prepares the Coachworks Panel Van in `target/my-garage/van` with a policy requiring `car.clearance`, and trials the supplier's oversized tires on all four wheels; the inspector rejects the trial and `publish` refuses it.
9. Proposes the van again on its stock tires, measures 68 mm of clearance under every arch, accepts it and publishes `panel-van`.

![The Panel Van's front-left arch at 18° of lock: directly above the hub the stock tire clears it by 68 mm and the oversized tire cuts 70 mm into it.](figures/arch-contact.png)

[Inspection and evidence](inspection.md#worked-example-tires-that-hit-the-arch) measures both tires and shows how the gate holds the trial. Its [fit map](inspection.md#every-orderable-car-the-fit-map) then checks every van the catalog can sell at full steering lock and finds that the van's own stock front tires reach 20 mm into the arch's front edge.

## Ask what shipped

```sh
cd target/my-garage
botty-shop show rally-v2
```

```text
rally-v2   candidate 569217f (trim rally)
glb        .botty-shop/exports/rally-v2.glb  sha256 9471898
receipt    6e631bc
published  2026-12-05T22:34:00.476Z
change     Fit the supplier's revised nose
           baseline rally-v1; preserves Body, WheelRR
POSITION  PART          SOURCE
Body      body.rally@1  parts/rally-v1.glb node Body
Front     nose.sport@2  parts/rally-v2.glb node Front
WheelFL   wheel.fl@1    parts/rally-v1.glb node WheelFL
WheelFR   wheel.fr@1    parts/rally-v1.glb node WheelFR
WheelRL   wheel.rl@1    parts/rally-v1.glb node WheelRL
WheelRR   wheel.rr@1    parts/rally-v1.glb node WheelRR
REQUIREMENT  AT RELEASE  NOW     DECISION    GROUNDS
car.engine   accept      accept  rally-v2/3  rally-v2/engine
WheelFL.fit  accept      accept  rally-v2/5  rally-v2/fit
```

`show` prints the release record, with the decisions in force at release beside the decisions now. The change order names its baseline (Rally v1) and the occurrences it preserves. Candidate IDs and GLB digests are content hashes and will match your run; receipts, times and review records include timestamps and will differ.

Output shows each digest as a name, an edition or its first seven characters, and arguments that name a candidate or record accept any of those, a longer prefix or the full digest. `--json` prints the same result as JSON, and `--fields` picks values from it: `botty-shop show rally-v2 --fields sha256` prints the full GLB digest alone.

Which cars still use the stock nose?

```sh
botty-shop where-used nose.stock@1
```

```text
CANDIDATE  STATUS    LEVEL  PATH   ITEM          SOURCE
street-v1  released  1      Front  nose.stock@1  parts/rally-v1.glb
rally-v1   released  1      Front  nose.stock@1  parts/rally-v1.glb
```

`where-used` reads release records and the candidates still in review, so the answer holds after the catalog changes.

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
rally-v2/5  accept by showcase maker; 1 of 1 cited observation live
  note: Front wheel fits.
  rally-v2/fit  live, applicable, no dependents
    note: Front plan passes on the delivered GLB.
    if withdrawn: decision → needs-review, WheelFL.fit uncovered, gate closed, flags rally-v2
```

`rally-v2/5`, the fifth record in Rally v2's review, is the decision standing on that requirement; `rally-v2:WheelFL.fit` names it too. It rests on one live, applicable observation with no dependents (derived observations a withdrawal would also remove).

## Replay a release

Now change the policy and withdraw evidence, then ask what the release stood on. A command that records an author or observer [signs](model.md#signed-transactions) with that name's key, and the rest sign as `BOTTY_SHOP_SIGNER`. Sign as the showcase's maker, the release manager who may edit the policy, and require a side view under fit revision `fit-2`:

```sh
export BOTTY_SHOP_SIGNER="showcase maker"
botty-shop policy --condition WheelFL.fit.revision=fit-2 --condition WheelFL.fit.camera=side
```

```text
required      WheelFL.fit, car.engine
rule          publish needs a live accept decision on each requirement, citing a live observation that meets it
requirements  WheelFL.fit: camera side, revision fit-2
```

`policy` rewrites `botty.json` and logs the catalog it wrote. Then withdraw the fit observation, signed by `fit inspector`, and ask again:

```sh
botty-shop withdraw rally-v2/fit "fit inspector" "Capture came from another car"
botty-shop why rally-v2 WheelFL.fit
```

```text
recorded rally-v2/6 (#6): withdraws rally-v2/fit
rally-v2/5 on WheelFL.fit  accept → needs-review
flags rally-v2

WheelFL.fit on rally-v2: required, uncovered, evidence gate closed
rally-v2/5  accept by showcase maker, now needs-review; 0 of 1 cited observation live
  note: Front wheel fits.
  rally-v2/fit  withdrawn, outside the requirement, no dependents
    note: Front plan passes on the delivered GLB.
```

`--at-release` answers under the policy, review and concessions the release record froze, as before both changes:

```sh
botty-shop why rally-v2 WheelFL.fit --at-release
```

```text
WheelFL.fit on rally-v2: required, covered, evidence gate open; as released (receipt 6e631bc)
rally-v2/5  accept by showcase maker; 1 of 1 cited observation live
  note: Front wheel fits.
  rally-v2/fit  live, applicable, no dependents
    note: Front plan passes on the delivered GLB.
    if withdrawn: decision → needs-review, WheelFL.fit uncovered, gate closed, flags rally-v2
```

`verify` recomputes the release from its record, checks every record in the ledger against the transaction that wrote it, and checks every transaction's signature against the signers `botty.json` trusted at that point:

```sh
botty-shop verify rally-v2
```

```text
ledger    30 transactions, hash chain intact, 65 records match their logged digests
head      ad138bcabc301cde90a85399c48c49b6ea9188e72a8a9928da0baad2e13c05ee
signed    engine rehearsal 3 (key 22b1e29), fit inspector 4 (key 77c3419), showcase maker 23 (key affffb4), each trusted when it signed
catalog   signers or policy changed at tx:1 (init), tx:2 (trust), tx:3 (trust), tx:4 (trust), tx:29 (policy)
release   rally-v2 replays from receipt 6e631bc: 2 of 2 decisions match, gate open, 5 review records
attested  by showcase maker, envelope 26d200e, statement matches the ledger
verified  yes
```

`head` is the newest transaction's hash; `verify --head` with it later fails if the log was cut back ([Signed transactions](model.md#signed-transactions)). `log` shows what changed since:

```sh
botty-shop log --since rally-v2
```

```text
TX  HASH     TIME                      COMMAND   CHANNEL  SIGNER          RECORDS
28  80a3562  2026-12-05T22:34:00.497Z  attest    cli      showcase maker  attestation of rally-v2
29  0e7c6ab  2026-12-05T22:34:02.822Z  policy    cli      showcase maker  catalog 35c336b, policy changed
30  ad138bc  2026-12-05T22:34:02.848Z  withdraw  cli      fit inspector   withdrawal rally-v2/6 of rally-v2/fit
```

`why`, `history` and the other review and trace queries take `--as-of` with an edition, `tx:N` or a UTC time; `why rally-v2 WheelFL.fit --as-of rally-v2` prints the original answer, and with `--json` it matches byte for byte.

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

`why` gives the rejection, its note and the measurement behind it:

```sh
botty-shop why oversize-trial car.clearance
```

```text
car.clearance on oversize-trial: required, uncovered, evidence gate closed
oversize-trial/3  reject by showcase maker; 1 of 1 cited observation live
  note: The oversized tires overlap the wheel arches.
  oversize-trial/clearance  live, applicable, no dependents
    note: Each tire overlaps its arch by 70 mm.
    fit report d9201ba
      FAILED                          VALUE  MIN    MAX
      Front-left arch clearance (m)   -0.07  0.025  0.12
      Front-right arch clearance (m)  -0.07  0.025  0.12
      Rear-left arch clearance (m)    -0.07  0.025  0.12
      Rear-right arch clearance (m)   -0.07  0.025  0.12
    if withdrawn: decision → needs-review, car.clearance uncovered, gate closed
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

## Drive the cars

```sh
cd ../../..
python3 tools/drive.py
```

Open `http://127.0.0.1:8040/` (or `--port N`) and choose an edition. W/S accelerate and reverse, A/D steer, P repaints, R resets; touch controls are on screen. The server checks each GLB against its release digest before serving, and the bundle runs offline.

![Every released edition in the garage](figures/fleet.webp)

In `http://127.0.0.1:8040/garage`, choose **Rally V1**, select **Front** and set **Compare with** to Rally V2 to see both noses under one camera.

![Rally v1 and v2 with their noses installed. The lower row isolates nose.stock@1 and nose.sport@2 from the same released cars.](figures/matched-noses.png)

<video controls preload="metadata" width="100%"><source src="figures/rally-swap.webm" type="video/webm"></video>

To drive an edition from your own project:

```sh
python3 tools/drive.py --project target/my-garage --edition rally-v2
```

In Godot 4.7, run [`demos/godot/track/project.godot`](https://github.com/jeffreykentjr/botty-shop/blob/main/demos/godot/track/project.godot); Rally v2 is the default car and arrow keys drive.

## Build a car and lap the test loop

The build-and-drive page assembles a car from the released Coachworks parts and takes it round a small test loop. It is a static site in `demos/showcase/site/`:

```sh
python3 tools/drive.py --showcase
```

```text
Open http://127.0.0.1:8040/
```

Up and down pick a slot, left and right change the part, Enter drives. Try the supplier's oversize tires on the Panel Van: the page refuses them with the same 70 mm overlap the clearance inspection reports, and the van keeps its tires. On the loop, W A S D or the arrows drive, Space slides, R resets and Esc returns to the garage; a gamepad works too. The site has no server side, so any static host serves it from any path.

## Fit a part from the shelf

At `http://127.0.0.1:8040/shelf`, pick **Panel Van**, open **Racks & cargo** and choose the extension ladder. **Explode assembly** shows the mount; the URL restores the trial.

![Exploded Panel Van with a trial ladder fitted](figures/van-exploded.png)

To release it, prepare the Coachworks kit, pin yourself as its first signer and propose the change at `Equipment__Cargo`, the roof fitting:

```sh
python3 tools/coachworks.py prepare panel-van target/my-van
cd target/my-van
botty-shop trust "showcase maker" --role release-manager
botty-shop propose panel-van --set Equipment__Cargo=cargo.extension-ladder@1 --name ladder
botty-shop publish ladder ladder-van
botty-shop where-used cargo.extension-ladder@1
```

```text
SIGNER          PUBLIC KEY        ROLES
showcase maker  affffb4919ed4da6  release-manager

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
receipt    90dc0e3 after ledger tx 2
no decisions

CANDIDATE   STATUS    LEVEL  PATH             ITEM                      SOURCE
ladder-van  released  1      Equipment        equipment.panel-van@1     assembly
ladder-van  released  2      Equipment/Cargo  cargo.extension-ladder@1  parts/cargo-extension-ladder.glb
```

A prepared catalog pins no signers, so the first `trust` pins its own signer. Coachworks kits require no inspections, so a valid candidate publishes directly. Every chassis takes the same shelf of rims, tires, axles, front fittings, lamps, wings and cargo; [`kits/coachworks/README.md`](https://github.com/jeffreykentjr/botty-shop/blob/main/kits/coachworks/README.md) describes the kit.

![Twelve released Coachworks cars with their fitted equipment](figures/shelf-bodies.webp)

Next, [Core model](model.md) defines the records this run created.
