# As-built traceability

A release record says what was meant to ship; the as-built record says what the game loaded and which saved cars got it. They differ when a package ships stale bytes under the right name or falls back to an older car, and only the loaded bytes show which players a withdrawn inspection affects.

Botty Shop records **package loads** (a built package bound to its edition, with the resource the loader decoded and its SHA-256) and **service events** (installations on one saved car). `impact`, `trace-forward` and `trace-back` query them.

## Worked example: three packages of Rally v2

Start from a fresh demo project:

```sh
python3 tools/showcase.py trace
```

### Build and load the packages

Packaging needs Godot 4.7 on PATH or in `GODOT_BIN`. Each command builds a Godot pack (PCK) with the track, its scripts, the requested car and a fallback car, then records the pack's inventory and runs it in a separate Godot process from an empty directory.

```sh
python3 tools/package_car.py rally-v2 trace/clean
python3 tools/package_car.py rally-v2 trace/old --fixture old
python3 tools/package_car.py rally-v2 trace/missing --fixture missing
```

`old` puts Rally v1's bytes under the requested filename; `missing` omits the requested car, so the loader falls back to Rally v1. Each directory holds `recipe.json`, `manifest.json`, `load.json` and `track.pck`. `load.json` hashes the bytes the loader passed to the glTF importer.

### Register the loads

`register-load` checks package digest, recipe digest and inventory against the release record before storing.

```sh
cd trace
botty-shop register-load tour-clean clean > /dev/null
botty-shop register-load tour-old old > /dev/null
botty-shop register-load tour-missing missing > /dev/null
botty-shop loads rally-v2 | jq -c '.[] | {event, selected_resource, selected_sha256, fallback_reason}'
```

```text
{"event":"tour-clean","selected_resource":"requested.car","selected_sha256":"9471898…","fallback_reason":""}
{"event":"tour-missing","selected_resource":"fallback.car","selected_sha256":"54695b3…","fallback_reason":"requested resource missing"}
{"event":"tour-old","selected_resource":"requested.car","selected_sha256":"54695b3…","fallback_reason":""}
```

Rally v2's release digest is `9471898…`; Rally v1's is `54695b3…`:

| Load | What the game ran |
| --- | --- |
| `tour-clean` | The requested resource, with the released bytes |
| `tour-old` | The requested resource name, with stale bytes from Rally v1 |
| `tour-missing` | The fallback resource, because the requested one was absent |

An edition with no registered load has installation status `unknown`.

Load records are immutable. Re-registering identical contents returns the original; reusing the ID for a different package fails:

```sh
botty-shop register-load tour-clean old
```

```text
Error: Immutable loads record tour-clean has different contents
```

A requirement can demand load evidence before first release: package the staged candidate with `package_car.py --project PROJECT --candidate CANDIDATE`, register the load and cite it with `evidence --load-event`. A load that fell back to other bytes cannot support it.

### Record installations on a saved car

Each saved car has an append-only service history. A replacement must name the current event with `--previous`, which catches edits from a stale save.

```sh
botty-shop service tour first tour-clean "New save" > /dev/null
botty-shop service tour second tour-old "Changed pack"
```

```text
Error: Save changed; supply current event as --previous
```

```sh
botty-shop service tour second tour-old "Changed pack" --previous first > /dev/null
botty-shop garage-history tour | jq -c '.[] | {event, previous, load, installed_sha256}'
```

```text
{"event":"first","previous":null,"load":"tour-clean","installed_sha256":"9471898…"}
{"event":"second","previous":"first","load":"tour-old","installed_sha256":"54695b3…"}
```

The save asked for Rally v2 both times but now runs Rally v1's bytes.

## Impact of a part revision

`impact` is as-built where-used, following the bytes each load selected.

```sh
botty-shop impact nose.stock@1 | jq -c '.editions[] | {edition, design_paths, installation}'
botty-shop impact nose.stock@1 | jq -c '.loads[] | {load, status, possible: .possible_editions_and_paths}'
botty-shop impact nose.stock@1 | jq -c '.saves[] | {instance, current: .current.event, status: .current.status}'
```

```text
{"edition":"rally-v1","design_paths":["Front"],"installation":"unknown"}
{"edition":"rally-v2","design_paths":[],"installation":"observed"}
{"edition":"street-v1","design_paths":["Front"],"installation":"unknown"}
{"load":"tour-clean","status":"unaffected","possible":[["rally-v2",[]]]}
{"load":"tour-missing","status":"affected","possible":[["rally-v1",["Front"]]]}
{"load":"tour-old","status":"affected","possible":[["rally-v1",["Front"]]]}
{"instance":"tour","current":"second","status":"affected"}
```

Rally v2 does not carry the stock nose by design, yet two of its packages shipped it and the saved car `tour` runs it now. The editions that carry it by design have no registered loads, so their status is `unknown`. The full response also lists effectivity records that change the part.

## Trace an observation forward

Suppose Rally v2's fit observation came from the wrong capture. Withdraw it and trace forward:

```sh
v2=$(botty-shop history rally-v2 | jq -r .candidate)
obs=$(botty-shop history rally-v2 | jq -r '.records | to_entries[] | select(.value.type == "observation" and .value.scope == "WheelFL.fit") | .key')
botty-shop withdraw "$v2" "$obs" "fit inspector" "Capture came from the outboard trial" > /dev/null
botty-shop trace-forward "$obs" | jq '{withdrawn,
  editions: [.editions[] | select(.ground_cited) | {edition, decisions: [.decisions[] | {at_release: .at_release.status, current: .current.status, live}]}],
  installations: [.installations[] | {load, status, saves: [.service_events[] | .instance + "/" + .event]}]}'
```

```json
{
  "withdrawn": true,
  "editions": [
    {
      "edition": "rally-v2",
      "decisions": [{ "at_release": "accept", "current": "needs-review", "live": [] }]
    }
  ],
  "installations": [
    { "load": "tour-clean", "status": "affected", "saves": ["tour/first"] },
    { "load": "tour-missing", "status": "unaffected", "saves": [] },
    { "load": "tour-old", "status": "unaffected", "saves": ["tour/second"] }
  ]
}
```

`ground_cited` selects editions whose decisions cited the observation. Rally v2's fit decision lost its only support and needs review; its release record still shows the accept. Only the clean load ran Rally v2's bytes, so only the save's first installation relied on the observation. When loaded bytes match several releases that disagree on the observation, the status is `unknown`.

## Trace a saved car back

For each installation on a save, `trace-back` returns the releases whose bytes match, with decisions at release, decisions now and supporting evidence (`grounds`).

```sh
botty-shop trace-back tour | jq -c '.history[] | {event, load, releases: [.possible_releases[] | {edition,
  at_release: [.at_release[] | .scope + ":" + .status], current: [.current[] | .scope + ":" + .status],
  evidence: [.grounds[] | select(.type == "observation") | .attachment.file]}]}'
```

```text
{"event":"first","load":"tour-clean","releases":[{"edition":"rally-v2","at_release":["car.engine:accept","WheelFL.fit:accept"],"current":["car.engine:accept","WheelFL.fit:needs-review"],"evidence":["inspections/rally-v2-engines.json","inspections/godot-rally-v2.png"]}]}
{"event":"second","load":"tour-old","releases":[{"edition":"rally-v1","at_release":["car.engine:accept","WheelFL.fit:accept"],"current":["car.engine:accept","WheelFL.fit:accept"],"evidence":["inspections/godot-rally-v1.png","inspections/rally-v1-engines.json"]}]}
```

The second installation traces to Rally v1 even though its package was built for Rally v2, and Rally v1's evidence is intact. Each attachment in the full response carries its SHA-256 for checking against what reviewers saw.
