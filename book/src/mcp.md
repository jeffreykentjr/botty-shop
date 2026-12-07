# Use from an agent

`botty-shop mcp` serves every other command except `key` as an MCP tool over stdio, with the same names, arguments and results as the CLI. A coding agent can check, propose, inspect, decide and publish through it; each write is signed and logged like a CLI write.

## Set up

The operator, not the agent, makes the signing keys and pins them, because keys are created only with the CLI. These are the steps from [Your first project](first-project.md), which shows their output:

```sh
botty-shop key new maker inspector
export BOTTY_SHOP_SIGNER=maker
botty-shop --project /abs/path/to/my-shop init
botty-shop --project /abs/path/to/my-shop trust inspector
```

Then register the server with your client. Give `--project` an absolute path, since clients start servers from their own working directory, and name the key that signs writes in `BOTTY_SHOP_SIGNER`. For clients that read an `mcpServers` file:

```json
{
  "mcpServers": {
    "botty-shop": {
      "command": "botty-shop",
      "args": ["--project", "/abs/path/to/my-shop", "mcp"],
      "env": { "BOTTY_SHOP_SIGNER": "maker" }
    }
  }
}
```

For Claude Code:

```sh
claude mcp add botty-shop -e BOTTY_SHOP_SIGNER=maker -- botty-shop --project /abs/path/to/my-shop mcp
```

Keys are read from `~/.config/botty-shop/keys` unless `BOTTY_SHOP_KEYS` names another directory; add `-e BOTTY_SHOP_KEYS=...` or an `env` entry to change it. A tool that records an author or observer, such as `evidence` or `decide`, signs with that name's key, so the server can sign as anyone whose key is in that directory. To limit what an agent can sign, give its server a keys directory that holds only the keys it should use.

If `--project` names a directory without `botty.json`, the server still starts, prints the reason on stderr once, and refuses other tools with `no-catalog` or `project-not-found` until `init` runs.

The agent skill [`skills/botty-shop/SKILL.md`](https://github.com/jeffreykentjr/botty-shop/blob/main/skills/botty-shop/SKILL.md) describes the workflow, handles and refusal codes for agents that load skills. Release archives include it.

## A session

The server reads one JSON-RPC message per line on stdin and writes one reply per line on stdout. In `my-shop`, after the first project's release:

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"example","version":"0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list","arguments":{"kind":"candidates","fields":["names","status","editions"]}}}' \
  | botty-shop --project "$PWD" mcp
```

```text
{"id":1,"jsonrpc":"2.0","result":{"capabilities":{"tools":{}},"instructions":"Botty Shop composes modular game cars from the parts in this project's botty.json, keeps every review in a signed, append-only ledger and releases cars as immutable editions.\n\nWorkflow: inspect a supplier file's node and material names; check a trim and its part choices; propose it as a named candidate; compare it with its baseline; stage its GLB, look at it in the target engine and record evidence; decide each requirement policy lists; then publish an edition. list, show, history and why read what is recorded. Every tool also takes fields, top-level keys or dotted paths into the result or into each row of a table, and status, which keeps rows with that status (unreleased keeps all but released).\n\nHandles: name an edition or candidate (rally-v2), a hex prefix of six or more characters, CANDIDATE/LABEL or CANDIDATE/N for a review record (rally-v2/fit), CANDIDATE:SCOPE for the decision standing on a requirement (rally-v2:WheelFL.fit) or REQUEST:ALTERNATIVE for the candidate proposed for a request alternative (winter:rally).\n\nSigning: every write is signed. A tool that records an author or observer, such as evidence or decide, signs with the key of that name; other writes sign with the key BOTTY_SHOP_SIGNER names in this server's environment. Keys are created only with the CLI: run `botty-shop key new NAME`, then `botty-shop trust NAME --role ROLE` in the project.\n\nFailures carry a stable code in structuredContent.code, such as unsigned-write or no-catalog.","protocolVersion":"2025-06-18","serverInfo":{"name":"botty-shop","version":"0.1.0"}}}
...
{"id":3,"jsonrpc":"2.0","result":{"content":[{"text":"{\"rows\":[{\"editions\":[\"street-v1\"],\"names\":[\"street-v1\"],\"status\":\"released\"}]}","type":"text"}],"isError":false,"structuredContent":{"rows":[{"editions":["street-v1"],"names":["street-v1"],"status":"released"}]}}}
```

The notification gets no reply. The second reply, left out above, is the `tools/list` result: 51 tools, each with an `inputSchema`, an `outputSchema` and annotations. To list names and annotations:

```sh
echo '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | botty-shop mcp | jq -c '.result.tools[] | {name, annotations}' | head -4
```

```text
{"name":"init","annotations":{"destructiveHint":false,"readOnlyHint":false}}
{"name":"check","annotations":{"readOnlyHint":true}}
{"name":"propose","annotations":{"destructiveHint":false,"readOnlyHint":false}}
{"name":"inspect","annotations":{"readOnlyHint":true}}
```

## Initialize instructions

The `initialize` reply carries `instructions` that a client can show its model:

> Botty Shop composes modular game cars from the parts in this project's botty.json, keeps every review in a signed, append-only ledger and releases cars as immutable editions.
>
> Workflow: inspect a supplier file's node and material names; check a trim and its part choices; propose it as a named candidate; compare it with its baseline; stage its GLB, look at it in the target engine and record evidence; decide each requirement policy lists; then publish an edition. list, show, history and why read what is recorded. Every tool also takes fields, top-level keys or dotted paths into the result or into each row of a table, and status, which keeps rows with that status (unreleased keeps all but released).
>
> Handles: name an edition or candidate (rally-v2), a hex prefix of six or more characters, CANDIDATE/LABEL or CANDIDATE/N for a review record (rally-v2/fit), CANDIDATE:SCOPE for the decision standing on a requirement (rally-v2:WheelFL.fit) or REQUEST:ALTERNATIVE for the candidate proposed for a request alternative (winter:rally).
>
> Signing: every write is signed. A tool that records an author or observer, such as evidence or decide, signs with the key of that name; other writes sign with the key BOTTY_SHOP_SIGNER names in this server's environment. Keys are created only with the CLI: run `botty-shop key new NAME`, then `botty-shop trust NAME --role ROLE` in the project.
>
> Failures carry a stable code in structuredContent.code, such as unsigned-write or no-catalog.

## Read and write tools

Tools that only read carry `readOnlyHint: true`: `check`, `inspect`, `compare`, `list`, `show`, `history`, `why`, `coverage`, `trace`, `where-used`, `holds`, `substitutes`, `successor`, `orders`, `package-queue`, `loads`, `garage-history`, `impact`, `trace-forward`, `trace-back`, `show-request`, `handoff`, `verify`, `provenance`, `log` and `schema`. The rest write to the ledger, the project or both, and carry `readOnlyHint: false` and `destructiveHint: false`: the ledger only appends.

## Results and failures

`structuredContent` is always an object, matching the tool's `outputSchema`. A table, such as `list`, `loads`, `holds`, `orders`, `package-queue`, `garage-history` or `log`, or rows picked by `fields`, arrives under `rows`, where the CLI's `--json` prints the bare array. Every tool takes `fields` and `status` like the CLI's `--fields` and `--status`.

A refused operation returns `isError: true` with the same `code` and details as `--json` on the CLI. Preflight reports every violation at once:

```sh
echo '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"check","arguments":{"trim":"street","set":["Front=wheel.fl@1"]}}}' \
  | botty-shop mcp
```

```json
{"id":4,"jsonrpc":"2.0","result":{"content":[{"text":"Preflight found 1 violation\n  [kind-mismatch] Front: Front requires front, received wheel (wheel.fl@1)","type":"text"}],"isError":true,"structuredContent":{"code":"preflight","message":"Preflight found 1 violation\n  [kind-mismatch] Front: Front requires front, received wheel (wheel.fl@1)","violations":[{"code":"kind-mismatch","detail":"Front requires front, received wheel (wheel.fl@1)","path":"Front"}]}}}
```

A write from a server started without `BOTTY_SHOP_SIGNER`:

```sh
echo '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"propose","arguments":{"trim":"rally","name":"rally-v1"}}}' \
  | botty-shop mcp
```

```json
{"id":5,"jsonrpc":"2.0","result":{"content":[{"text":"propose writes to the ledger; name a signing key with --signer or BOTTY_SHOP_SIGNER","type":"text"}],"isError":true,"structuredContent":{"action":"propose","code":"unsigned-write","message":"propose writes to the ledger; name a signing key with --signer or BOTTY_SHOP_SIGNER"}}}
```

An unknown tool is a JSON-RPC error that suggests the closest names:

```sh
echo '{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"chek","arguments":{}}}' | botty-shop mcp
```

```json
{"error":{"code":-32602,"message":"Unknown tool: chek; did you mean check?"},"id":6,"jsonrpc":"2.0"}
```

[Refusal codes](refusals.md) lists every code. Names, labels and handles work as on the CLI: pass `name` to `propose`, `label` to `evidence` or `decide`, and a handle wherever an argument takes a digest.
