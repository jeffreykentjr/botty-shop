# Core model

Part revisions and occurrences define what a car is made of. Release candidates and editions record what was built and what shipped, and each candidate's review chain records what people observed and decided. Every later chapter queries these records; [the terms table](intro.md#standard-terms) maps them to PLM/QMS vocabulary.

<svg role="img" aria-label="A part revision is fitted at an occurrence; resolved occurrences form a release candidate with its GLB; publishing binds an edition name to a release record. Each candidate has a review chain of observations, decisions and withdrawals, which the release record freezes." viewBox="0 0 760 240" width="100%" style="max-width:760px;font-family:sans-serif">
<defs><marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0,0 L10,5 L0,10 z" fill="#4d6b63"/></marker></defs>
<rect x="0" y="0" width="760" height="240" rx="8" fill="#fbf8f2"/>
<g stroke="#4d6b63" stroke-width="1.5" fill="#e2ece6">
<rect x="10" y="20" width="170" height="74" rx="6"/>
<rect x="200" y="20" width="170" height="74" rx="6"/>
<rect x="390" y="20" width="170" height="74" rx="6"/>
<rect x="580" y="20" width="170" height="74" rx="6" fill="#f3dfb4"/>
<rect x="200" y="150" width="550" height="70" rx="6"/>
</g>
<g fill="#1f3b35" text-anchor="middle">
<text x="95" y="48" font-size="15" font-weight="bold">Part revision</text>
<text x="95" y="72" font-size="12">nose.sport@2</text>
<text x="285" y="48" font-size="15" font-weight="bold">Occurrence</text>
<text x="285" y="72" font-size="12">Front, mount frame</text>
<text x="475" y="48" font-size="15" font-weight="bold">Release candidate</text>
<text x="475" y="72" font-size="12">resolved BOM + GLB digest</text>
<text x="665" y="48" font-size="15" font-weight="bold">Edition</text>
<text x="665" y="72" font-size="12">rally-v2 → release record</text>
<text x="475" y="178" font-size="15" font-weight="bold">Review chain for one candidate</text>
<text x="475" y="202" font-size="12">proposal → observation → inspection decision → withdrawal …</text>
</g>
<g stroke="#4d6b63" stroke-width="1.5" marker-end="url(#arrow)">
<line x1="180" y1="57" x2="198" y2="57"/>
<line x1="370" y1="57" x2="388" y2="57"/>
<line x1="560" y1="57" x2="578" y2="57"/>
<line x1="475" y1="150" x2="475" y2="96"/>
<line x1="665" y1="150" x2="665" y2="96"/>
</g>
<g fill="#4d6b63" font-size="11">
<text x="482" y="128">reviews</text>
<text x="672" y="128">frozen at publish</text>
</g>
</svg>

## Part revisions

A part revision such as `nose.sport@2` binds one node subtree, or a whole scene, of a source GLB. The catalog pins each source file's SHA-256. From the starter kit's `botty.json`:

```json
"nose.sport@2": {
  "kind": "front",
  "source": { "type": "subtree", "file": "parts/rally-v2.glb", "node": "Front" }
},
"pins": {
  "parts/rally-v2.glb": "30cc62f2fb8d90ea5a8591e83271a212d9d6ba10aeeed673b57dc01f8b010a3d"
}
```

The first proposal that uses a revision fingerprints its geometry, and the ID means those bytes from then on. Editing the source under the same ID fails preflight with `source-rebind`; a source file that no longer matches its pin fails with `stale-pin`. A changed mesh, node selection or supplier frame needs a new revision.

## Occurrences and the variant BOM

An occurrence is one installed position on the chassis. The starter kit has six slots: `Body`, `Front` and four wheels, each with a part kind. Nested assemblies join path levels with `__`: `FrontAxle__Left` is the left front wheel, `Equipment__Cargo` the roof fitting on a Coachworks van. An occurrence can carry its own mount frame in chassis space, so a lowered stance can raise every hub in the body frame without new wheel revisions.

The catalog's `base` selects a revision for every occurrence, and a trim overrides some of them (`rally` selects `body.rally@1`). Resolution applies base, trim, then change order. Preflight then checks part kinds, source pins, mount frames, finish targets and option rules, and reports every violation with a code, path and detail before any geometry is composed.

## Change orders

`propose` issues a change order: trim, changed selections and mounts, baseline candidate, preserved occurrences and a one-line intent. The BOM stores it as `work_order`. Preflight refuses it if a preserved occurrence differs from the baseline. See [Change control](change.md).

## Release candidates

A release candidate is a resolved BOM plus its composed GLB. Its ID is the SHA-256 of the BOM JSON, which records the GLB digest, a signature per part and mount, and the Khronos validator report. The same resolution yields the same ID in any project. An abridged Rally v2 BOM:

```json
{
  "trim": "rally",
  "work_order": {
    "baseline": "b7f3eae20f7371cba21ec80582571f096c44ac93a369e1abab894cd9fd1a3b79",
    "intent": "Fit the supplier's revised nose",
    "preserve": ["Body", "WheelRR"]
  },
  "slots": {
    "Front": {
      "id": "nose.sport@2",
      "mount_m": null,
      "part": { "kind": "front", "forward": "-Z",
                "source": { "type": "subtree", "file": "parts/rally-v2.glb", "node": "Front" } }
    }
  },
  "file": {
    "sha256": "947189850d448dd03ec6b971627f135875c4a53e7d760ee32e3db57bb5305723",
    "signatures": {
      "part:Front": "97d8299bbf4637772d624376f71549f17352a3733844149afb0b89e5e3844b63",
      "mount:WheelFL": "7c8bc4bd931ae88eb99ca5a76f1ac9f897011a55f08ad1eff15e1daf5746ecb2"
    },
    "validation": { "tool": "Khronos glTF Validator", "errors": 0, "warnings": 0 }
  }
}
```

Per-occurrence signatures let `compare` report that only `part:Front` changed between Rally v1 and v2, and let a change order prove it preserved `Body` and `WheelRR`.

## The review chain

Each candidate has an append-only chain of review events: proposal, observation, inspection decision (type `ruling`) and withdrawal. Each event names its parent and is identified by its content digest. Rally v2's chain from the demo as it stood at release (event IDs include the record time, so yours differ):

```sh
botty-shop history rally-v2 --as-of rally-v2
```

```json
{
  …
  "order": ["e31f5d4…", "54cfb6c…", "48599c5…", "adae541…", "815c69b…"],
  "records": {
    "48599c5…": { "parent": "54cfb6c…", "scope": "car.engine", "type": "ruling", "verdict": "accept", … },
    "54cfb6c…": { "parent": "e31f5d4…", "scope": "car.engine", "type": "observation", … },
    "815c69b…": { "parent": "adae541…", "scope": "WheelFL.fit", "type": "ruling", "verdict": "accept", … },
    "adae541…": { "parent": "48599c5…", "scope": "WheelFL.fit", "type": "observation", … },
    "e31f5d4…": { "parent": "", "type": "proposal", … }
  }
}
```

`order` is the chain in append order and `records` holds each event under its ID: the proposal, the engine observation and decision, then the fit observation and decision. An observation records observer, method and conditions. The attachment is stored by digest; `depends_on` names what the observation covers, with `export` meaning the whole file. The engine observation in full:

```json
{
  "attachment": {
    "file": "inspections/rally-v2-engines.json",
    "sha256": "417f919ee278f1f2b235cbb407820e7e6cc85b66357280065395f7ad1b3837c4"
  },
  "camera": "front-left",
  "candidate": "569217ffaa3b69116c157af05db4b005554d45d399e7c2dc2a82090cab7ea388",
  "depends_on": ["export"],
  "engine": "Godot 4.7.2-stable (official) and Three.js 0.187.0",
  "lighting": "inspection studio",
  "method": "import and wheel motion",
  "note": "Both engines loaded the delivery and exercised four wheel bindings.",
  "observer": "engine rehearsal",
  "parent": "e31f5d48cad894796b10ecc51f4827610ff1bbc1f581bd53a467bddec9dd9524",
  "recorded_unix_ms": 1796479293676,
  "scope": "car.engine",
  "type": "observation"
}
```

The showcase labeled this observation `rally-v2-engines` with `evidence --name`. A **label** is a maker's name for a candidate, observation, decision or fit report, bound once when the record is created. Every argument that takes one of those digests also takes a label of the matching kind, and candidate arguments also take edition names. Labels are resolved to digests before a command runs, so records only ever store digests, and the labels themselves live in the ledger's `labels` collection.

A decision cites observations and stands while at least one is [live](release.md#live-evidence). The rule is a set of functions in `crates/release/src/support.rs`, proved with [Verus](verification.md).

## Editions and release records

`publish CANDIDATE NAME` binds an edition name to a release record once. The record freezes the BOM, GLB digest, release policy, review order, every decision's disposition and the hash of the last [logged transaction](#the-transaction-log) before it. The GLB is exported to `.botty-shop/exports/NAME.glb`.

Republishing the same candidate under the same name restores the export byte for byte; a different candidate under that name is refused. `history NAME` returns the frozen record under `at_release` beside the chain's current state, so an edition can show accept at release and `needs-review` today.

## Where the records live

A project is a directory with `botty.json`, the source parts and a hidden `.botty-shop/` store:

| Path | Contents |
| --- | --- |
| `ledger.sqlite` | Every record, in one `records(collection, key, value)` table, and the transaction log in `tx` and `writes` |
| `objects/` | Candidate GLBs, named by SHA-256 |
| `attachments/` | Evidence files, named by SHA-256 |
| `inspection/` | GLBs materialized by `stage` |
| `exports/` | Released GLBs by edition name |

A fresh ledger has `catalogs`, `candidates`, `events`, `heads`, `editions`, `releases`, `parts` and `part-interfaces`; `labels`, `requests`, `orders` (effectivity records), `nonconformances`, `loads` and `service-events` appear on first use. Every write is one SQLite `BEGIN IMMEDIATE` transaction, so a publish freezes a consistent review state.

The ledger is write-once. SQLite triggers refuse updates, replacements and deletions, and a review head advances only to a child of the current head. Every read checks the record against the digest its transaction logged, which catches edits made after dropping the triggers. [Verification](verification.md#append-only-ledger) tests both guards.

<a id="data-flow"></a>

![Top row: author, Rust resolver, geometry worker, inspection in Three.js and Godot. Bottom row: release ledger, packaged game, saved car.](figures/workshop.png)

Top row, authoring: the Rust resolver combines catalog, trim and change order, the Node worker composes the GLB and signatures, and `stage` hands the exact bytes to an engine. The staged GLB and inspection records land in the ledger, and `publish` reads requirements and live decisions inside the writer transaction before binding the edition. Bottom row: packaged builds and saved cars point back to the release they loaded ([As-built traceability](traceability.md)).

To move a project, copy the whole directory, including `.botty-shop/`, after writers finish.

## The transaction log

Each write command that changes the ledger logs one numbered transaction: a row in `tx` with the previous transaction's hash, the time, the command, the channel (`cli` or `mcp`) and the catalog digest, and a row in `writes` with the SHA-256 of each record it wrote. A transaction's hash covers all of that, so the log is a hash chain from the first transaction to the newest. A command that writes nothing new logs nothing. A ledger made before the log existed logs all its records as one `import` transaction at its next write.

Each logged transaction also stores the `botty.json` it ran under in `catalogs`, once per version, so an earlier answer is computed with the policy and parts of its time. `log` lists the transactions, and `log --since` those after a point; the [demo](demo.md#replay-a-release) shows one.

Queries answer as of an earlier transaction with `--as-of` (`as_of` over MCP). `history`, `why`, `coverage`, `holds`, `where-used`, `impact` and `trace-back` take an edition (the transaction that published it), `tx:N`, or a UTC date or time such as `2026-12-05T14:30Z` (the newest transaction by then; a bare date means midnight at its start), and give the answer they gave when that transaction was the newest:

```sh
botty-shop where-used nose.sport@2 --as-of rally-v1
```

```json
{
  "part": "nose.sport@2",
  "uses": []
}
```

Rally v2 had not shipped when Rally v1 did.
