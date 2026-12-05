# Appendix A: Authoring and tools

A car is defined by one catalog, `botty.json`, and the source GLBs it pins. This appendix covers writing the catalog, importing art, and the clients that drive the shop: CLI, MCP server, Blender adapter and `tools/` scripts. All call the same Rust actions ([data flow](model.md#data-flow)).

## Worked example: a new trim and an option rule

The starter sport nose (`nose.sport@2`) fits only the Rally body. Add a `sport` trim that selects it and an option rule that keeps it off other bodies. Option rules need catalog schema version 2.

```sh
botty-shop --project shop init
cd shop
```

Edit `botty.json`:

```json
{
  "schema_version": 2,
  "trims": {
    "street": { "select": {} },
    "rally":  { "select": { "Body": "body.rally@1" } },
    "sport":  { "select": { "Body": "body.rally@1", "Front": "nose.sport@2" } }
  },
  "rules": {
    "sport-nose-body": { "when": { "Front": "nose.sport@2" }, "requires": { "Body": "body.rally@1" } }
  },
  …
}
```

The trim resolves, composes and validates:

```sh
botty-shop check sport
```

```json
{
  "bom": {
    "file": { …, "validation": { "errors": 0, "tool": "Khronos glTF Validator", "version": "2.0.0-dev.3.10", "warnings": 0 } },
    …
    "slots": { "Front": { "id": "nose.sport@2", … }, … },
    "trim": "sport",
    …
  },
  "candidate": "866b7ec24616cf410691480e595473456cb3de8d2bf813c52ed7aba9201d85c1",
  "stored": false
}
```

`check` composes and validates without storing a candidate.

On the Street body, preflight reports the rule violation:

```sh
botty-shop check street --set Front=nose.sport@2
```

```text
{
  "violations": [
    {
      "code": "missing-required",
      "path": "rules.sport-nose-body",
      "detail": "Option rule sport-nose-body: Front=nose.sport@2 requires Body=body.rally@1, selected body.street@1"
    }
  ]
}
Error: Preflight found 1 violation
  [missing-required] rules.sport-nose-body: Option rule sport-nose-body: Front=nose.sport@2 requires Body=body.rally@1, selected body.street@1
```

Sources are pinned by digest. Append one byte and every trim using the file fails until the part is revised:

```sh
printf 'x' >> parts/rally-v2.glb
botty-shop check sport > /dev/null
```

```text
Error: Preflight found 1 violation
  [stale-pin] pins.parts/rally-v2.glb: Missing or stale source pin: parts/rally-v2.glb; inspect the source and update its revision
```

Restore it with `truncate -s -1 parts/rally-v2.glb`. [Verification](verification.md#typed-preflight) lists every preflight code.

## The catalog

`botty-shop schema` prints the JSON Schema for the catalog and every operation.

| Key | Holds |
| --- | --- |
| `schema_version` | `1`, or `2` for nested assemblies and option rules |
| `slots` | each top-level mount position and the part kind it accepts, such as `"WheelFL": "wheel"` |
| `parts` | part revisions, keyed `name@revision`: kind, source and supplier frame |
| `base` | the default selection for every slot |
| `trims` | named variants, each a `select` map of overrides on `base` |
| `finishes` | named paint: a material name and RGBA, optionally limited to named occurrences |
| `pins` | the SHA-256 of every source file and external texture |
| `policy` | the release policy described in [Release gating](release.md) |
| `rules` | option rules: `when` a selection is made, `requires` another |
| `assemblies` | revisioned sub-assemblies with their own children |

A part's `source` is a `subtree` (one node and its children) or `whole` (the rigid scene). Parts use meters, +Y up, −Z forward, −X left; a supplier part that points +Z forward sets `"forward": "+Z"` and the worker converts it. Bake shear, skins and fused geometry before import.

Revise a part when its bytes, node or frame change. Once a candidate uses a revision, the ledger freezes it; repointing `nose.sport@2` after proposing fails:

```sh
botty-shop check sport > /dev/null
```

```text
Error: Preflight found 1 violation
  [source-rebind] parts.nose.sport@2: Part revision nose.sport@2 already refers to different source inputs
```

Undo the edit.

### Nested assemblies

In schema version 2, an axle can be a revisioned assembly with wheels at stable paths. Replace the front wheel slots with a `FrontAxle` slot of kind `axle`, select `axle@1` in `base`, and define it:

```json
"assemblies": {
  "axle@1": {
    "kind": "axle",
    "children": {
      "Left":  { "kind": "wheel", "part": "wheel.fl@1",
                 "frame": { "translation_m": [0, 0.025, 0], "rotation_xyzw": [0, 0, 0, 1] } },
      "Right": { "kind": "wheel", "part": "wheel.fr@1" }
    }
  }
}
```

The BOM names the children `FrontAxle__Left` and `FrontAxle__Right`, which `--set` can override. With `policy.required` empty, publish and trace a wheel through the assembly:

```sh
botty-shop propose rally --name axle-rally
botty-shop publish axle-rally rally-axle
botty-shop where-used wheel.fl@1
```

```json
{
  "part": "wheel.fl@1",
  "uses": [
    {
      "candidate": "46e571afb069a57333386cb1e98b1fcfb0d13a3b8cc3d99af518f16b5046630b",
      "edition": "rally-axle",
      "path": ["FrontAxle", "Left"],
      "role": "FrontAxle__Left",
      "source": { "file": "parts/rally-v1.glb", "node": "WheelFL", "type": "subtree" }
    }
  ]
}
```

`python3 tests/assemblies.py` builds a two-trim example with a raised wheel and an incompatible order.

## Bring a model from an art tool

Start with a rigid glTF 2.0 car: a body and four wheels with origins on the hubs. `inspect` lists nodes, materials and input-file digests:

```sh
python3 tools/fleet.py prepare van fleet-van --wheel-sets
botty-shop --project fleet-van inspect van.glb
```

```json
{
  "files": {
    "Textures/colormap.png": "f3622a03a20c6696065cae9cbe391351be873508af190c2ebd1d420c055787a5",
    "van.glb": "ed4ed56e8e5ed98db050af09ed2062b3b6bb7b93eab1e563cb6774b387b233a1"
  },
  "materials": ["colormap"],
  "nodes": ["wheel-front-right", "wheel-front-left", "wheel-back-right", "wheel-back-left", "body"]
}
```

Copy the digests into `pins`, bind each node as a `subtree` part, and `check` before `propose`. `fleet.py prepare` writes a ready project per fleet car (`--wheel-sets` adds two supplier wheel sets); `coachworks.py prepare NAME PROJECT` does the same for the twelve Coachworks bodies.

## The Blender adapter

`tools/blender_order.py` checks out a released edition as a Blender scene and submits edits as a change request. Each object carries `shop_occurrence` (position), `shop_fitted` and `shop_select` (installed and requested revision). Check out a released Panel Van:

```sh
python3 tools/coachworks.py prepare panel-van van-shop
botty-shop --project van-shop propose panel-van --name van
botty-shop --project van-shop publish van panel-van
blender -b --python-exit-code 1 -P tools/blender_order.py -- checkout van-shop panel-van van.blend
```

Change the roof cargo's `shop_select` from `cargo.twin-roll@1` to `cargo.extension-ladder@1`, save and submit. Renaming is safe; moving records a new mount position; mesh, rotation or scale edits need a supplier revision. `submit` proposes both alternatives under the request, labels them `REQUEST-retain` and `REQUEST-scene`, and stages each to a file of that name in the project. Labels bind once, so submit a revised scene under a new request name:

```sh
blender -b van.blend --python-exit-code 1 -P tools/blender_order.py -- \
  submit van-shop touring "Try the longer ladder for the touring stage"
```

After Blender's log, it prints an `ORDER` line with both stage receipts for scripts, then:

```text
Proposed touring-retain and touring-scene for request touring; staged touring-retain.glb and touring-scene.glb in van-shop
```

`retain` rebuilds the baseline, matching the published digest `e2345567…`. `scene` applies the edit and preserves untouched occurrences:

```sh
botty-shop --project van-shop compare touring-retain touring-scene
```

```json
{
  …
  "changed": ["export", "part:Equipment__Cargo"],
  …
  "selections": [
    { "after": "cargo.extension-ladder@1", "before": "cargo.twin-roll@1", "role": "Equipment__Cargo" }
  ]
}
```

Render both with the same camera and lights, then record the disposition:

```sh
blender -b --python-exit-code 1 -P tools/blender_order.py -- compare touring-views \
  van-shop/touring-retain.glb van-shop/touring-scene.glb
botty-shop --project van-shop resolve-request touring scene maker accept touring-stage --candidate touring-scene
```

`compare` writes `retain.png` and `scene.png` (`--lighting dusk` for warm key, cool fill). `show-request touring` returns brief, baseline and dispositions. A `shop_finish` scene property (`white-rims@1`) submits a finish change. `python3 tests/blender_order.py` runs the round trip.

## CLI and MCP

Operations return JSON on stdout; errors go to stderr with a nonzero exit. `botty-shop ACTION --help` lists arguments. `botty-shop mcp` serves the same operations as MCP tools over stdio for the current directory or `--project`, with matching names and schemas. From the `shop` project:

```sh
echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"check","arguments":{"trim":"street","set":["Front=nose.sport@2"]}}}' \
  | botty-shop mcp
```

```json
{"id":1,"jsonrpc":"2.0","result":{"content":[{"text":"Preflight found 1 violation\n  [missing-required] rules.sport-nose-body: …","type":"text"}],"isError":true,"structuredContent":{"violations":[{"code":"missing-required","detail":"Option rule sport-nose-body: …","path":"rules.sport-nose-body"}]}}}
```

Labels work the same way over MCP: pass `name` to create one and the label wherever an argument takes a digest.

`skills/botty-shop/SKILL.md` is a short agent skill for driving the shop through either interface.

## Helper scripts

| Script | What it does |
| --- | --- |
| `tools/showcase.py DIR` | Runs the demo on an empty project: three Rally releases, then the Panel Van's oversized-tire trial rejected and its stock-tire release in `DIR/van`. `--mcp` drives it over MCP. |
| `tools/drive.py` | Serves the browser garage, parts shelf and test track on port 8040 (`--port N` to change it). `--project P --edition E` drives your own release. |
| `tools/fleet.py prepare CAR DIR` | Writes an editable project for one fleet car. |
| `tools/coachworks.py prepare NAME DIR` | Writes an editable Coachworks project with its parts library. |
| `tools/blender_order.py` | The Blender adapter: `checkout`, `submit` and `compare`. |
| `tools/coachworks/arch_probe.py` | Checks a staged car's front-left tire against the body at 18° of lock in Blender and prints the intersections and the gap above the hub. `arch_plate.py` redraws the arch figure from it. |
| `tools/club_racer.py` | Releases the second supplier's car and checks its embedded palette and hubs. |
| `tools/inspect_deliveries.py` | Decodes delivered GLBs with the Python standard library and checks their parts and installed transforms. |
| `tools/handoff.py` | Exports an edition's source closure and notices for supplier handoff, and restores it elsewhere. `--restricted-sources DIR` supplies studio-only files on restore. |
| `tools/package_car.py` | Builds a Godot test-track pack and records the load. Requires Godot. |
| `tools/verify.py` | Runs the Verus, TLA+, trace and Kani checks. See [Verification](verification.md). |
| `tools/check_english.py` | Checks authored documentation for American spelling. Run with `uv run`. |
