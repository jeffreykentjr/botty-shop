# Refusal codes

A refused operation exits with status 1 and prints its message on stderr. With `--json` it also prints an error object on stdout, and over MCP the same object is the tool result's `structuredContent` with `isError: true`:

```sh
botty-shop --json show rally-v9
```

```json
{
  "code": "unknown-handle",
  "handle": "rally-v9",
  "kind": "candidate",
  "message": "Unknown candidate rally-v9",
  "suggestions": []
}
```

`code` and the detail fields are stable; the message is for people. Scripts and agents should branch on `code`. [Troubleshooting](troubleshooting.md) covers the failures new users hit most.

## Project and runtime

| Code | Meaning | What to do |
| --- | --- | --- |
| `project-not-found` | The `--project` directory does not exist. | Fix the path, or run `init` to create the project there. |
| `no-catalog` | The project directory has no `botty.json`. | Run `init` there, or point `--project` at an existing project. |
| `node-not-found` | No `node` on PATH, or it would not start. Composing and measuring need it. | Install Node.js 22.12 or later and put it on PATH. |
| `node-too-old` | `node --version` is older than 22.12. | Upgrade Node.js; the detail gives `required` and `found`. |
| `missing-object` | A stored GLB under `.botty-shop/objects`, named by its digest, is missing; the detail gives `sha256`, `record` and `path`. | Run the `propose` that composed it again: the candidate is content-addressed, so this writes the identical GLB and adds no new candidate. Or restore `.botty-shop/objects` from a complete copy. |
| `lfs-pointer` | A part file is an unfetched Git LFS pointer, not a GLB. | Run `git lfs pull` in the repository that holds the project. |
| `path-outside-project` | A file argument resolves outside the project directory. | Copy the file into the project and name it by its path there. |
| `catalog-changed` | `botty.json` changed while a command was composing its GLB. | Run the command again. |
| `error` | A failure without its own code, such as an I/O error. | Read the message. |

## Signing and trust

| Code | Meaning | What to do |
| --- | --- | --- |
| `unsigned-write` | A write ran with no signer. | Set `BOTTY_SHOP_SIGNER` or pass `--signer`. |
| `unknown-key` | No key of that name in the keys directory. | `botty-shop key new NAME`, or point `BOTTY_SHOP_KEYS` at the directory that has it. |
| `key-exists` | `key new` would overwrite an existing key. | Use the existing key, or choose another name. |
| `keys-inside-project` | The keys directory is inside the project. | Keep keys outside the project; set `BOTTY_SHOP_KEYS` elsewhere. |
| `invalid-signer-name` | A signer name is empty, too long, has a slash or starts with a dot. | Use up to 64 characters, no slashes, no leading dot. |
| `invalid-public-key` | `trust --key` is not 64 hex digits of an Ed25519 key. | Copy the key `key new` or `key show` printed. |
| `no-signers` | `botty.json` pins no signers yet. | `botty-shop trust NAME --role release-manager`, signed as `NAME`. |
| `untrusted-signer` | The signer is not pinned, or signed with a key other than the one pinned for that name. | `trust` the signer; for a replaced key, re-pin it with `trust NAME --key KEY` as a release manager, or restore the old key. |
| `unknown-signer` | `untrust` names a signer that is not pinned. | Check `trust` output for the pinned names. |
| `signer-mismatch` | A record names an author or observer other than its signer. | Sign as the author, or name yourself as the author. |
| `lacks-authority` | The signer lacks the role the action needs: `release-manager` to change signers or policy or to attest, the policy's concession role to concede, `packager` to sign a load. | Sign as someone with the role, or have a release manager grant it with `trust NAME --role ROLE`. |
| `last-release-manager` | The change would leave no `release-manager`. | Give another signer the role first. |
| `catalog-drift` | `signers` or `policy` in `botty.json` changed by hand since the last logged write. | Undo the hand edit and make it with `trust`, `untrust` or `policy`. |
| `invalid-signature` | A signed envelope does not verify against a pinned signer, or the load it covers changed after signing. | Sign the file again with `key sign` as a pinned signer. |
| `unsigned-load` | A package load has no `load.dsse.json`. | Sign `load.json` as a packager; `tools/package_car.py` does this. |

## Handles, names and arguments

| Code | Meaning | What to do |
| --- | --- | --- |
| `unknown-handle` | No record matches the handle; the detail may list `suggestions`. | Check `list`; use a name, a six-character hex prefix, `CANDIDATE/LABEL`, `CANDIDATE/N` or `CANDIDATE:SCOPE`. |
| `ambiguous-handle` | A handle matches more than one record. | Use a longer prefix or a name; the message lists the matches. |
| `invalid-name` | A name or label is not letters, digits, `-` and `_`, or could be read as a hex prefix. | Include at least one character outside `0-9a-f`. |
| `name-taken` | The name already names another candidate, or the label is used in that review. | Choose another name. |
| `nothing-to-name` | `check --name`: `check` stores no candidate. | Use `propose --name`. |
| `unnamed-edition` | `publish` needs an edition name and the candidate has none, or several. | Give the edition name as the second argument. |
| `unknown-edition` | No edition of that name. | Check `list editions`. |
| `unknown-glb` | No release has those GLB bytes. | Check the file or digest. |
| `unknown-scope` | The requirement is not in the policy or review. | Check `policy` for the requirement names. |
| `unknown-input` | `--depends-on` names no input of the candidate. | Use `part:POSITION` or `mount:POSITION` from the candidate's BOM. |
| `unknown-field` | `--fields` names a key the result does not have. | The message lists the keys. |
| `unsupported-filter` | `--status` on a command whose result has no status rows. | Drop `--status`. |
| `conflicting-options` | Options that cannot go together, such as `--at-release` with `--as-of`, or `--pack` without `--platform` and `--build`. | Follow the message. |
| `invalid-reference` | `--as-of` is not an edition, `tx:N` or a UTC date or time. | Use one of those forms. |
| `unknown-transaction` | `tx:N` is beyond the newest transaction. | The message names the newest. |
| `predates-log` | The reference falls inside the `import` transaction of a ledger kept before the log. | Use a later reference. |
| `invalid-policy-edit` | A `policy` flag is malformed or names an unknown condition. | Use `SCOPE.KEY=VALUE` with `revision`, `camera`, `lighting`, `fit_plan`, `approver_role`, `loaded` or `independent`. |

## Review and release

| Code | Meaning | What to do |
| --- | --- | --- |
| `release-blocked` | `publish` found a requirement without a live accepted decision, or an open reject. | Record evidence and decisions for the listed requirements; see [Release gating](release.md). |
| `open-nonconformance` | The candidate has an open NCR. | Repair and `reinspect`, or grant a `concession`; see [Nonconformance](nonconformance.md). |
| `acceptance-lacks-evidence` | An accept cites no observation that meets the requirement's conditions, or the author lacks the approver role. | Cite an observation that meets them; the message lists each gap. |
| `invalid-support` | `--support` names a record that is not an observation of that requirement. | Cite an observation of the same requirement. |
| `withdrawn-support` | `--support` names a withdrawn observation. | Record a new observation. |
| `stale-supersedes` | A decision already stands on the requirement, or `--supersedes` names one that no longer stands. | Pass `--supersedes current`. |
| `not-in-review` | The record belongs to another candidate's review. | Name a record of this candidate. |
| `already-withdrawn` | The record is already withdrawn. | Nothing to do. |
| `not-withdrawable` | Only observations and decisions can be withdrawn. | Name an observation or decision. |
| `not-released` | `--at-release` needs a published edition. | Name an edition, or drop `--at-release`. |
| `new-measurement-required` | A change touches a part or mount the cited fit evidence measured. | Measure the new candidate with `inspect-fit`. |
| `edition-immutable` | The edition name is already published for another candidate or target. | Choose another edition name. |
| `already-attested` | Another signer already attested the edition. | Nothing to do; `verify` checks the existing attestation. |
| `effectivity-conflict` | A scheduled or queued selection conflicts with effectivity in force for that build. | Check `orders` for the build. |
| `conflicting-order` | Two effectivity records choose different parts at one position in one build. | Narrow one record's build range. |
| `cyclic-supersession` | The successor already leads back to the part it replaces. | Name a different successor. |
| `save-changed` | The saved car's history moved since you read it. | Pass the current event as `--previous`. |

## Catalog edits

| Code | Meaning | What to do |
| --- | --- | --- |
| `part-redefined` | `add-part` would change an existing part revision. | Add a new revision. |
| `pin-mismatch` | A file's bytes no longer match its pin. | Put the changed file at a new path and add a new revision. |
| `preflight` | The catalog or selection failed preflight; `violations` lists each one. | See [Preflight codes](#preflight-codes). |

## Ledger integrity

These mean the ledger or the stored files no longer match what was logged. `verify` names each problem.

| Code | Meaning | What to do |
| --- | --- | --- |
| `digest-mismatch` | A record, attachment or release binding differs from its logged digest. | Restore the project directory from a copy; run `verify`. |
| `unlogged-record` | A record was written outside the transaction log. | Restore the project directory from a copy. |
| `immutable-conflict` | An immutable record or file already exists with different contents. | Restore the project directory from a copy. |
| `malformed-record` | A stored record does not parse. | Restore the project directory from a copy. |
| `verification-failed` | `verify` found a problem; the detail is its full report. | Read the report. |

## Preflight codes

`check` and `propose` validate the catalog and selection before composing a GLB. Each violation is a `PreflightError` in [`src/preflight.rs`](https://github.com/jeffreykentjr/botty-shop/blob/main/src/preflight.rs) with a stable code, path and detail, and one run reports them all. In a project from `init`:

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
| Catalog | `invalid-catalog`, `unsupported-schema`, `schema-feature`, `no-mounts`, `invalid-identifier`, `empty-rule`, `inert-rule`, `trim-invalid` |
| Selection | `malformed-argument`, `unknown-trim`, `unknown-finish`, `unknown-mount`, `unknown-part`, `unknown-request`, `missing-selection`, `undeclared-occurrence`, `kind-mismatch`, `missing-required`, `excluded-option` |
| Assemblies and geometry | `invalid-assembly`, `cycle`, `reserved-separator`, `duplicate-placement`, `invalid-rotation`, `non-finite` |
| Sources and revisions | `stale-pin`, `missing-source`, `revision-rebind`, `source-rebind` |
| Change orders | `preserve-without-baseline`, `preserved-changed`, `request-baseline`, `unknown-alternative` |
