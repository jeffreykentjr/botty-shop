# Five-minute demo

One script runs the whole flow in a fresh directory: a Rally change order released through engine and fit inspections, then a supplier's oversized tires refused on the Panel Van before it ships on its stock tires. You then query the releases and drive the cars.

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
3. Proposes Street, stock Rally and Rally v2 with the supplier's revised nose, labeled `street`, `stock` and `sport-nose` so later commands can name them.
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
botty-shop history rally-v2
```

```json
{
  "at_release": {
    "bom": {
      …
      "work_order": {
        "baseline": "b7f3eae20f7371cba21ec80582571f096c44ac93a369e1abab894cd9fd1a3b79",
        "intent": "Fit the supplier's revised nose",
        "preserve": ["Body", "WheelRR"]
      }
    },
    "candidate": "569217ffaa3b69116c157af05db4b005554d45d399e7c2dc2a82090cab7ea388",
    "dispositions": [
      { "id": "4cd003d…", "scope": "car.engine", "status": "accept" },
      { "id": "dc197cf…", "scope": "WheelFL.fit", "status": "accept" }
    ],
    "edition": "rally-v2",
    "glb": ".botty-shop/exports/rally-v2.glb",
    …
    "sha256": "947189850d448dd03ec6b971627f135875c4a53e7d760ee32e3db57bb5305723"
  },
  …
}
```

`at_release` is the release record: candidate, GLB digest, change order and the decisions in force at release. The change order names its baseline (stock Rally) and the occurrences it preserves. Candidate IDs and GLB digests are content hashes and will match your run; review-event and decision IDs include timestamps and will differ. The rest of the output is the candidate's current review chain.

Which released cars still use the stock nose?

```sh
botty-shop where-used nose.stock@1
```

```json
{
  "part": "nose.stock@1",
  "uses": [
    { "candidate": "b7f3eae…", "edition": "rally-v1", "path": ["Front"], "role": "Front", … },
    { "candidate": "9e82c51…", "edition": "street-v1", "path": ["Front"], "role": "Front", … }
  ]
}
```

`where-used` reads release records, so the answer holds after the catalog changes.

What changed between Rally v1 and v2, and can v1's inspections be reused?

```sh
botty-shop compare rally-v1 rally-v2
```

```json
{
  …
  "changed": ["export", "part:Front"],
  "observations": [
    { "asset_inputs_match": false, "depends_on": ["export"], "scope": "car.engine", … },
    { "asset_inputs_match": false, "depends_on": ["export"], "scope": "WheelFL.fit", … }
  ],
  "selections": [
    { "after": "nose.sport@2", "before": "nose.stock@1", "role": "Front" }
  ]
}
```

Only the front changed, but v1's observations cover the whole exported file, so Rally v2 needed its own inspections.

Why is Rally v2's wheel fit accepted, and what would a withdrawal do? (Hashes shortened.)

```sh
botty-shop why rally-v2 WheelFL.fit
```

```json
{
  "candidate": "569217f…",
  "covered": true,
  "decisions": [{
    "author": "showcase maker",
    "cited": [{
      "applicable": true, "dependents": [],
      "if_withdrawn": {
        "decisions": [{ "decision": "dc197cf…", "from": "accept", "scope": "WheelFL.fit", "to": "needs-review" }],
        "editions": ["rally-v2"],
        "evidence_gate_open": false,
        "requirement_covered": false
      },
      "live": true, "observation": "0fc2c53…", "source": null
    }],
    "decision": "dc197cf…", "live_support": ["0fc2c53…"], "status": "accept"
  }],
  "evidence_gate_open": true,
  "required": true,
  "requirement": "WheelFL.fit"
}
```

The accept rests on one live, `applicable` observation with no `dependents` (derived observations a withdrawal would also remove). Withdrawing it returns the decision to review, uncovers the requirement, closes the gate and flags released Rally v2. [Release gating](release.md) walks the gate by hand, including a post-release withdrawal.

## Ask why the tire trial was refused

The van has its own project and ledger. Its trial still holds the rejection:

```sh
cd van
botty-shop publish oversize-trial trial-van
```

```text
Error: Release blocked. Open inspection decisions ["425fa56…"]. Required inspections ["car.clearance"]
```

The released van differs from the trial only in its tires:

```sh
botty-shop compare oversize-trial panel-van
```

```json
{
  …
  "changed": ["export", "part:WheelFL__Tire", "part:WheelFR__Tire", "part:WheelRL__Tire", "part:WheelRR__Tire"],
  …
  "selections": [
    { "after": "tire.herringbone@1", "before": "tire.oversize@1", "role": "WheelFL__Tire" },
    …
  ]
}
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

The last two print the release record, with `"edition": "ladder-van"` and `"glb": ".botty-shop/exports/ladder-van.glb"`, and its one use:

```json
{
  "part": "cargo.extension-ladder@1",
  "uses": [
    {
      "candidate": "ff484a0e7a71efed9b5c28f7809293c0167b2580f84cfc1f5baaa0cb50a79c46",
      "edition": "ladder-van",
      "path": ["Equipment", "Cargo"],
      "role": "Equipment__Cargo",
      "source": { "file": "parts/cargo-extension-ladder.glb", "type": "whole" }
    }
  ]
}
```

Coachworks kits require no inspections, so a valid candidate publishes directly. Every chassis takes the same shelf of rims, tires, axles, front fittings, lamps, wings and cargo; `kits/coachworks/README.md` describes the kit.

![Twelve released Coachworks cars with their fitted equipment](figures/shelf-bodies.webp)

Next, [Core model](model.md) defines the records this run created.
