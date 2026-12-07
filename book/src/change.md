# Change control

Change control decides which cars a part change reaches and records which builds got it. A change request (ECR) lists alternatives against a baseline; a change order (ECO) carries one out as a new release candidate; an effectivity record limits it to one pack, platform and build range, enforced by publication and the package queue. Where-used and impact list what carries a part revision.

## Worked example: a sport nose for winter Rally

**Before you start:** run from the checkout, signing as the demo's maker (`export BOTTY_SHOP_SIGNER="showcase maker"`, [Replay a release](demo.md#replay-a-release)). A fresh showcase project keeps Rally v2's fit evidence and the original policy. An artist rules on the request and a maker schedules the change; make their keys and pin them:

```sh
python3 tools/showcase.py winter-garage
cd winter-garage
botty-shop key new artist maker
botty-shop trust artist maker
```

```text
Released Street v1, Rally v1 and Rally v2 in winter-garage.
Rejected the oversized tires on the Panel Van and released it on its stock tires in winter-garage/van:
  botty-shop --project winter-garage/van list candidates

43e99a7a29819af0773316c272f1cf1bfa20c69d51cb965dc8c40d78fc77d023  artist
f1d28f7ff2dabe724df3047fde054a3f7d70affc76824d31e0ef870c61f888e5  maker

SIGNER            PUBLIC KEY        ROLES
artist            43e99a7a29819af0  -
engine rehearsal  3b8e331da0776fc7  inspector
fit inspector     e09e3a140f54b345  inspector
maker             f1d28f7ff2dabe72  -
showcase maker    163d72aa619009db  maker, release-manager
track packager    cf9de2f1a303de5c  packager
```

### Raise the change request

The request starts from Rally v1's released candidate; commands that take a candidate also take an edition name.

```sh
botty-shop request winter rally-v1 "Try the sport nose for winter Rally" \
  --alternative fleet --alternative rally
```

```text
request winter on rally-v1: Try the sport nose for winter Rally
alternatives fleet, rally
```

### Issue the change order

`--set` replaces the revision at one occurrence. `--preserve` requires an occurrence's revision, geometry and mount to match the baseline. `--request` and `--alternative` link the order to the alternative it implements; the request must share its baseline and offer that alternative.

```sh
botty-shop propose rally --request winter --alternative rally --baseline rally-v1 \
  --preserve Body --set Front=nose.sport@2 \
  --intent "Sport nose for the winter pack" --name winter-sport
```

```text
stored winter-sport (trim rally)
candidate   3d2e689
change      Sport nose for the winter pack
            baseline rally-v1; preserves Body; request winter, alternative rally
sha256      9471898 (202444 bytes)
validation  0 errors, 0 warnings (Khronos glTF Validator 2.0.0-dev.3.10)
POSITION  PART          WAS
Body      body.rally@1
Front     nose.sport@2  nose.stock@1
WheelFL   wheel.fl@1
…
```

The candidate ID is the digest of the BOM, which holds the change order, so reissuing the same change order returns the same candidate, whether the baseline is named `rally-v1` or by its digest. The name is not part of the BOM.

Preflight rejects a change order that alters a preserved occurrence or cites a request with a different baseline, before any GLB is built:

```sh
botty-shop propose rally --baseline rally-v1 --preserve Front --set Front=nose.sport@2
```

```text
Error: Preflight found 1 violation
  [preserved-changed] Front: Preserved occurrence Front changed revision
```

With `--json` the same report is `{"code": "preflight", "violations": [{"code": "preserved-changed", "path": "Front", …}]}` on stdout.

### Compare against the baseline

```sh
botty-shop compare rally-v1 winter-sport
```

```text
changed inputs  export, part:Front
POSITION  BEFORE        AFTER
Front     nose.stock@1  nose.sport@2
OBSERVATION      SCOPE        DEPENDS ON  INPUTS MATCH
rally-v1/engine  car.engine   export      no
rally-v1/fit     WheelFL.fit  export      no
```

The observation rows show which baseline observations still match their inputs ([reusing evidence](inspection.md#reusing-evidence)).

A request alternative is also a candidate handle: `REQUEST:ALTERNATIVE` names the one candidate proposed for it, so this prints the same report:

```sh
botty-shop compare rally-v1 winter:rally
```

```text
changed inputs  export, part:Front
POSITION  BEFORE        AFTER
Front     nose.stock@1  nose.sport@2
OBSERVATION      SCOPE        DEPENDS ON  INPUTS MATCH
rally-v1/engine  car.engine   export      no
rally-v1/fit     WheelFL.fit  export      no
```

An alternative with two proposals is refused with `ambiguous-handle`, which lists both.

### Record the disposition

Each alternative gets a disposition and a target (family, trim or stage). An accept applies to the candidate proposed for that alternative. When several were proposed, `resolve-request` refuses with `ambiguous-handle` and lists them, and `--candidate` names the one to accept; `show-request` lists every proposal.

```sh
botty-shop resolve-request winter fleet artist reject family
botty-shop resolve-request winter rally artist accept winter-pack
botty-shop show-request winter
botty-shop handoff winter-pack
```

```text
winter: fleet rejected for family by artist
winter: rally accepted for winter-pack by artist (candidate winter-sport)

winter  baseline rally-v1  "Try the sport nose for winter Rally"
ALTERNATIVE  CANDIDATE     GLB SHA256  DISPOSITION  INTENT
fleet        -             -           reject       -
rally        winter-sport  9471898     accept       Sport nose for the winter pack

winter-pack
REQUEST  ALTERNATIVE  VERDICT  CANDIDATE     SELECTS             BRIEF
winter   rally        accept   winter-sport  Front nose.sport@2  Try the sport nose for winter Rally
```

`handoff TARGET` returns one target's dispositions for the next artist or agent; `--json` adds the changed inputs and each selection's before and after. `handoff family` returns only the rejected fleet alternative.

## Effectivity

`schedule` writes an effectivity record: the selection difference between two candidates, for one trim, pack, platform and inclusive build range. Here the stock nose becomes the sport nose for builds 1042 through 1099.

```sh
botty-shop schedule winter-nose rally-v1 rally-v2 maker "Revised grille" \
  --pack winter --platform console --first 1042 --last 1099
```

```text
order winter-nose: rally winter console builds 1042-1099
POSITION  FROM          TO
Front     nose.stock@1  nose.sport@2
```

Rerunning the same `schedule` returns the same record. `orders` lists the records in force for one build:

```sh
botty-shop orders rally winter console 1041
botty-shop orders rally winter console 1042
```

```text
no orders in force

ORDER        BUILDS     POSITION  FROM          TO
winter-nose  1042-1099  Front     nose.stock@1  nose.sport@2
```

A targeted publication checks effectivity inside the release transaction. The stock car cannot ship as build 1050:

```sh
botty-shop publish rally-v1 winter-1050 --pack winter --platform console --build 1050
```

```text
Error: Effectivity requires a different selection:
  winter-nose: Front requires nose.sport@2, candidate selects nose.stock@1
```

The sport-nose candidate publishes, and its release record lists the satisfied records under `orders`:

```sh
botty-shop publish rally-v2 winter-1042 --pack winter --platform console --build 1042
```

```text
edition    winter-1042
candidate  569217f, trim rally
glb        .botty-shop/exports/winter-1042.glb
sha256     9471898
receipt    a093ec0 after ledger tx 34
target     winter console build 1042
orders     winter-nose
DECISION    SCOPE        STATUS
rally-v2/3  car.engine   accept
rally-v2/5  WheelFL.fit  accept
```

### Roll back part of the range

Suppose build 1081 is queued for console and desktop, then the grille is pulled from console builds 1080 to 1099. A second effectivity record reverses the change and supersedes the first within its range.

```sh
botty-shop queue-package console-1081 rally-v2 winter console 1081
botty-shop queue-package desktop-1081 rally-v2 winter desktop 1081
botty-shop schedule restore rally-v2 rally-v1 maker "Roll back the grille" \
  --pack winter --platform console --first 1080 --last 1099 --supersedes winter-nose
botty-shop package-queue
```

```text
queued console-1081: rally-v2 for winter console build 1081
queued desktop-1081: rally-v2 for winter desktop build 1081

order restore: rally winter console builds 1080-1099, supersedes winter-nose
POSITION  FROM          TO
Front     nose.sport@2  nose.stock@1

JOB           BUILD                CANDIDATE  STATUS              CONFLICT
console-1081  winter console 1081  rally-v2   requires restaging  restore: Front requires nose.stock@1
desktop-1081  winter desktop 1081  rally-v2   selection current   -
```

The console job needs restaging; the desktop job is outside the range and stays current. `--order restore` limits the queue to jobs one record affects. The queue record is unchanged, so it still shows what was staged. Effectivity now splits at build 1080:

```sh
botty-shop orders rally winter console 1060
botty-shop orders rally winter console 1085
```

```text
ORDER        BUILDS     POSITION  FROM          TO
winter-nose  1042-1099  Front     nose.stock@1  nose.sport@2

ORDER    BUILDS     POSITION  FROM          TO
restore  1080-1099  Front     nose.sport@2  nose.stock@1
```

## Where-used

The stock nose is still on two editions; `winter-1042` carries the sport nose:

```sh
botty-shop where-used nose.stock@1
```

```text
CANDIDATE  STATUS    LEVEL  PATH   ITEM          SOURCE
street-v1  released  1      Front  nose.stock@1  parts/rally-v1.glb
rally-v1   released  1      Front  nose.stock@1  parts/rally-v1.glb
```

Candidates still in review are listed too, with their status; rejected candidates are left out. `winter-sport`, the order the request accepted, carries the sport nose and was never published:

```sh
botty-shop where-used nose.sport@2
```

```text
CANDIDATE     STATUS    LEVEL  PATH   ITEM          SOURCE
rally-v2      released  1      Front  nose.sport@2  parts/rally-v2.glb
winter-1042   released  1      Front  nose.sport@2  parts/rally-v2.glb
winter-sport  open      1      Front  nose.sport@2  parts/rally-v2.glb
```

A part inside an assembly is listed at each level, from the outermost assembly in. In the Panel Van project each tire sits in a wheel assembly. Propose a van with diamond front tires and look the tire up, now and as of the van's release:

```sh
cd van
botty-shop propose panel-van --set WheelFL__Tire=tire.diamond@1 --set WheelFR__Tire=tire.diamond@1 --name diamond-front
botty-shop where-used tire.diamond@1
botty-shop where-used tire.diamond@1 --as-of panel-van
```

```text
stored diamond-front (trim panel-van)
candidate   0c3cb1d
sha256      d01f142 (241544 bytes)
validation  0 errors, 0 warnings (Khronos glTF Validator 2.0.0-dev.3.10)
POSITION              PART
Body                  body.panel-van@1
…

CANDIDATE      STATUS  LEVEL  PATH          ITEM                  SOURCE
diamond-front  open    1      WheelFL       wheel.panel-van-fl@1  assembly
diamond-front  open    2      WheelFL/Tire  tire.diamond@1        parts/tire-diamond.glb
diamond-front  open    1      WheelFR       wheel.panel-van-fr@1  assembly
diamond-front  open    2      WheelFR/Tire  tire.diamond@1        parts/tire-diamond.glb

no released edition or open candidate carries it
```

The tire is found at both levels: the wheel assembly at `WheelFL`, then the tire inside it. Before the proposal no car carried it.

`--as-of` takes an edition, `tx:N` or a UTC time and answers from the ledger as it stood then. `--status unreleased` keeps the candidates not yet released. Paths are full occurrence paths, such as `WheelFL/Tire` inside an assembly. Over MCP, `where-used {"part": "nose.stock@1", "fields": ["edition", "path", "source.file"]}` returns three columns as JSON. [`impact`](traceability.md#impact-of-a-part-revision) follows a revision into packaged builds and saved cars.
