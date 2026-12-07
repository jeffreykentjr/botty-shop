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

## The lifecycle

The diagram covers what a car is and how it gets released. The full lifecycle runs further, into quality problems found after a change and into the builds and saved cars that carry a release. Each stage writes its own record to the ledger, and each record names the ones it depends on by digest:

| Stage | PLM/QMS term | Command | Ledger collection | Guide |
| --- | --- | --- | --- | --- |
| A brief with alternatives against a baseline | Change request (ECR) | `request`, `resolve-request` | `requests` | [Change control](change.md#raise-the-change-request) |
| One alternative carried out | Change order (ECO) | `propose --baseline` | `candidates` (as `work_order`) | [Change control](change.md#issue-the-change-order) |
| Where and when the change applies | Effectivity | `schedule` | `orders` | [Effectivity](change.md#effectivity) |
| The resolved BOM and its GLB | Release candidate | `propose`, `compare` | `candidates`, `names` | [Release candidates](#release-candidates) |
| What an inspector measured or saw | Supporting evidence | `inspect-fit`, `evidence` | `fit-reports`, `events` | [Inspection and evidence](inspection.md) |
| Accept or reject one requirement | Inspection decision | `decide`, `withdraw` | `events` | [The review chain](#the-review-chain) |
| The frozen release | Release record | `publish` | `editions`, `releases` | [Release gating](release.md) |
| A failed characteristic and its handling | Nonconformance, concession, FAI | `open-ncr`, `reinspect`, `concession`, `first-article` | `nonconformances`, `concessions`, `first-articles` | [Nonconformance](nonconformance.md) |
| Which releases carry a part | Where-used | `where-used`, `impact` | read from release records | [Where-used](change.md#where-used) |
| What builds and saved cars loaded | As-built record | `register-load`, `service`, `trace-forward` | `loads`, `service-events` | [As-built traceability](traceability.md) |
| Who signed what shipped | Release attestation | `attest`, `provenance`, `verify` | `attestations` | [Provenance](provenance.md) |

A release record freezes the review it saw, so later stages never rewrite earlier ones. Withdraw the fit observation behind Rally v2 and today's view says its decision needs review, while `verify rally-v2` still replays the release as recorded. "Why did we release it then?" and "What needs attention today?" each get their own answer.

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

Each candidate has an append-only chain of review events: proposal, observation, inspection decision (type `ruling`) and withdrawal. Each event names its parent and is identified by its content digest. Rally v2's chain from the demo as it stood at release:

```sh
botty-shop history rally-v2 --as-of rally-v2
```

```text
rally-v2 released records 1-5 (receipt 6e631bc)
#  RECORD           TYPE         SCOPE        VERDICT  BY                STATE
1  rally-v2/1       proposal
2  rally-v2/engine  observation  car.engine            engine rehearsal  live
3  rally-v2/3       ruling       car.engine   accept   showcase maker    accept
4  rally-v2/fit     observation  WheelFL.fit           fit inspector     live
5  rally-v2/5       ruling       WheelFL.fit  accept   showcase maker    accept
```

The rows are the proposal, the engine observation and decision, then the fit observation and decision. `#` is an event's position, which never changes because chains only grow. `--fields n,handle,type,parent` lists each event's parent. An observation records observer, method and conditions, and the observer is the [signer](#signed-transactions) of the transaction that wrote it, as a decision's author is. The attachment is stored by digest; `depends_on` names what the observation covers, with `export` meaning the whole file. `show` summarizes one event, and `--json` adds its stored form:

```sh
botty-shop show rally-v2/engine
```

```text
rally-v2/engine  observation #2 on rally-v2, live
scope            car.engine
by               engine rehearsal
note             Both engines loaded the delivery and exercised four wheel bindings.
method           import and wheel motion
attachment       inspections/rally-v2-engines.json
parent           rally-v2/1
id               30335b9
```

```sh
botty-shop show rally-v2/engine --json --fields record
```

```json
{
  "record": {
    "attachment": {
      "file": "inspections/rally-v2-engines.json",
      "sha256": "417f919ee278f1f2b235cbb407820e7e6cc85b66357280065395f7ad1b3837c4"
    },
    "camera": "front-left",
    "candidate": "569217ffaa3b69116c157af05db4b005554d45d399e7c2dc2a82090cab7ea388",
    "depends_on": ["export"],
    "engine": "Godot 4.7.2-stable (official) and Three.js 0.187.0",
    "label": "engine",
    "lighting": "inspection studio",
    "method": "import and wheel motion",
    "note": "Both engines loaded the delivery and exercised four wheel bindings.",
    "observer": "engine rehearsal",
    "parent": "5766a66d2d0bb0472f63861291f713dc26a74f28edb0d6e11ea7bc7c3ecfcf6f",
    "recorded_unix_ms": 1796482733834,
    "scope": "car.engine",
    "type": "observation"
  }
}
```

## Names, labels and handles

A **name** belongs to a candidate: `propose --name sport-nose` writes it once to the ledger's `names` collection, and re-issuing the same change order with another name adds that name too. A **label** belongs to one event: `evidence --label engine` or `decide --label` stores it on the event, unique within the candidate's chain. Names and labels are slugs with at least one character outside 0–9 and a–f, so they never read as a digest prefix or a position.

A **handle** is anything an argument accepts in place of a digest:

| Kind | Forms | Example |
| --- | --- | --- |
| Candidate | edition, name, hex prefix of 6 or more, full digest, `REQUEST:ALTERNATIVE` for the one candidate proposed for that alternative | `rally-v1`, `sport-nose`, `569217f`, `winter:rally` |
| Event | `CANDIDATE/LABEL`, `CANDIDATE/N`, `CANDIDATE:SCOPE` for the decision standing on a scope, prefix, digest | `rally-v2/fit`, `rally-v2/3`, `rally-v2:car.engine` |
| Fit report | a candidate whose one report fits the command, prefix, digest | `--fit-report rally-v2` |

Inside a command that already names the candidate, a bare label or position resolves within it (`decide stock car.engine … --support drive-1`), and `--supersedes current` names the standing decision. Handles are resolved to full digests before a command runs, so records store digests only and the same change order has the same ID whichever spelling named its baseline. An unknown handle fails with `unknown-handle` and suggests close matches; a prefix that matches two records, of one kind or of two, fails with `ambiguous-handle` and lists them.

A decision cites observations and stands while at least one is [live](release.md#live-evidence). The rule is a set of functions in [`crates/release/src/support.rs`](https://github.com/jeffreykentjr/botty-shop/blob/main/crates/release/src/support.rs), proved with [Verus](verification.md).

## Editions and release records

`publish CANDIDATE EDITION` binds an edition name to a release record once; the edition defaults to the candidate's name. The record freezes the BOM, GLB digest, release policy, review order, every decision's disposition and the hash of the last [logged transaction](#the-transaction-log) before it. The GLB is exported to `.botty-shop/exports/EDITION.glb`.

`stage EDITION` checks the frozen record and writes the export again, byte for byte. Publishing a different candidate under a taken edition name is refused with `edition-immutable`. `show EDITION` prints the release record beside the chain's current state, so an edition can show accept at release and `needs-review` today, and `history EDITION --at-release` cuts the chain at the release.

## Where the records live

A project is a directory with `botty.json`, the source parts and a hidden `.botty-shop/` store. Every record lives in one SQLite file; [Why SQLite](why-sqlite.md) explains the choice and how to copy it safely. The store holds:

| Path | Contents |
| --- | --- |
| `ledger.sqlite` | Every record, in one `records(collection, key, value)` table, and the transaction log in `tx` and `writes` |
| `objects/` | Candidate GLBs, named by SHA-256 |
| `attachments/` | Evidence files, named by SHA-256 |
| `inspection/` | GLBs materialized by `stage` |
| `exports/` | Released GLBs by edition name |

The first proposal writes `catalogs`, `candidates`, `events`, `heads`, `parts` and `part-interfaces`; `names`, `editions`, `releases`, fit plans, samples and reports, `requests`, `orders` (effectivity records), `nonconformances`, `loads`, `service-events` and the other quality records appear on first use. Every write is one SQLite `BEGIN IMMEDIATE` transaction, so a publish freezes a consistent review state. The ledger runs in write-ahead-log mode, so queries answer from the last committed state while a write holds the lock. `propose` and `inspect-fit` compose and measure the GLB before taking the lock, so parallel agents wait only for the ledger write; under the lock the command checks that `botty.json` is the file it composed from and refuses with `catalog-changed` if it was edited in between. The review fields that queries look up, such as a record's candidate, parent, scope and edition, are indexed columns read from each record's JSON.

The ledger is write-once. SQLite triggers refuse updates, replacements and deletions, and a review head advances only to a child of the current head. Every read checks the record against the digest its transaction logged, which catches edits made after dropping the triggers. [Append-only ledger](#append-only-ledger) tests both guards.

Review events, review heads and release records are read into Rust types where the ledger hands them over: an observation, ruling, withdrawal or proposal, a head's event id, and a release record with its typed dispositions. A record with a missing, extra or mistyped field fails with `malformed-record`, naming the record and the field. Each type writes back to the exact bytes it was read from, and `verify` checks that for every such record in the ledger; `--json` reports the count as `ledger.typed`.

<a id="data-flow"></a>

![Top row: author, Rust resolver, geometry worker, inspection in Three.js and Godot. Bottom row: release ledger, packaged game, saved car.](figures/workshop.png)

Top row, authoring: the Rust resolver combines catalog, trim and change order, the Node worker composes the GLB and signatures, and `stage` hands the exact bytes to an engine. The staged GLB and inspection records land in the ledger, and `publish` reads requirements and live decisions inside the writer transaction before binding the edition. Bottom row: packaged builds and saved cars point back to the release they loaded ([As-built traceability](traceability.md)).

To move a project, copy the whole directory, including `.botty-shop/`, after writers finish ([Copying the ledger is the handoff](why-sqlite.md#copying-the-ledger-is-the-handoff)).

## The transaction log

Each write command that changes the ledger logs one numbered transaction: a row in `tx` with the previous transaction's hash, the time, the command, the channel (`cli` or `mcp`), the catalog digest and the signer's name and public key, and a row in `writes` with the SHA-256 of each record it wrote. A transaction's hash covers all of that, so the log is a hash chain from the first transaction to the newest, and the signer's signature over the hash is stored beside it. A command that writes nothing new logs nothing. A ledger made before the log existed logs all its records as one `import` transaction at its next write.

Each logged transaction also stores the `botty.json` it ran under in `catalogs`, once per version, so an earlier answer is computed with the policy and parts of its time. `policy`, `add-part`, `trust` and `untrust` edit `botty.json` and log the catalog they wrote. `log` lists the transactions, and `log --since` those after a point; the [demo](demo.md#replay-a-release) shows one.

Queries answer as of an earlier transaction with `--as-of` (`as_of` over MCP). `history`, `why`, `coverage`, `holds`, `where-used`, `impact` and `trace-back` take an edition (the transaction that published it), `tx:N`, or a UTC date or time such as `2026-12-05T14:30Z` (the newest transaction by then; a bare date means midnight at its start), and give the answer they gave when that transaction was the newest:

```sh
botty-shop where-used nose.sport@2 --as-of rally-v1
```

```text
CANDIDATE   STATUS  LEVEL  PATH   ITEM          SOURCE
sport-nose  open    1      Front  nose.sport@2  parts/rally-v2.glb
```

When Rally v1 shipped, the sport nose was on `sport-nose`, a candidate still in review; Rally v2 had not shipped. Recorded times never decrease along the log, so a time always names a prefix of it. In a ledger kept before the log, the `import` transaction holds every earlier record at once, so a reference that lands on it is refused with `predates-log`.

## Signed transactions

Every write is signed with an Ed25519 key. Keys live outside every project, in `BOTTY_SHOP_KEYS` or `botty-shop/keys` under the user's config directory, and never enter the ledger. `botty-shop key new NAME` creates a key and prints its public key; `key show NAME` prints it again.

`botty.json` pins the signers a project trusts under `signers`, each with a public key and roles such as `maker`, `inspector`, `release-manager` or `packager`. `trust` pins a signer, reading the public key from your local key of that name unless `--key` gives it, and `untrust` removes one. In the demo's `target/my-garage`, add an inspector:

```sh
botty-shop key new inspector
botty-shop trust inspector --role inspector
```

```text
4388b62d985691c870cf2adc4cd96cd9fef28daf9b7d3d613ef9d181ab9c80c9  inspector

SIGNER            PUBLIC KEY        ROLES
engine rehearsal  22b1e29bc2fb6425  inspector
fit inspector     77c3419db5b1a635  inspector
inspector         4388b62d985691c8  inspector
showcase maker    affffb4919ed4da6  maker, release-manager
track packager    94af5503478158c1  packager
```

A command that records an author or observer (`evidence`, `decide`, `withdraw`, `resolve-request`, `schedule`, `concession` and `first-article`) signs with the key of that name, so the name on a record is the key that signed it. Other writes sign as `--signer NAME` or `BOTTY_SHOP_SIGNER`; an MCP server signs the same way, with the signer set when it starts.

A write is admitted when its signer is pinned, with the same public key, in the catalog in force before it. A new project's first signer pins itself: `init` pins the key that ran it as release manager, and so does a `trust` on a catalog that pins nobody. Changing the signers or the release policy takes the `release-manager` role and one of `trust`, `untrust` or `policy`, a requirement's `approver_role` names the role a decision's signer must hold, and a concession names the role that may grant it. Signer changes are logged history, because each transaction records the catalog it ran under. Once signers are pinned, every catalog a transaction records must keep a release manager, so `untrust` of the last release manager, a `trust` that gives that signer another role, and any other transaction that would leave none are refused with `last-release-manager`, both when written and when `verify` checks the log. A hand edit to the signers or the policy in `botty.json` is refused at the next write of any other command with `catalog-drift`, so it never enters the log unnoticed; edits to parts and trims are logged by the next write as before. The inspector cannot edit the policy:

```sh
botty-shop --signer inspector policy --require car.paint
```

```text
Error: Changing the signers or the release policy takes the release-manager role, which inspector lacks
```

Refusals carry codes: `unsigned-write` (no signer named), `unknown-key` (no local key of that name), `untrusted-signer`, `signer-mismatch` (`--signer` differs from the record's author), `lacks-authority`, `catalog-drift`, `last-release-manager`, `no-signers` and `keys-inside-project`.

`verify` checks each transaction's signature, admits its signer under the signers in force at that transaction, and checks that every record's author or observer is its signer and every acceptance's signer holds the requirement's approver role. It reads only the project directory, so it runs on a copy. Anyone with the files can recompute hashes, but only a trusted key can sign them. `--trust` takes the public key the first transaction must carry, or the name of a local key, which anchors the chain to a key you hold:

```sh
botty-shop verify --trust "showcase maker"
```

```text
ledger    31 transactions, hash chain intact, 66 records match their logged digests
head      8a03c7f644f9f9be6d7f33df26fb921f0dedaf296c12ee93c4e7453007f34f79
signed    engine rehearsal 3 (key 22b1e29), fit inspector 4 (key 77c3419), showcase maker 24 (key affffb4), each trusted when it signed
catalog   signers or policy changed at tx:1 (init), tx:2 (trust), tx:3 (trust), tx:4 (trust), tx:29 (policy), tx:31 (trust)
verified  yes
```

Each signer is shown with the start of its public key, so a project rebuilt under other keys with the same names reads differently, and `--trust` refuses it. The `catalog` line names every transaction that changed the signers or the policy.

`head` is the hash of the newest transaction. Keep it, and a later `verify --head HASH` requires the log to still hold that transaction. Without it, transactions cut off the end of the log, such as a withdrawal or a release, go unnoticed. `log` prints the start of each transaction's hash.

## Append-only ledger

Records live in one SQLite table, `records(collection, key, value)`, in `.botty-shop/ledger.sqlite`. Six triggers in [`src/ledger.rs`](https://github.com/jeffreykentjr/botty-shop/blob/main/src/ledger.rs) make it append-only for any SQL client: three refuse updates, deletes and replaces outside `heads`; three govern each candidate's review head, the one movable pointer, which must start at the candidate's first event, can only advance to a child of the current head and can never be deleted or renamed.

The [transaction log](#the-transaction-log) beside it, `tx` and `writes`, has six more. Logged transactions and writes cannot be updated or deleted, a new transaction must take the next number and name the newest hash as its predecessor, and writes can only join the newest transaction.

Rewriting the [release example](release.md) ledger with Python's `sqlite3`:

```text
UPDATE records SET value=CAST('0e776498…' AS BLOB) WHERE collection='heads'
  -> append-only ledger: a review head only moves forward
DELETE FROM records WHERE collection='events'
  -> append-only ledger: records cannot be deleted
UPDATE records SET value=CAST('{}' AS BLOB) WHERE collection='releases'
  -> append-only ledger: records cannot be updated
DELETE FROM records WHERE collection='heads'
  -> append-only ledger: records cannot be deleted
INSERT OR REPLACE INTO records SELECT * FROM records WHERE collection='events' LIMIT 1
  -> append-only ledger: records cannot be replaced
UPDATE tx SET channel='mcp' WHERE seq=8
  -> append-only ledger: transactions cannot be updated
DELETE FROM tx WHERE seq=11
  -> append-only ledger: transactions cannot be deleted
INSERT INTO tx SELECT 12, prev, 'f' || hash, recorded_unix_ms, action, channel, catalog, signer, public_key, signature FROM tx WHERE seq=11
  -> append-only ledger: a transaction extends the chain
DELETE FROM writes WHERE tx=10
  -> append-only ledger: writes cannot be deleted
INSERT INTO writes SELECT 3, collection, key, sha256 FROM writes WHERE tx=10
  -> append-only ledger: writes join the newest transaction
```

Moving a head back past a withdrawal would hide it from the next `publish`. The triggers still let any SQL client insert a new key, and with them dropped a client can edit anything. The log catches both: every read checks a record against the digest its transaction logged and refuses one that no transaction logged (`unlogged-record`), listings leave such records out, and `verify` checks them all. After dropping the update trigger and blanking the dispositions in `rally-v1`:

```sh
botty-shop history rally-v1
botty-shop verify
```

```text
Error: Release record digest mismatch: editions rally-v1 differs from its logged digest
Error: Verification found 1 problem
  Record editions rally-v1 differs from its logged digest
```

`verify --json` prints the report with the record under `ledger.altered` and `code: "verification-failed"`. It names a record inserted outside the log (`unstamped`) or deleted from it (`missing`), and recomputes every transaction's hash, so a rewritten transaction fails with `Transaction N differs from its hash`. Transactions cut off the end of the log are caught with `--head` ([Signed transactions](#signed-transactions)). The shop recreates any dropped trigger the next time it opens the ledger.

Recomputing digests and hashes after an edit does not get past `verify`, because every transaction carries its signer's signature over its hash and `verify` admits each signer under the signers `botty.json` trusted at that transaction ([Signed transactions](#signed-transactions)). [`tests/signed_ledger.rs`](https://github.com/jeffreykentjr/botty-shop/blob/main/tests/signed_ledger.rs) tampers with copies of a signed project: a chain rebuilt with correct hashes and re-signed by an untrusted key, an observation edited with and without its digests and hashes rebuilt, an acceptance written around the shop under a trusted key that lacks the requirement's approver role, a catalog with no release manager logged under the release manager's own key, and a release record rewritten to rest on an acceptance that cites another requirement's observation. `verify` rejects each and verifies the intact copy with `--trust`.

`ledger::raw_sql_cannot_rewrite_or_remove_records` and `ledger::transactions_form_a_hash_chain` cover each trigger and audit; [`tests/workflow.py`](https://github.com/jeffreykentjr/botty-shop/blob/main/tests/workflow.py) repeats the refusals and the digest check on a full project, and [`tests/ledger.py`](https://github.com/jeffreykentjr/botty-shop/blob/main/tests/ledger.py) tampers with a showcase ledger: an edited part binding, a deleted name, a forged release and a name inserted outside the log, which `show` refuses, and a rewritten transaction.
