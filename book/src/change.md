# Change control

Change control decides which cars a part change reaches and records which builds got it. A change request (ECR) lists alternatives against a baseline; a change order (ECO) carries one out as a new release candidate; an effectivity record limits it to one pack, platform and build range, enforced by publication and the package queue. Where-used and impact list what carries a part revision.

## Worked example: a sport nose for winter Rally

Run these in the `my-garage` project from the [five-minute demo](demo.md).

### Raise the change request

The request starts from Rally v1's released candidate.

```sh
baseline=$(botty-shop history rally-v1 | jq -r .at_release.candidate)
botty-shop request winter "$baseline" "Try the sport nose for winter Rally" \
  --alternative fleet --alternative rally
```

```json
{
  "alternatives": ["fleet", "rally"],
  "baseline": "b7f3eae…",
  "brief": "Try the sport nose for winter Rally",
  "request": "winter"
}
```

### Issue the change order

`--set` replaces the revision at one occurrence. `--preserve` requires an occurrence's revision, geometry and mount to match the baseline. `--request` links the order to the request, which must share its baseline.

```sh
new=$(botty-shop propose rally --request winter --baseline "$baseline" \
  --preserve Body --set Front=nose.sport@2 \
  --intent "Sport nose for the winter pack" | jq -r .candidate)
botty-shop history "$new" | jq .bom.work_order
```

```json
{
  "baseline": "b7f3eae…",
  "intent": "Sport nose for the winter pack",
  "preserve": ["Body"],
  "request": "winter"
}
```

The candidate ID is the digest of this BOM, so reissuing the same change order returns the same candidate.

Preflight rejects a change order that alters a preserved occurrence or cites a request with a different baseline, before any GLB is built. Violations go to stdout as JSON and to stderr as lines:

```sh
botty-shop propose rally --baseline "$baseline" --preserve Front --set Front=nose.sport@2 > /dev/null
```

```text
Error: Preflight found 1 violation
  [preserved-changed] Front: Preserved occurrence Front changed revision
```

### Compare against the baseline

```sh
botty-shop compare "$baseline" "$new" | jq '{changed, selections}'
```

```json
{
  "changed": ["export", "part:Front"],
  "selections": [
    { "after": "nose.sport@2", "before": "nose.stock@1", "role": "Front" }
  ]
}
```

`compare` also lists which baseline observations still match their inputs ([reusing evidence](inspection.md#reusing-evidence)).

### Record the disposition

Each alternative gets a disposition and a target (family, trim or stage). An accept names the candidate that implements it.

```sh
botty-shop resolve-request winter fleet artist reject family > /dev/null
botty-shop resolve-request winter rally artist accept winter-pack --candidate "$new" > /dev/null
botty-shop handoff winter-pack
```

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
stock=$(botty-shop history rally-v1 | jq -r .at_release.candidate)
sport=$(botty-shop history rally-v2 | jq -r .at_release.candidate)
botty-shop schedule winter-nose "$stock" "$sport" maker "Revised grille" \
  --pack winter --platform console --first 1042 --last 1099
```

```json
{
  "author": "maker",
  "baseline": "b7f3eae…",
  "candidate": "dafcd13…",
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
botty-shop orders rally winter console 1041   # []
botty-shop orders rally winter console 1042 | jq -c '.[] | {name, first, last, to: .changes.Front.to.id}'
```

```text
{"name":"winter-nose","first":1042,"last":1099,"to":"nose.sport@2"}
```

A targeted publication checks effectivity inside the release transaction. The stock car cannot ship as build 1050:

```sh
botty-shop publish "$stock" winter-1050 --pack winter --platform console --build 1050
```

```text
Error: Effectivity requires a different selection:
  winter-nose: Front requires nose.sport@2, candidate selects nose.stock@1
```

The sport-nose candidate publishes, and its release record lists the satisfied records under `orders`:

```sh
botty-shop publish "$sport" winter-1042 --pack winter --platform console --build 1042 \
  | jq '{edition, orders: [.orders[].name]}'
```

```json
{ "edition": "winter-1042", "orders": ["winter-nose"] }
```

### Roll back part of the range

Suppose build 1081 is queued for console and desktop, then the grille is pulled from console builds 1080 to 1099. A second effectivity record reverses the change and supersedes the first within its range.

```sh
botty-shop queue-package console-1081 "$sport" winter console 1081 > /dev/null
botty-shop queue-package desktop-1081 "$sport" winter desktop 1081 > /dev/null
botty-shop schedule restore "$sport" "$stock" maker "Roll back the grille" \
  --pack winter --platform console --first 1080 --last 1099 --supersedes winter-nose > /dev/null
botty-shop package-queue --order restore
```

```json
[
  {
    "build": 1081,
    "candidate": "dafcd13…",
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
botty-shop orders rally winter console 1060 | jq -c '[.[] | {name, to: .changes.Front.to.id}]'
botty-shop orders rally winter console 1085 | jq -c '[.[] | {name, to: .changes.Front.to.id}]'
```

```text
[{"name":"winter-nose","to":"nose.sport@2"}]
[{"name":"restore","to":"nose.stock@1"}]
```

## Where-used

The stock nose is still on two editions; `winter-1042` carries the sport nose. `source` names each use's file:

```sh
botty-shop where-used nose.stock@1 | jq -c '.uses[] | {edition, path, source: .source.file}'
```

```text
{"edition":"rally-v1","path":["Front"],"source":"parts/rally-v1.glb"}
{"edition":"street-v1","path":["Front"],"source":"parts/rally-v1.glb"}
```

Paths are full occurrence paths, such as `["FrontAxle", "Left"]` inside an assembly. [`impact`](traceability.md#impact-of-a-part-revision) follows a revision into packaged builds and saved cars.
