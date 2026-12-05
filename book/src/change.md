# Change control

Change control decides which cars a part change reaches and records which builds got it. A change request (ECR) lists alternatives against a baseline; a change order (ECO) carries one out as a new release candidate; an effectivity record limits it to one pack, platform and build range, enforced by publication and the package queue. Where-used and impact list what carries a part revision.

## Worked example: a sport nose for winter Rally

Run these in the `my-garage` project from the [five-minute demo](demo.md).

### Raise the change request

The request starts from Rally v1's released candidate; commands that take a candidate also take an edition name.

```sh
botty-shop request winter rally-v1 "Try the sport nose for winter Rally" \
  --alternative fleet --alternative rally
```

```json
{
  "alternatives": ["fleet", "rally"],
  "baseline": "b7f3eae20f7371cba21ec80582571f096c44ac93a369e1abab894cd9fd1a3b79",
  "brief": "Try the sport nose for winter Rally",
  "request": "winter"
}
```

### Issue the change order

`--set` replaces the revision at one occurrence. `--preserve` requires an occurrence's revision, geometry and mount to match the baseline. `--request` links the order to the request, which must share its baseline.

```sh
botty-shop propose rally --request winter --baseline rally-v1 \
  --preserve Body --set Front=nose.sport@2 \
  --intent "Sport nose for the winter pack" --name winter-sport
```

```json
{
  "bom": {
    …
    "work_order": {
      "baseline": "b7f3eae20f7371cba21ec80582571f096c44ac93a369e1abab894cd9fd1a3b79",
      "intent": "Sport nose for the winter pack",
      "preserve": ["Body"],
      "request": "winter"
    }
  },
  "candidate": "302c3ea5bb931f927afc13cd45e0e5455cdcb96aa8445ad3496de195118c8480",
  "stored": true
}
```

The candidate ID is the digest of this BOM, so reissuing the same change order returns the same candidate. `--name` labels it `winter-sport` for the commands below; the label is not part of the BOM.

Preflight rejects a change order that alters a preserved occurrence or cites a request with a different baseline, before any GLB is built. Violations go to stdout as JSON and to stderr as lines:

```sh
botty-shop propose rally --baseline rally-v1 --preserve Front --set Front=nose.sport@2
```

```text
{
  "violations": [
    {
      "code": "preserved-changed",
      "path": "Front",
      "detail": "Preserved occurrence Front changed revision"
    }
  ]
}
Error: Preflight found 1 violation
  [preserved-changed] Front: Preserved occurrence Front changed revision
```

### Compare against the baseline

```sh
botty-shop compare rally-v1 winter-sport
```

```json
{
  …
  "changed": ["export", "part:Front"],
  …
  "selections": [
    { "after": "nose.sport@2", "before": "nose.stock@1", "role": "Front" }
  ]
}
```

`compare` also lists which baseline observations still match their inputs ([reusing evidence](inspection.md#reusing-evidence)).

### Record the disposition

Each alternative gets a disposition and a target (family, trim or stage). An accept names the candidate that implements it.

```sh
botty-shop resolve-request winter fleet artist reject family
botty-shop resolve-request winter rally artist accept winter-pack --candidate winter-sport
botty-shop handoff winter-pack
```

Each `resolve-request` prints its stored disposition. The handoff:

```json
{
  "choices": [
    {
      "baseline": "b7f3eae…",
      "brief": "Try the sport nose for winter Rally",
      "changed_inputs": ["export", "part:Front"],
      "decision": {
        "alternative": "rally",
        "author": "artist",
        "candidate": "302c3ea…",
        "request": "winter",
        "scope": "winter-pack",
        "verdict": "accept"
      },
      "request": "winter",
      "selected_parts": [
        { "after": "nose.sport@2", "before": "nose.stock@1", "role": "Front" }
      ],
      "trim": "rally"
    }
  ],
  "scope": "winter-pack"
}
```

`handoff TARGET` returns one target's dispositions (stored under `scope`) for the next artist or agent. `handoff family` returns only the rejected fleet alternative.

## Effectivity

`schedule` writes an effectivity record: the selection difference between two candidates, for one trim, pack, platform and inclusive build range. Here the stock nose becomes the sport nose for builds 1042 through 1099.

```sh
botty-shop schedule winter-nose rally-v1 rally-v2 maker "Revised grille" \
  --pack winter --platform console --first 1042 --last 1099
```

```json
{
  "author": "maker",
  "baseline": "b7f3eae…",
  "candidate": "569217f…",
  "changes": {
    "Front": {
      "from": { "id": "nose.stock@1", … },
      "to": { "id": "nose.sport@2", … }
    }
  },
  "first": 1042,
  "last": 1099,
  "name": "winter-nose",
  "pack": "winter",
  "platform": "console",
  "reason": "Revised grille",
  "supersedes": null,
  "trim": "rally"
}
```

`orders` lists the records in force for one build:

```sh
botty-shop orders rally winter console 1041
botty-shop orders rally winter console 1042
```

Build 1041 has none (`[]`). Build 1042 has one:

```json
[
  {
    "author": "maker",
    …
    "changes": { "Front": { "from": { "id": "nose.stock@1", … }, "to": { "id": "nose.sport@2", … } } },
    "first": 1042,
    "last": 1099,
    "name": "winter-nose",
    …
  }
]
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

```json
{
  …
  "edition": "winter-1042",
  …
  "orders": [{ "name": "winter-nose", … }],
  …
}
```

### Roll back part of the range

Suppose build 1081 is queued for console and desktop, then the grille is pulled from console builds 1080 to 1099. A second effectivity record reverses the change and supersedes the first within its range.

```sh
botty-shop queue-package console-1081 rally-v2 winter console 1081
botty-shop queue-package desktop-1081 rally-v2 winter desktop 1081
botty-shop schedule restore rally-v2 rally-v1 maker "Roll back the grille" \
  --pack winter --platform console --first 1080 --last 1099 --supersedes winter-nose
botty-shop package-queue --order restore
```

```json
[
  {
    "build": 1081,
    "candidate": "569217f…",
    "conflicts": [
      {
        "order": "restore",
        "position": "Front",
        "required": { "id": "nose.stock@1", … },
        "selected": { "id": "nose.sport@2", … }
      }
    ],
    "job": "console-1081",
    "pack": "winter",
    "platform": "console",
    "sha256": "947189…",
    "status": "requires restaging",
    "trim": "rally"
  }
]
```

The console job needs restaging; the desktop job is outside the range and stays current. The queue record is unchanged, so it still shows what was staged. Effectivity now splits at build 1080:

```sh
botty-shop orders rally winter console 1060
botty-shop orders rally winter console 1085
```

Build 1060 still gets `winter-nose`, whose `to` is `nose.sport@2`; build 1085 gets `restore`, whose `to` is `nose.stock@1`.

## Where-used

The stock nose is still on two editions; `winter-1042` carries the sport nose. `source` names each use's file:

```sh
botty-shop where-used nose.stock@1
```

```json
{
  "part": "nose.stock@1",
  "uses": [
    { …, "edition": "rally-v1", "path": ["Front"], …, "source": { "file": "parts/rally-v1.glb", … } },
    { …, "edition": "street-v1", "path": ["Front"], …, "source": { "file": "parts/rally-v1.glb", … } }
  ]
}
```

Paths are full occurrence paths, such as `["FrontAxle", "Left"]` inside an assembly. [`impact`](traceability.md#impact-of-a-part-revision) follows a revision into packaged builds and saved cars.
