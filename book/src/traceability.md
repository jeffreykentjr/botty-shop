# As-built traceability

A release record says what was meant to ship; the as-built record says what the game loaded and which saved cars got it. They differ when a package ships stale bytes under the right name or falls back to an older car, and only the loaded bytes show which players a withdrawn inspection affects.

Botty Shop records **package loads** (a built package bound to its edition, with the resource the loader decoded and its SHA-256) and **service events** (installations on one saved car). `impact`, `trace-forward` and `trace-back` query them.

## Worked example: three packages of Rally v2

**Before you start:** run from the checkout with Godot 4.7 installed, signing as the demo's maker (`export BOTTY_SHOP_SIGNER="showcase maker"`). Start from a fresh demo project:

```sh
python3 tools/showcase.py trace
```

### Build and load the packages

Packaging needs Godot 4.7 on PATH or in `GODOT_BIN`. Each command builds a Godot pack (PCK) with the track, its scripts, the requested car and a fallback car, then records the pack's inventory and runs it in a separate Godot process from an empty directory. The packager then signs the load with their key; the showcase pins `track packager` as the project's packager ([signed package loads](provenance.md#signed-package-loads)).

```sh
export BOTTY_SHOP_PACKAGER="track packager"
python3 tools/package_car.py rally-v2 trace/clean
python3 tools/package_car.py rally-v2 trace/old --fixture old
python3 tools/package_car.py rally-v2 trace/missing --fixture missing
```

```text
rally-v2: loaded requested.car (947189850d44)
rally-v2: loaded requested.car (54695b3588b4)
rally-v2: loaded fallback.car (54695b3588b4)
```

`old` puts Rally v1's bytes under the requested filename; `missing` omits the requested car, so the loader falls back to Rally v1. Each directory holds `recipe.json`, `manifest.json`, `load.json`, the packager's signature over it in `load.dsse.json`, and `track.pck`. `load.json` hashes the bytes the loader passed to the glTF importer.

### Register the loads

`register-load` checks the packager's signature, then the package digest, recipe digest and inventory against the release record before storing.

```sh
cd trace
botty-shop register-load tour-clean clean
botty-shop register-load tour-old old
botty-shop register-load tour-missing missing
botty-shop loads rally-v2
```

```text
registered tour-clean: requested.car 9471898 for rally-v2, signed by track packager
registered tour-old: requested.car 54695b3 for rally-v2, signed by track packager
registered tour-missing: fallback.car 54695b3 for rally-v2, signed by track packager

rally-v2 release sha256 9471898
LOAD          RESOURCE       LOADED   BYTES OF  FALLBACK
tour-clean    requested.car  9471898  rally-v2
tour-missing  fallback.car   54695b3  rally-v1  requested resource missing
tour-old      requested.car  54695b3  rally-v1
```

`BYTES OF` names the release whose GLB has the loaded bytes:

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

A requirement can demand load evidence before first release: package the staged candidate with `package_car.py --project PROJECT --candidate NAME`, which takes any candidate handle, register the load and cite it with `evidence --load-event`. A load that fell back to other bytes cannot support it.

### Record installations on a saved car

Each saved car has an append-only service history. A replacement must name the current event with `--previous`, which catches edits from a stale save.

```sh
botty-shop service tour first tour-clean "New save"
botty-shop service tour second tour-old "Changed pack"
```

```text
recorded tour/first: load tour-clean installed 9471898
Error: Save changed; supply current event as --previous
```

```sh
botty-shop service tour second tour-old "Changed pack" --previous first
botty-shop garage-history tour
```

```text
recorded tour/second: load tour-old installed 54695b3

EVENT   PREVIOUS  LOAD        INSTALLED  BYTES OF
first   -         tour-clean  9471898    rally-v2
second  first     tour-old    54695b3    rally-v1
```

The save asked for Rally v2 both times but now runs Rally v1's bytes.

## Impact of a part revision

`impact` is as-built where-used, following the bytes each load selected.

```sh
botty-shop impact nose.stock@1
```

```text
nose.stock@1
CANDIDATE  NAMES   STATUS    PATHS
9e82c51    street  released  Front
b7f3eae    stock   released  Front
EDITION    AS DESIGNED   INSTALLATION  LOADS
rally-v1   Front         unknown       -
rally-v2   not selected  observed      tour-clean, tour-missing, tour-old
street-v1  Front         unknown       -
LOAD          LOADED   STATUS      POSSIBLE EDITIONS
tour-clean    9471898  unaffected  rally-v2
tour-missing  54695b3  affected    rally-v1
tour-old      54695b3  affected    rally-v1
SAVE  CURRENT EVENT  STATUS
tour  second         affected
no orders
```

Rally v2 does not carry the stock nose by design, yet two of its packages shipped it and the saved car `tour` runs it now; an edition that neither selects the part nor ran it is left out. The editions that carry it by design have no registered loads, so their status is `unknown`. The candidates section includes unreleased and rejected candidates, and the last lists effectivity records that change the part. `--fields loads` prints one section; `--status affected` keeps the affected loads.

## Trace an observation forward

Suppose Rally v2's fit observation came from the wrong capture. The showcase labeled it `fit`. Withdraw it and trace forward:

```sh
botty-shop withdraw rally-v2/fit "fit inspector" "Capture came from another car"
botty-shop trace-forward rally-v2/fit
```

```text
recorded rally-v2/6 (#6): withdraws rally-v2/fit
rally-v2/5 on WheelFL.fit  accept → needs-review
flags rally-v2

rally-v2/fit  observation on WheelFL.fit, withdrawn
note: Front plan passes on the delivered GLB.
EDITION   DECISION    REQUIREMENT  AT RELEASE → NOW       LIVE SUPPORT
rally-v2  rally-v2/5  WheelFL.fit  accept → needs-review  none
LOAD          STATUS      SAVES
tour-clean    affected    tour/first
tour-missing  unaffected
tour-old      unaffected  tour/second
```

Before a withdrawal, `trace-forward` also prints what one would flip, as `why` does: `if withdrawn: rally-v2/5 → needs-review, WheelFL.fit uncovered, gate closed, flags rally-v2`. The table lists the editions whose decisions cited the observation; `--json` also lists the editions that did not, with `ground_cited: false`. Rally v2's fit decision lost its only support and needs review; its release record still shows the accept. Only the clean load ran Rally v2's bytes, so only the save's first installation relied on the observation. When loaded bytes match several releases that disagree on the observation, the status is `unknown`.

## Trace a saved car back

For each installation on a save, `trace-back` returns the releases whose bytes match, with decisions at release, decisions now and supporting evidence (`grounds`).

```sh
botty-shop trace-back tour
```

```text
tour/first: load tour-clean installed 9471898
  rally-v2 (receipt 06a16ac)
  REQUIREMENT  AT RELEASE  NOW           EVIDENCE
  car.engine   accept      accept        inspections/rally-v2-engines.json
  WheelFL.fit  accept      needs-review  inspections/godot-rally-v2.png
tour/second: load tour-old installed 54695b3
  rally-v1 (receipt c00115e)
  REQUIREMENT  AT RELEASE  NOW     EVIDENCE
  car.engine   accept      accept  inspections/rally-v1-engines.json
  WheelFL.fit  accept      accept  inspections/godot-rally-v1.png
```

The second installation traces to Rally v1 even though its package was built for Rally v2, and Rally v1's evidence is intact. `--json` carries each attachment's SHA-256 for checking against what reviewers saw. [Provenance](provenance.md) follows the current installation further, with the signer and a verdict for every link down to the source files.

## As-built answers from the log

Each `register-load` and `service` call is one logged transaction, so `log --since rally-v2` lists the three loads, both installations and the withdrawal in order. `impact` and `trace-back` take `--as-of` like the review queries ([Core model](model.md#the-transaction-log)). As of Rally v2's release, no package had shipped:

```sh
botty-shop impact nose.stock@1 --as-of rally-v2
```

```text
nose.stock@1
CANDIDATE  NAMES   STATUS    PATHS
9e82c51    street  released  Front
b7f3eae    stock   released  Front
EDITION    AS DESIGNED  INSTALLATION  LOADS
rally-v1   Front        unknown       -
street-v1  Front        unknown       -
no loads, no saves, no orders
```

Rally v2 drops out: it neither selects the stock nose nor had a load run its bytes. `trace-back tour --as-of rally-v2` prints `no installations`. `verify rally-v2` still replays the release, because loads and installations never change a release record.
