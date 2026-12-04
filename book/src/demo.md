# Five-minute demo

One script runs the whole flow in a fresh directory: a change order, a failed fit, a refused release, a corrected candidate and three released editions. You then query the releases and drive the cars.

## Install

Requires stable Rust, Node.js 22.12+ or 24, Python 3.11+ and `jq`. From the checkout:

```sh
cargo install --locked --path .
```

The executable embeds the starter kit, catalog schema and the geometry worker that Node runs to compose each GLB.

## Run the Rally change

```sh
python3 tools/showcase.py my-garage
```

```text
Released Street v1, Rally v1, and corrected Rally v2. Rejected the outboard candidate.
```

The script:

1. Installs the starter kit: three source GLBs, `street` and `rally` trims, and a policy requiring `WheelFL.fit` and `car.engine` inspections.
2. Confirms preflight refuses a wheel in the `Front` slot (`kind-mismatch`).
3. Proposes four candidates: Street, stock Rally, a trial Rally with the new supplier nose and the front-left wheel 550 mm outboard, and corrected Rally v2 with the wheel back on its hub.
4. Tries to publish Street before inspection; the release is refused.
5. Records engine evidence from the Godot and Three.js captures in `evidence/inspections`, after confirming each capture matches the regenerated GLB.
6. Records a decision per requirement, publishes Street v1, Rally v1 and Rally v2, and confirms the rejected outboard trial cannot publish.

![Centered and rejected front-left hubs viewed from above](figures/three-offset-plan.png)

Both engines spin the outboard wheel without error. The fit inspection catches it and the gate holds the candidate.

## Ask what shipped

```sh
cd my-garage
botty-shop history rally-v2 | jq '.at_release | {edition, candidate, sha256, work_order: .bom.work_order, dispositions: [.dispositions[] | {scope, status}]}'
```

```json
{
  "edition": "rally-v2",
  "candidate": "dafcd1325c208f4d46ccc8d9f3a6624e6fcfdfc037460ecd5e787a9d8a1b6ea9",
  "sha256": "947189850d448dd03ec6b971627f135875c4a53e7d760ee32e3db57bb5305723",
  "work_order": {
    "baseline": "b7f3eae20f7371cba21ec80582571f096c44ac93a369e1abab894cd9fd1a3b79",
    "intent": "Fit the revised nose and return the front wheel to the approved track width",
    "preserve": ["Body", "WheelRR"]
  },
  "dispositions": [
    { "scope": "car.engine", "status": "accept" },
    { "scope": "WheelFL.fit", "status": "accept" }
  ]
}
```

`at_release` is the release record: candidate, GLB digest, change order and the decisions in force at release. The change order names its baseline (stock Rally) and the occurrences it preserves. Candidate IDs and GLB digests are content hashes and will match your run; review-event and decision IDs include timestamps and will differ.

Which released cars still use the stock nose?

```sh
botty-shop where-used nose.stock@1 | jq -c '.uses[] | {edition, role}'
```

```text
{"edition":"rally-v1","role":"Front"}
{"edition":"street-v1","role":"Front"}
```

`where-used` reads release records, so the answer holds after the catalog changes.

What changed between Rally v1 and v2, and can v1's inspections be reused?

```sh
v1=$(botty-shop history rally-v1 | jq -r .at_release.candidate)
v2=$(botty-shop history rally-v2 | jq -r .at_release.candidate)
botty-shop compare "$v1" "$v2" | jq '{changed, selections, observations: [.observations[] | {scope, asset_inputs_match}]}'
```

```json
{
  "changed": ["export", "part:Front"],
  "selections": [
    { "after": "nose.sport@2", "before": "nose.stock@1", "role": "Front" }
  ],
  "observations": [
    { "scope": "car.engine", "asset_inputs_match": false },
    { "scope": "WheelFL.fit", "asset_inputs_match": false }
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
  "requirement": "WheelFL.fit",
  "required": true,
  "covered": true,
  "evidence_gate_open": true,
  "decisions": [{
    "decision": "5498b3e…", "status": "accept", "author": "showcase maker",
    "live_support": ["5b59fc5…"],
    "cited": [{
      "observation": "5b59fc5…", "live": true, "applicable": true, "dependents": [],
      "if_withdrawn": {
        "decisions": [{ "decision": "5498b3e…", "scope": "WheelFL.fit", "from": "accept", "to": "needs-review" }],
        "requirement_covered": false,
        "evidence_gate_open": false,
        "editions": ["rally-v2"]
      }
    }]
  }]
}
```

The accept rests on one live, `applicable` observation with no `dependents` (derived observations a withdrawal would also remove). Withdrawing it returns the decision to review, uncovers the requirement, closes the gate and flags released Rally v2. [Release gating](release.md) walks the gate by hand, including a post-release withdrawal.

## Drive the cars

```sh
cd ..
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
car=$(botty-shop propose panel-van --set Equipment__Cargo=cargo.extension-ladder@1 | jq -r .candidate)
botty-shop publish "$car" ladder-van | jq -c '{edition, glb}'
botty-shop where-used cargo.extension-ladder@1 | jq -c '.uses[] | {edition, path}'
```

```text
{"edition":"ladder-van","glb":".botty-shop/exports/ladder-van.glb"}
{"edition":"ladder-van","path":["Equipment","Cargo"]}
```

Coachworks kits require no inspections, so a valid candidate publishes directly. Every chassis takes the same shelf of rims, tires, axles, front fittings, lamps, wings and cargo; `kits/coachworks/README.md` describes the kit.

![Twelve released Coachworks cars with their fitted equipment](figures/shelf-bodies.webp)

Next, [Core model](model.md) defines the records this run created.
