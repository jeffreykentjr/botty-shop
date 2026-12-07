# Troubleshooting

The first-run failures and their fixes. Each failure has a code, printed by `--json` and returned over MCP; [Refusal codes](refusals.md) lists them all.

## Node.js is missing or too old

```text
Error: Node.js 22.12 or later is required to compose and measure cars, and no node is on PATH; install Node.js and run again
```

```text
Error: Node.js 22.12 or later is required to compose and measure cars; node on PATH reports v20.11.1
```

`node-not-found` and `node-too-old`. Install Node.js 22.12 or later from [nodejs.org](https://nodejs.org) or your package manager and make sure `node --version` reports it in the shell, or MCP client, that runs `botty-shop`. Reading commands such as `show`, `why`, `list` and `verify` work without Node.

## No project here

```text
Error: . has no botty.json; run init to start a project there, or point the shop at an existing project
```

```text
Error: No project directory at missing-dir; point the shop at an existing project, or run init to create one
```

`no-catalog` and `project-not-found`. Run the command in the project directory, pass `--project DIR`, or run `botty-shop --project DIR init` to start one. MCP servers start in the client's working directory, so give `--project` an absolute path.

## No signer

```text
Error: propose writes to the ledger; name a signing key with --signer or BOTTY_SHOP_SIGNER
```

`unsigned-write`. Every write is signed. Make a key once and name it:

```sh
botty-shop key new maker
export BOTTY_SHOP_SIGNER=maker
```

For an MCP server, set `BOTTY_SHOP_SIGNER` in the server's environment ([Use from an agent](mcp.md)).

## No key of that name

```text
Error: No signing key named reviewer in /home/me/.config/botty-shop/keys; create one with `botty-shop key new "reviewer"`
```

`unknown-key`. The signer, or the author or observer a command names, has no key in the keys directory. Create it with the command the message gives, or set `BOTTY_SHOP_KEYS` to the directory that holds it. A new key must also be pinned in the project before it can sign: `botty-shop trust reviewer`.

## Not a trusted signer, or a replaced key

```text
Error: tester is not a trusted signer of this project
```

```text
Error: inspector signed with a key botty.json does not pin for inspector
```

`untrusted-signer`. The first means the name is not in `botty.json`'s `signers`; a release manager pins it with `botty-shop trust tester`. The second means the local key differs from the pinned one, as after `key new` on another machine or in another `BOTTY_SHOP_KEYS`. Restore the original key file, or have a release manager pin the new public key; `verify` then lists both keys for that signer:

```sh
botty-shop trust inspector --key 8c67376767a6b5bc758f9b131d50426a17e32e1629d400a2446cae1755b049fa
```

## Unknown handle

```text
Error: Unknown candidate rally-v9
```

`unknown-handle`. With `--json` the error carries `suggestions` when a close name exists. `botty-shop list candidates` and `list editions` show the names in the project. A hex prefix needs at least six characters; a review record is `CANDIDATE/LABEL`, `CANDIDATE/N` or `CANDIDATE:SCOPE`.

## A part file is a Git LFS pointer

`lfs-pointer`. A project kept in Git with LFS was cloned without fetching LFS objects, so a GLB under `parts/` is a small text pointer. Run `git lfs pull` in the repository, then run the command again.

## A stored GLB is missing

`missing-object`. The ledger names a composed GLB by digest under `.botty-shop/objects`, and that file is gone, as when a project was copied without its `.botty-shop` directory. Run the `propose` that composed it again: the candidate is named by its BOM digest, so this writes the identical GLB and adds no new candidate, and `verify EDITION --rebuild` then confirms the released bytes. Or restore `.botty-shop/objects` from a complete copy.

## Hand edits to signers or policy

`catalog-drift`. `botty.json`'s `signers` or `policy` changed outside `trust`, `untrust` and `policy`, so the next write is refused. Undo the hand edit, then make the change with those commands, signed by a release manager.
