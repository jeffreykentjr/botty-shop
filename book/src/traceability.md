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
botty-shop register-load tour-clean clean
botty-shop register-load tour-old old
botty-shop register-load tour-missing missing
botty-shop loads rally-v2
```

```json
[
  { …, "event": "tour-clean", "fallback_reason": "", …, "selected_resource": "requested.car", "selected_sha256": "9471898…", … },
  { …, "event": "tour-missing", "fallback_reason": "requested resource missing", …, "selected_resource": "fallback.car", "selected_sha256": "54695b3…", … },
  { …, "event": "tour-old", "fallback_reason": "", …, "selected_resource": "requested.car", "selected_sha256": "54695b3…", … }
]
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
botty-shop service tour first tour-clean "New save"
botty-shop service tour second tour-old "Changed pack"
```

```text
Error: Save changed; supply current event as --previous
```

```sh
botty-shop service tour second tour-old "Changed pack" --previous first
botty-shop garage-history tour
```

```json
[
  { "edition": "rally-v2", "event": "first", "installed_sha256": "9471898…", "instance": "tour", "load": "tour-clean", "package": "…", "previous": null, "reason": "New save" },
  { "edition": "rally-v2", "event": "second", "installed_sha256": "54695b3…", "instance": "tour", "load": "tour-old", "package": "…", "previous": "first", "reason": "Changed pack" }
]
```

The save asked for Rally v2 both times but now runs Rally v1's bytes.

## Impact of a part revision

`impact` is as-built where-used, following the bytes each load selected.

```sh
botty-shop impact nose.stock@1
```

```json
{
  "candidates": [ … ],
  "editions": [
    { "candidate": "b7f3eae…", "design_paths": ["Front"], "edition": "rally-v1", "installation": "unknown", "loads": [] },
    { "candidate": "569217f…", "design_paths": [], "edition": "rally-v2", "installation": "observed", "loads": ["tour-clean", "tour-missing", "tour-old"] },
    { "candidate": "9e82c51…", "design_paths": ["Front"], "edition": "street-v1", "installation": "unknown", "loads": [] }
  ],
  "loads": [
    { "load": "tour-clean", "package": "…", "possible_editions_and_paths": [["rally-v2", []]], "selected_sha256": "9471898…", "status": "unaffected" },
    { "load": "tour-missing", "package": "…", "possible_editions_and_paths": [["rally-v1", ["Front"]]], "selected_sha256": "54695b3…", "status": "affected" },
    { "load": "tour-old", "package": "…", "possible_editions_and_paths": [["rally-v1", ["Front"]]], "selected_sha256": "54695b3…", "status": "affected" }
  ],
  "orders": [],
  "part": "nose.stock@1",
  "saves": [
    { "current": { "event": "second", …, "status": "affected" }, "history": [ … ], "instance": "tour" }
  ]
}
```

Rally v2 does not carry the stock nose by design, yet two of its packages shipped it and the saved car `tour` runs it now. The editions that carry it by design have no registered loads, so their status is `unknown`. `orders` lists effectivity records that change the part.

## Trace an observation forward

Suppose Rally v2's fit observation came from the wrong capture. The showcase labeled it `rally-v2-front`. Withdraw it and trace forward:

```sh
botty-shop withdraw rally-v2 rally-v2-front "fit inspector" "Capture came from another car"
botty-shop trace-forward rally-v2-front
```

```json
{
  "dependent_observations": [ … ],
  "editions": [
    { "decisions": [], "edition": "rally-v1", "ground_cited": false, "installation": "unknown" },
    {
      "decisions": [{
        "at_release": { "scope": "WheelFL.fit", "status": "accept", … },
        "cited": [ … ],
        "current": { "scope": "WheelFL.fit", "status": "needs-review", … },
        "live": []
      }],
      "edition": "rally-v2",
      "ground_cited": true,
      "installation": "observed"
    },
    { "decisions": [], "edition": "street-v1", "ground_cited": false, "installation": "unknown" }
  ],
  "installations": [
    { "load": "tour-clean", …, "service_events": [{ "event": "first", "instance": "tour", … }], "status": "affected" },
    { "load": "tour-missing", …, "service_events": [], "status": "unaffected" },
    { "load": "tour-old", …, "service_events": [{ "event": "second", "instance": "tour", … }], "status": "unaffected" }
  ],
  "observation": "…",
  "withdrawn": true
}
```

`ground_cited` marks editions whose decisions cited the observation. Rally v2's fit decision lost its only support and needs review; its release record still shows the accept. Only the clean load ran Rally v2's bytes, so only the save's first installation relied on the observation. When loaded bytes match several releases that disagree on the observation, the status is `unknown`.

## Trace a saved car back

For each installation on a save, `trace-back` returns the releases whose bytes match, with decisions at release, decisions now and supporting evidence (`grounds`).

```sh
botty-shop trace-back tour
```

```json
{
  "history": [
    {
      "event": "first", "load": "tour-clean", …,
      "possible_releases": [{
        "at_release": [{ "scope": "car.engine", "status": "accept", … }, { "scope": "WheelFL.fit", "status": "accept", … }],
        …
        "current": [{ "scope": "car.engine", "status": "accept", … }, { "scope": "WheelFL.fit", "status": "needs-review", … }],
        "edition": "rally-v2",
        "grounds": { … },
        …
      }],
      …
    },
    {
      "event": "second", "load": "tour-old", …,
      "possible_releases": [{
        "at_release": [{ "scope": "car.engine", "status": "accept", … }, { "scope": "WheelFL.fit", "status": "accept", … }],
        …
        "current": [{ "scope": "car.engine", "status": "accept", … }, { "scope": "WheelFL.fit", "status": "accept", … }],
        "edition": "rally-v1",
        …
      }],
      …
    }
  ],
  "instance": "tour"
}
```

`grounds` holds each release's review records. The first installation's observations attach `inspections/rally-v2-engines.json` and `inspections/godot-rally-v2.png`; the second's attach Rally v1's two files.

The second installation traces to Rally v1 even though its package was built for Rally v2, and Rally v1's evidence is intact. Each attachment in the full response carries its SHA-256 for checking against what reviewers saw.

`impact` and `trace-back` also take `--as-of`, like the review queries, and answer as they did at an earlier edition, transaction or time ([Core model](model.md#the-transaction-log)).
