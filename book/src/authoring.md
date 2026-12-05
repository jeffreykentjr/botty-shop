# Appendix A: Authoring and tools

A car is defined by one catalog, `botty.json`, and the source GLBs it pins. This appendix covers writing the catalog, importing art, and the clients that drive the shop: CLI, MCP server, Blender adapter and `tools/` scripts. All call the same Rust actions ([data flow](model.md#data-flow)), and every write they make is [signed](model.md#signed-transactions). The examples sign as the demo's `BOTTY_SHOP_SIGNER`; a new project from `init` pins that signer as its release manager, and a catalog written by a `prepare` script pins nobody until the first `trust`.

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

```text
checked trim sport; not stored
candidate   866b7ec
sha256      9471898 (202444 bytes)
validation  0 errors, 0 warnings (Khronos glTF Validator 2.0.0-dev.3.10)
POSITION  PART
Body      body.rally@1
Front     nose.sport@2
WheelFL   wheel.fl@1
WheelFR   wheel.fr@1
WheelRL   wheel.rl@1
WheelRR   wheel.rr@1
```

`check` composes and validates without storing a candidate.

On the Street body, preflight reports the rule violation:

```sh
botty-shop check street --set Front=nose.sport@2
```

```text
Error: Preflight found 1 violation
  [missing-required] rules.sport-nose-body: Option rule sport-nose-body: Front=nose.sport@2 requires Body=body.rally@1, selected body.street@1
```

Sources are pinned by digest. Append one byte and every trim using the file fails until the part is revised:

```sh
printf 'x' >> parts/rally-v2.glb
botty-shop check sport
```

```text
Error: Preflight found 1 violation
  [stale-pin] pins.parts/rally-v2.glb: Missing or stale source pin: parts/rally-v2.glb; inspect the source and update its revision
```

Restore it with `truncate -s -1 parts/rally-v2.glb`. [Preflight codes](#preflight-codes) lists every code.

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
| `rules` | option rules: `when` a selection is made, `requires` another or `excludes` one |
| `motion` | how each wheel position moves in the game: `steer_max_rad`, `travel_m`, `min_clearance_m`, `mates` and the `basis` the numbers come from; read by [`fit-map`](inspection.md#every-orderable-car-the-fit-map) |
| `assemblies` | revisioned sub-assemblies with their own children |

A part's `source` is a `subtree` (one node and its children) or `whole` (the rigid scene). Parts use meters, +Y up, −Z forward, −X left; a supplier part that points +Z forward sets `"forward": "+Z"` and the worker converts it. Bake shear, skins and fused geometry before import.

Revise a part when its bytes, node or frame change. Once a candidate uses a revision, the ledger freezes it; after `propose sport --name sport`, pointing `nose.sport@2` at another node fails:

```sh
botty-shop check sport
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

The BOM names the children `FrontAxle__Left` and `FrontAxle__Right`, which `--set` can override. Drop the starter requirements, then publish and trace a wheel through the assembly:

```sh
botty-shop policy --unrequire WheelFL.fit --unrequire car.engine
botty-shop propose rally --name axle-rally
botty-shop publish axle-rally rally-axle
botty-shop where-used wheel.fl@1
```

The last lists the wheel at each level, the axle assembly and then the wheel inside it, and the `sport` candidate, still in review, which carries the wheel at its old top-level position:

```text
CANDIDATE   STATUS    LEVEL  PATH            ITEM        SOURCE
rally-axle  released  1      FrontAxle       axle@1      assembly
rally-axle  released  2      FrontAxle/Left  wheel.fl@1  parts/rally-v1.glb
sport       ready     1      WheelFL         wheel.fl@1  parts/rally-v1.glb
```

`python3 tests/assemblies.py` builds a two-trim example with a raised wheel and an incompatible order.

## Preflight codes

`check` and `propose` validate the catalog and selection before composing a GLB. Each violation is a `PreflightError` in `src/preflight.rs` with a stable code, path and detail, and one run reports them all:

```sh
botty-shop check rally --set Front=wheel.fl@1 --set WheelRR=missing@1 \
  --mount WheelFL=0,NaN,0 --finish chrome
```

```text
Error: Preflight found 4 violations
  [unknown-part] WheelRR: Unknown part missing@1
  [kind-mismatch] Front: Front requires front, received wheel (wheel.fl@1)
  [non-finite] WheelFL: Expected three finite chassis coordinates
  [unknown-finish] finishes.chrome: Unknown finish chrome
```

The CLI prints the violations as lines on stderr and exits 1. With `--json` it also prints the report on stdout as `{"code": "preflight", "violations": [{"code": …, "path": …, "detail": …}]}`, and MCP returns the same report as `structuredContent` with `isError: true`. Tests assert on codes.

| Area | Codes |
| --- | --- |
| Catalog | `invalid-catalog`, `unsupported-schema`, `schema-feature`, `no-mounts`, `invalid-identifier`, `empty-rule` |
| Selection | `malformed-argument`, `unknown-trim`, `unknown-finish`, `unknown-mount`, `unknown-part`, `unknown-request`, `missing-selection`, `undeclared-occurrence`, `kind-mismatch`, `missing-required` |
| Assemblies and geometry | `invalid-assembly`, `cycle`, `reserved-separator`, `invalid-rotation`, `non-finite` |
| Sources and revisions | `stale-pin`, `missing-source`, `revision-rebind`, `source-rebind` |
| Change orders | `preserve-without-baseline`, `preserved-changed`, `request-baseline`, `unknown-alternative` |

## Bring a model from an art tool

Start with a rigid glTF 2.0 car: a body and four wheels with origins on the hubs. `fleet.py prepare` writes a ready project for one fleet car, and `coachworks.py prepare NAME PROJECT` does the same for the twelve Coachworks bodies. To bring in another model, copy it into the project and `inspect` it, which lists nodes, materials and input-file digests:

```sh
python3 tools/fleet.py prepare van fleet-van
cd fleet-van
botty-shop trust "showcase maker" --role release-manager
cp ../kits/fleet/source/delivery.glb .
botty-shop inspect delivery.glb
```

```text
SIGNER          PUBLIC KEY        ROLES
showcase maker  427d7e3b564ff54c  release-manager

nodes      door, wheel-front-right, wheel-front-left, wheel-back-right, wheel-back-left, body
materials  colormap
FILE                   SHA256
Textures/colormap.png  f3622a0
delivery.glb           426a3e3
```

Bind each node as a part. `--like` copies the kind and supplier frame of an existing revision; `--kind` and `--forward` set them directly:

```sh
botty-shop add-part delivery.body@1 --like van.body@1 --file delivery.glb --node body
botty-shop add-part delivery.wheel-fl@1 --like van.wheel-front-left@1 --file delivery.glb --node wheel-front-left
botty-shop add-part delivery.wheel-fr@1 --like van.wheel-front-right@1 --file delivery.glb --node wheel-front-right
botty-shop add-part delivery.wheel-rl@1 --like van.wheel-back-left@1 --file delivery.glb --node wheel-back-left
botty-shop add-part delivery.wheel-rr@1 --like van.wheel-back-right@1 --file delivery.glb --node wheel-back-right
```

```text
added delivery.body@1: body, subtree body of delivery.glb; pinned delivery.glb
added delivery.wheel-fl@1: wheel, subtree wheel-front-left of delivery.glb
…
```

`add-part` pins every file the model reads; the texture was already pinned at the same digest. It refuses to change an existing part (`part-redefined`) or pin (`pin-mismatch`), so a changed file needs a new path and a new revision. `check` before `propose`:

```sh
botty-shop check van --set Body=delivery.body@1 --set WheelFL=delivery.wheel-fl@1 \
  --set WheelFR=delivery.wheel-fr@1 --set WheelRL=delivery.wheel-rl@1 --set WheelRR=delivery.wheel-rr@1
```

```text
checked trim van; not stored
candidate   fe89d66
sha256      250928a (167120 bytes)
validation  0 errors, 0 warnings (Khronos glTF Validator 2.0.0-dev.3.10)
…
```

`fleet.py prepare --wheel-sets` adds two supplier wheel sets to a fleet project.

## The Blender adapter

`tools/blender_order.py` checks out a released edition as a Blender scene and submits edits as a change request. Each object carries `shop_occurrence` (position), `shop_fitted` and `shop_select` (installed and requested revision). Check out a released Panel Van:

```sh
python3 tools/coachworks.py prepare panel-van van-shop
botty-shop --project van-shop trust "showcase maker" --role release-manager
botty-shop --project van-shop trust maker
botty-shop --project van-shop propose panel-van --name van
botty-shop --project van-shop publish van panel-van
blender -b --python-exit-code 1 -P tools/blender_order.py -- checkout van-shop panel-van van.blend
```

The adapter signs its request and proposals as `BOTTY_SHOP_SIGNER`. Change the roof cargo's `shop_select` from `cargo.twin-roll@1` to `cargo.extension-ladder@1`, save and submit. Renaming is safe; moving records a new mount position; mesh, rotation or scale edits need a supplier revision. `submit` raises a request with `retain` and `scene` alternatives, proposes both under the names `REQUEST-retain` and `REQUEST-scene`, and stages each to a file of that name in the project. Names bind once, so submit a revised scene under a new request name:

```sh
blender -b van.blend --python-exit-code 1 -P tools/blender_order.py -- \
  submit van-shop touring "Try the longer ladder for the touring stage"
```

After Blender's log:

```text
Proposed touring-retain and touring-scene for request touring; staged touring-retain.glb and touring-scene.glb in van-shop
```

The request lists both proposals:

```sh
botty-shop --project van-shop show-request touring
```

```text
touring  baseline panel-van  "Try the longer ladder for the touring stage"
ALTERNATIVE  CANDIDATE       GLB SHA256  DISPOSITION  INTENT
retain       touring-retain  e234556     -            Try the longer ladder for the touring stage
scene        touring-scene   7a15c80     -            Try the longer ladder for the touring stage
```

`retain` rebuilds the baseline, matching the published digest `e234556`. `scene` applies the edit and preserves untouched occurrences:

```sh
botty-shop --project van-shop compare touring-retain touring-scene
```

```text
changed inputs  export, part:Equipment__Cargo
POSITION          BEFORE             AFTER
Equipment__Cargo  cargo.twin-roll@1  cargo.extension-ladder@1
no observations
```

Render both with the same camera and lights, then record the disposition, which applies to the scene alternative's candidate:

```sh
blender -b --python-exit-code 1 -P tools/blender_order.py -- compare touring-views van-shop touring
botty-shop --project van-shop resolve-request touring scene maker accept touring-stage
```

```text
touring: scene accepted for touring-stage by maker (candidate touring-scene)
```

`compare` stages the request's two proposals and writes `retain.png` and `scene.png` (`--lighting dusk` for warm key, cool fill). A `shop_finish` scene property (`white-rims@1`) submits a finish change. `python3 tests/blender_order.py` runs the round trip.

## CLI and MCP

Operations print a short summary or table on stdout; `--json` prints the same result as JSON, `--fields a,b.c` keeps named fields or table columns, and `--status S` keeps table rows with that status. Errors go to stderr with exit status 1; with `--json` the error is also printed on stdout as `{"code": …, "message": …}` with the details. `botty-shop ACTION --help` lists arguments.

`botty-shop mcp` serves the same operations as MCP tools over stdio for the current directory or `--project`, with matching names and schemas, and `fields` and `status` on every tool. From the `shop` project:

```sh
echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"check","arguments":{"trim":"street","set":["Front=nose.sport@2"]}}}' \
  | botty-shop mcp
```

```json
{"id":1,"jsonrpc":"2.0","result":{"content":[{"text":"Preflight found 1 violation\n  [missing-required] rules.sport-nose-body: Option rule sport-nose-body: Front=nose.sport@2 requires Body=body.rally@1, selected body.street@1","type":"text"}],"isError":true,"structuredContent":{"code":"preflight","message":"Preflight found 1 violation\n  [missing-required] rules.sport-nose-body: Option rule sport-nose-body: Front=nose.sport@2 requires Body=body.rally@1, selected body.street@1","violations":[{"code":"missing-required","detail":"Option rule sport-nose-body: Front=nose.sport@2 requires Body=body.rally@1, selected body.street@1","path":"rules.sport-nose-body"}]}}}
```

`structuredContent` is always an object, and each tool lists an `outputSchema`. A table, such as `list`, `loads`, `holds`, `orders`, `package-queue`, `garage-history` or `log`, or rows picked by `fields`, arrives under `rows`, where `--json` prints the bare array. On a new project after `propose street --name street`:

```sh
echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list","arguments":{"kind":"candidates","fields":["names","status"]}}}' \
  | botty-shop mcp
botty-shop --json list candidates --fields names,status
```

```json
{"id":1,"jsonrpc":"2.0","result":{"content":[{"text":"{\"rows\":[{\"names\":[\"street\"],\"status\":\"open\"}]}","type":"text"}],"isError":false,"structuredContent":{"rows":[{"names":["street"],"status":"open"}]}}}
[
  {
    "names": [
      "street"
    ],
    "status": "open"
  }
]
```

A failure carries the same `code` and details as `--json`. Each refusal has its own code, such as `stale-supersedes` when another decision now stands on the requirement, `already-withdrawn`, `invalid-reference` for an `--as-of` that names no edition, transaction or time, or `conflicting-options` for flags that cannot go together. Names, labels and handles work the same way over MCP: pass `name` to `propose`, `label` to `evidence` or `decide`, and a handle wherever an argument takes a digest.

`skills/botty-shop/SKILL.md` is a short agent skill for driving the shop through either interface.

## Helper scripts

| Script | What it does |
| --- | --- |
| `tools/showcase.py DIR` | Runs the demo on an empty project: three Rally releases, then the Panel Van's oversized-tire trial rejected and its stock-tire release in `DIR/van`. `--mcp` drives it over MCP. |
| `tools/drive.py` | Serves the browser garage, parts shelf and test track on port 8040 (`--port N` to change it). `--project P --edition E` drives your own release. |
| `tools/fleet.py prepare CAR DIR` | Writes an editable project for one fleet car. |
| `tools/coachworks.py prepare NAME DIR` | Writes an editable Coachworks project with its parts library. |
| `tools/blender_order.py` | The Blender adapter: `checkout`, `submit` and `compare`. |
| `tools/coachworks/arch_probe.py` | Checks a staged car's front-left tire against the body at 18° of lock in Blender and prints the intersections and the clearance above the hub. `arch_plate.py` redraws the arch figure from it. |
| `tools/club_racer.py` | Releases the second supplier's car and checks its embedded palette and hubs. |
| `tools/inspect_deliveries.py` | Decodes delivered GLBs with the Python standard library and checks their parts and installed transforms. |
| `tools/handoff.py` | Exports an edition's source closure and notices for supplier handoff, and restores it elsewhere. `--restricted-sources DIR` supplies studio-only files on restore. |
| `tools/package_car.py` | Builds a Godot test-track pack, records the load and signs it as `--packager` or `BOTTY_SHOP_PACKAGER`. Requires Godot. |
| `tools/intoto_verify.py` | Checks a release attestation with the in-toto project's Python libraries. Run with `uv run`. |
| `tools/verify.py` | Runs the three verification jobs, `design`, `code` and `runs`, and the separate `kani` step. See [Verification](verification.md). |
| `tools/check_english.py` | Checks authored documentation for American spelling. Run with `uv run`. |
