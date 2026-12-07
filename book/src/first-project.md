# Your first project

This chapter takes an empty directory to a published edition using only the `botty-shop` binary and the starter kit it embeds. You need `botty-shop` on PATH and Node.js 22.12 or later ([Install](install.md)). Hashes of the starter kit's files match your run; keys, receipts, times and transaction hashes will differ.

## Make signing keys

Every write to the ledger is signed. A command that records an author or observer, such as `evidence` or `decide`, signs with that name's key; every other write signs with the key `BOTTY_SHOP_SIGNER` names. Make a key for yourself and one for an inspector:

```sh
mkdir my-shop
cd my-shop
botty-shop key new maker inspector
export BOTTY_SHOP_SIGNER=maker
```

```text
53dec140ec1ec0d289b9a729515921fbb78a0a3bc9145d025adcafb34af2df79  maker
5160fa382e337658c7efd8989c501a905d13be927345a70e25ec0cf4c25bba8b  inspector
```

Each line is a public key and its name. The private keys are in `~/.config/botty-shop/keys`, or in the directory `BOTTY_SHOP_KEYS` names, never in the project.

## Start the project

```sh
botty-shop init
ls
botty-shop policy
```

```text
catalog  botty.json
trims    street, rally
ASSET-LICENSE.txt
botty.json
parts
required  WheelFL.fit, car.engine
rule      publish needs a live accept decision on each requirement, citing a live observation that meets it
```

`init` writes the starter catalog, `botty.json`, and its three source GLBs in `parts/`, and pins `maker` as the project's release manager. The policy requires two inspections before any car ships: a fit check on the front-left wheel and an engine check of the whole car. [botty.json](catalog.md) describes every key in the catalog.

## Check a car

```sh
botty-shop check street
```

```text
checked trim street; not stored
candidate   ac97d9a
sha256      a639780 (587984 bytes)
validation  0 errors, 0 warnings (Khronos glTF Validator 2.0.0-dev.3.10)
POSITION  PART
Body      body.street@1
Front     nose.stock@1
WheelFL   wheel.fl@1
WheelFR   wheel.fr@1
WheelRL   wheel.rl@1
WheelRR   wheel.rr@1
```

`check` resolves the `street` trim to a part revision at each position, composes the GLB, runs the Khronos validator and stores nothing. `--set Front=nose.sport@2` swaps one part; [Bring a model from an art tool](authoring.md#bring-a-model-from-an-art-tool) adds your own parts with `inspect` and `add-part`.

## Propose a candidate

Pin the inspector so the project accepts their signature, then propose the car under a name later commands can use:

```sh
botty-shop trust inspector
botty-shop propose street --name street-v1 --intent "First street car"
botty-shop coverage street-v1
```

```text
SIGNER     PUBLIC KEY        ROLES
inspector  5160fa382e337658  -
maker      53dec140ec1ec0d2  release-manager
stored street-v1 (trim street)
candidate   6e84ed5
change      First street car
sha256      a639780 (587984 bytes)
validation  0 errors, 0 warnings (Khronos glTF Validator 2.0.0-dev.3.10)
POSITION  PART
Body      body.street@1
Front     nose.stock@1
WheelFL   wheel.fl@1
WheelFR   wheel.fr@1
WheelRL   wheel.rl@1
WheelRR   wheel.rr@1
REQUIREMENT  STATUS     GROUNDS
WheelFL.fit  uncovered  -
car.engine   uncovered  -
```

The candidate is the resolved bill of materials plus its GLB, stored in the ledger. Write the GLB out to look at it in your engine or viewer:

```sh
botty-shop stage street-v1 --to street.glb
```

```text
street.glb
```

## Record evidence and decisions

Publishing now is refused, and the refusal names what is missing:

```sh
botty-shop publish street-v1
```

```text
Error: Release blocked
  required inspections without a live accepted decision: WheelFL.fit, car.engine
```

The inspector records what they saw, each observation labeled so a decision can cite it, and the maker decides each requirement:

```sh
botty-shop evidence street-v1 WheelFL.fit inspector "Front tire clears the arch" \
  --method "Side-view fit inspection" --camera side --label fit-view
botty-shop evidence street-v1 car.engine inspector "Four wheels turn under drive" \
  --method "Drive and steer" --label drive
botty-shop decide street-v1 WheelFL.fit maker accept "Arch clearance accepted" --support fit-view
botty-shop decide street-v1 car.engine maker accept "Drive test accepted" --support drive
```

```text
recorded street-v1/fit-view (#2): WheelFL.fit observation by inspector
recorded street-v1/drive (#3): car.engine observation by inspector
recorded street-v1/4 (#4): accept WheelFL.fit by maker, citing street-v1/fit-view
recorded street-v1/5 (#5): accept car.engine by maker, citing street-v1/drive
```

`street-v1/fit-view` and `street-v1/4` are handles: a candidate, then a label or a position in its review. [Inspection and evidence](inspection.md) covers measured evidence, such as fit reports, attachments and engine captures.

## Publish

```sh
botty-shop publish street-v1
```

```text
edition    street-v1
candidate  6e84ed5, trim street
glb        .botty-shop/exports/street-v1.glb
sha256     a639780
receipt    0cfbb4a after ledger tx 7
DECISION     SCOPE        STATUS
street-v1/4  WheelFL.fit  accept
street-v1/5  car.engine   accept
```

The edition takes the candidate's name unless you give another. Its GLB in `.botty-shop/exports/` is the file you ship. Ask what shipped and why:

```sh
botty-shop show street-v1
botty-shop why street-v1 WheelFL.fit
```

```text
street-v1  candidate 6e84ed5 (trim street)
glb        .botty-shop/exports/street-v1.glb  sha256 a639780
receipt    0cfbb4a
published  2026-12-07T16:02:39.724Z
change     First street car
POSITION  PART           SOURCE
Body      body.street@1  parts/street-v1.glb node Body
Front     nose.stock@1   parts/rally-v1.glb node Front
WheelFL   wheel.fl@1     parts/rally-v1.glb node WheelFL
WheelFR   wheel.fr@1     parts/rally-v1.glb node WheelFR
WheelRL   wheel.rl@1     parts/rally-v1.glb node WheelRL
WheelRR   wheel.rr@1     parts/rally-v1.glb node WheelRR
REQUIREMENT  AT RELEASE  NOW     DECISION     GROUNDS
WheelFL.fit  accept      accept  street-v1/4  street-v1/fit-view
car.engine   accept      accept  street-v1/5  street-v1/drive
WheelFL.fit on street-v1: required, covered, evidence gate open
street-v1/4  accept by maker; 1 of 1 cited observation live
  note: Arch clearance accepted
  street-v1/fit-view  live, applicable, no dependents
    note: Front tire clears the arch
    if withdrawn: decision → needs-review, WheelFL.fit uncovered, gate closed, flags street-v1
```

`verify` checks the whole ledger, every signature and the release:

```sh
botty-shop verify street-v1
```

```text
ledger    8 transactions, hash chain intact, 25 records match their logged digests
head      d9a4e062571729358d1cde6a3054c57727a7de4d75b577f5186b9d863e0b8317
signed    inspector 2 (key 5160fa3), maker 6 (key 53dec14), each trusted when it signed
catalog   signers or policy changed at tx:1 (init), tx:2 (trust)
release   street-v1 replays from receipt 0cfbb4a: 2 of 2 decisions match, gate open, 5 review records
verified  yes
```

## Next

- Change a released car with a baseline and preserved parts: [Change control](change.md).
- Measure clearance instead of eyeballing it: [Inspection and evidence](inspection.md).
- Drive the same project from a coding agent: [Use from an agent](mcp.md).
- Look up a refusal: [Refusal codes](refusals.md) and [Troubleshooting](troubleshooting.md).
