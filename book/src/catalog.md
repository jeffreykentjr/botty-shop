# botty.json

`botty.json` in the project directory is the catalog: the parts a car can use, how they are selected, the release policy and the trusted signers. `botty-shop schema` prints its JSON Schema, which is also in the repository as [`docs/catalog.schema.json`](https://github.com/jeffreykentjr/botty-shop/blob/main/docs/catalog.schema.json). [Authoring and tools](authoring.md) walks through writing one.

`init` writes the starter catalog. `add-part`, `policy`, `trust` and `untrust` edit it for you, and every write logs the catalog it ran under. Edit the rest by hand. Changes to `signers` or `policy` must go through `trust`, `untrust` or `policy`, signed by a release manager; a hand edit to either is refused with `catalog-drift` on the next write.

## Top-level keys

| Key | Required | Holds |
| --- | --- | --- |
| `schema_version` | yes | `1`, or `2` for nested assemblies and option rules |
| `slots` | yes | each top-level mount position and the part kind it accepts, such as `"WheelFL": "wheel"` |
| `parts` | yes | part revisions, keyed `name@revision`: kind, source and supplier frame ([Parts](#parts)) |
| `pins` | yes | the SHA-256 of every source file and external texture, keyed by path in the project |
| `base` | yes | the default selection for every slot, such as `"Front": "nose.stock@1"` |
| `trims` | yes | named variants, each a `select` map of overrides on `base` |
| `finishes` | yes | named paint ([Finishes](#finishes)) |
| `policy` | no | the release policy described in [Release gating](release.md) ([Policy](#policy)) |
| `rules` | no | option rules ([Rules](#rules)); schema version 2 |
| `motion` | no | how each wheel position moves in the game, read by [`fit-map`](inspection.md#every-orderable-car-the-fit-map) ([Motion](#motion)) |
| `assemblies` | no | revisioned sub-assemblies with their own children ([Assemblies](#assemblies)); schema version 2 |
| `signers` | no | who may sign the project's transactions, with public keys and roles ([Signers](#signers)) |

## Parts

Each entry under `parts` is keyed `name@revision`, such as `nose.sport@2`:

| Field | Required | Holds |
| --- | --- | --- |
| `kind` | yes | the part kind, matched against the slot or assembly child it fills |
| `source` | yes | `{"type": "subtree", "file": …, "node": …}` for one node and its children, or `{"type": "whole", "file": …}` for the rigid scene |
| `forward` | no | `-Z` (default) or `+Z`: the supplier's forward direction in a Y-up source |
| `interface_m` | no | supplier interface dimensions in meters, keyed by characteristic, such as a bead diameter |

Parts use meters, +Y up, −Z forward, −X left. Once a candidate uses a revision, its source is frozen: change the bytes, node or frame under a new revision.

## Finishes

| Field | Required | Holds |
| --- | --- | --- |
| `material` | yes | the glTF material name to paint |
| `rgba` | yes | four numbers from 0 to 1 |
| `roles` | no | occurrences the finish is limited to |

## Policy

| Field | Required | Holds |
| --- | --- | --- |
| `required` | yes | requirement names that need a live accept decision before `publish`, such as `WheelFL.fit` |
| `requirements` | no | conditions per requirement (below) |
| `concessions` | no | the role that may grant a [concession](nonconformance.md#concession) on a requirement, such as `"car.clearance": "quality"` |

Each entry in `requirements` restricts which observations meet it ([Requirement conditions](inspection.md#requirement-conditions)):

| Field | An observation meets it when |
| --- | --- |
| `revision` | it was recorded with `--requirement` naming this revision; required once a requirement has conditions |
| `camera`, `lighting` | it, and every observation it derives from, used this camera or lighting |
| `fit_plan` | it cites a passing fit report against this plan digest |
| `loaded` | it cites a registered package load |
| `approver_role` | the deciding author holds this role |
| `independent` | its observer, and the observer of every source it derives from, is not the deciding author |

`botty-shop policy` prints the policy; `--require`, `--unrequire`, `--condition SCOPE.FIELD=VALUE` and `--concession SCOPE=ROLE` edit it.

## Rules

Option rules need schema version 2. Each is keyed by a name:

| Field | Required | Holds |
| --- | --- | --- |
| `when` | yes | selections that trigger the rule, such as `{"Front": "nose.sport@2"}` |
| `requires` | no | selections that must also be made |
| `excludes` | no | selections the trigger rules out |

Preflight reports a missing requirement as `missing-required`, an excluded choice as `excluded-option`, and a rule that names a position or part that does not exist as `inert-rule`.

## Motion

Keyed by wheel position:

| Field | Required | Holds |
| --- | --- | --- |
| `basis` | yes | the requirement or file these numbers come from |
| `steer_max_rad` | no | largest steering angle either side of straight ahead, in radians |
| `travel_m` | no | upward suspension travel, in meters |
| `min_clearance_m` | no | smallest radial clearance that counts as a fit, in meters |
| `mates` | no | occurrences that meet the wheel by design, such as its axle |

## Assemblies

Schema version 2. Each entry is keyed `name@revision` with a `kind` and `children`. A child has a `kind`, a `part` (a part or assembly revision) and an optional `frame`, `{"translation_m": [x, y, z], "rotation_xyzw": [x, y, z, w]}`. The BOM names a child by joining the path with `__`, such as `FrontAxle__Left`. [Nested assemblies](authoring.md#nested-assemblies) has an example.

## Signers

Keyed by the name each signer signs as:

| Field | Required | Holds |
| --- | --- | --- |
| `public_key` | yes | the Ed25519 public key as 64 hex digits |
| `roles` | no | roles such as `maker`, `inspector`, `release-manager` or `packager`; a requirement's `approver_role` and a policy's `concessions` name one of these |

`init` pins `BOTTY_SHOP_SIGNER` as `release-manager`. A catalog that pins nobody, such as one a `prepare` script wrote, refuses every write with `no-signers` until a `trust` pins the signer running it. After that, changing `signers` or `policy` takes the `release-manager` role, and the catalog must keep at least one release manager. `register-load` accepts loads signed by a `packager`, and `attest` takes a release manager. [Signed transactions](model.md#signed-transactions) explains how the ledger checks each signature against the signers in force when it was written.
