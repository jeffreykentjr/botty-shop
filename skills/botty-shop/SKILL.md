---
name: botty-shop
description: Compose rigid game-car parts, inspect candidate GLBs, and query or publish immutable car editions with the Botty Shop CLI or stdio MCP tools.
---

Work in the maker's chosen project. Call schema for supported fields, inspect for supplier inputs, history or where-used for released cars, and why with a candidate or edition and a requirement to see the live evidence behind each decision and what a withdrawal would flip. Use propose with intent and preserve when the maker gives a change order. Compare the proposed candidate with its baseline, then stage the exact GLB and load it into the intended consumer.

Attribute observations to the caller or tool that made them. Record the candidate, inspection requirement, method, dependencies, attachment and relevant view settings. Use the actual evidence and the maker's disposition. Publish the candidate when the project requirements and maker's request are satisfied. Keep the returned edition, digest and GLB path for handoff.

For MCP, launch the installed botty-shop executable with arguments ["--project","/absolute/path/to/project","mcp"] on stdio. Negotiate initialize, send notifications/initialized, call tools/list, and pass JSON arguments to tools/call. Tool names match CLI commands. For example, check accepts {"trim":"rally","set":["Front=nose.sport@2"]}. Structured results are in structuredContent. Inspect isError for operation failures. A failed check or propose lists every violation with a code, path and detail, on stdout for the CLI and in structuredContent for MCP; fix them together. Both interfaces use the same resolver, ledger and release checks.
