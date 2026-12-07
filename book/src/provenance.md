# Provenance

When a saved car or a shipped GLB looks wrong, you need the source files it came from and who signed off on each step. `provenance` walks from either one back to the exact source bytes the car was composed from and names the signer of each link, with each signer's public key. `verify --rebuild` rebuilds a release byte for byte from what the ledger recorded. Both run offline on a copy of the project directory.

**Before you start:** work in the `trace` project from [As-built traceability](traceability.md). It comes from its own showcase run, so its receipts and envelopes differ from the demo's.

The chain has seven links:

| Link | Signed by | Checked against |
| --- | --- | --- |
| Installation on a saved car | The signer of `service` | The transaction log |
| Package load | The packager, over `load.json` | The packagers `botty.json` pins |
| Release and its attestation | The signer of `publish`; a release manager signs the attestation | The release record replayed, and the statement rebuilt from the ledger |
| Decisions | Their authors | The release record and the review now |
| Observations | Their observers | The stored attachment bytes |
| Part revisions | The signer of the first proposal that used them | The part's binding to its source bytes |
| Pinned source files | The signer whose transaction first recorded the catalog that pinned them | The files in the project |

## Signed package loads

A package load says which bytes a game ran, so it carries its own signature. After the Godot run, [`tools/package_car.py`](https://github.com/jeffreykentjr/botty-shop/blob/main/tools/package_car.py) signs `load.json` with the packager's key into `load.dsse.json`, a [DSSE](https://github.com/secure-systems-lab/dsse) envelope, and `register-load` accepts a load only when a signer pinned with the `packager` role signed exactly that `load.json`. The showcase pins `track packager` for that role. A load without the envelope is refused:

```sh
cp -r clean unsigned
rm unsigned/load.dsse.json
botty-shop register-load tour-unsigned unsigned
```

```text
Error: unsigned has no load.dsse.json; sign load.json as a packager
```

A load signed by a key `botty.json` does not pin, or edited after signing, is refused with `invalid-signature`; one signed by a pinned signer without the `packager` role is refused with `lacks-authority`. The stored load keeps its envelope, so `verify` checks every packager signature again.

## Walk a saved car back

`provenance` takes a saved car, an edition, or a GLB file or SHA-256 and prints the chain with each link's signer, the transaction that recorded it and whether it verifies. The saved car `tour` now runs `tour-old`, the load with Rally v1's bytes under the `rally-v2` name ([As-built traceability](traceability.md#register-the-loads)):

```sh
botty-shop provenance tour
```

```text
LINK         RECORD                                                                 SIGNER            TX  VERIFIED
save         tour/second, load tour-old                                             showcase maker    33  yes
load         tour-old, requested.car 54695b3, bytes of rally-v1                     track packager    30  yes
release      rally-v1, GLB 54695b3                                                  showcase maker    20  yes
attestation  envelope 8d76423                                                       showcase maker    21  yes
decision     rally-v1/3 car.engine, accept at release, accept now                   showcase maker    16  yes
decision     rally-v1/5 WheelFL.fit, accept at release, accept now                  showcase maker    19  yes
observation  rally-v1/engine car.engine, inspections/rally-v1-engines.json 16e60b0  engine rehearsal  15  yes
observation  rally-v1/fit WheelFL.fit, inspections/godot-rally-v1.png be73683       fit inspector     18  yes
part         body.rally@1 at Body                                                   showcase maker    6   yes
part         nose.stock@1 at Front                                                  showcase maker    5   yes
part         wheel.fl@1 at WheelFL                                                  showcase maker    5   yes
part         wheel.fr@1 at WheelFR                                                  showcase maker    5   yes
part         wheel.rl@1 at WheelRL                                                  showcase maker    5   yes
part         wheel.rr@1 at WheelRR                                                  showcase maker    5   yes
source       parts/rally-v1.glb 3c60f81                                             showcase maker    4   yes
stale pack  tour-old was built for rally-v2 (9471898) and ran requested.car with the bytes of rally-v1 (54695b3)
keys        engine rehearsal key 052a171
            fit inspector key d01c8c7
            showcase maker key 80e7f09
            track packager key ecec9b7
verified    yes
```

The load was built for Rally v2 and ran Rally v1's bytes, so the chain continues through Rally v1's release, its decisions and evidence, to `parts/rally-v1.glb`, the one source file Rally v1 was composed from. The decision rows show each decision at release and now; `provenance rally-v2` shows `rally-v2/5` accepted at release and `needs-review` now, after the withdrawal in [As-built traceability](traceability.md#trace-an-observation-forward). A GLB file finds its release by digest, so `provenance .botty-shop/exports/rally-v2.glb` starts at Rally v2. `--json` returns every link with full digests and both signers of a load: the packager and the signer who registered it. `keys` gives the start of each signer's public key. `--trust` takes the public key the first transaction must carry, or the name of a local key, as `verify --trust` does, so a project rebuilt under other keys with the same signer names fails the verdict.

A link fails when its record differs from the digest its transaction logged, when its transaction's signature or signer does not verify, when an attachment's bytes changed, or when a source file in the project no longer has its pinned digest. The last line gives the verdict, `yes` or `no`, with any problems listed under it.

## Release attestations

`attest EDITION` writes an [in-toto](https://in-toto.io) Statement v1 about the released GLB, with [SLSA Provenance v1](https://slsa.dev/spec/v1.0/provenance) as its predicate, wrapped in a DSSE envelope that a release manager signs. The showcase attests each release it publishes; attesting again gives the same envelope:

```sh
botty-shop attest rally-v2
```

```text
attested   rally-v2 in .botty-shop/exports/rally-v2.intoto.jsonl
subject    rally-v2.glb sha256 9471898
predicate  SLSA provenance v1, 5 resolved dependencies, 8 byproducts
signed     showcase maker, envelope 10f4514
```

The statement is built from the ledger alone:

| Statement field | What Botty Shop records |
| --- | --- |
| `subject` | The released GLB and its SHA-256 |
| `buildDefinition.externalParameters` | Edition, candidate, trim and change order |
| `buildDefinition.resolvedDependencies` | The catalog digest when the candidate was composed, the resolved BOM with its bytes, every pinned source file, and the composer bundle |
| `runDetails.builder` | Botty Shop's ID and version, and the Node version that composed the GLB |
| `runDetails.metadata` | The publishing transaction as `invocationId`, with the compose and publish times |
| `runDetails.byproducts` | The release record, the release transaction's hash and signer, each decision with its status at release and author, each cited observation with its observer, and each attachment's digest |

The envelope is kept in the ledger and written to `.botty-shop/exports/EDITION.intoto.jsonl` beside the GLB. Attesting takes the `release-manager` role.

## Verify and rebuild a release

`verify EDITION` checks the attestation with the release replay: a release manager in force when it was recorded signed it, its statement matches the one the ledger gives now, and the exported `.intoto.jsonl` beside the GLB is the ledger's copy byte for byte. `--attestation FILE` checks another copy instead. `--rebuild` recomposes the GLB in a scratch directory from the pinned source files and the bundled composer, and requires the released bytes:

```sh
botty-shop verify rally-v2 --rebuild
```

```text
ledger    34 transactions, hash chain intact, 69 records match their logged digests
head      f0392d8d0e0e3603bcd2dcd1a64bc3ce997365e29ece2b26153a38d95555ffd5
signed    engine rehearsal 3 (key 052a171), fit inspector 4 (key d01c8c7), showcase maker 27 (key 80e7f09), each trusted when it signed
catalog   signers or policy changed at tx:1 (init), tx:2 (trust), tx:3 (trust), tx:4 (trust)
release   rally-v2 replays from receipt 06a16ac: 2 of 2 decisions match, gate open, 5 review records
attested  by showcase maker, envelope 10f4514, statement matches the ledger
rebuilt   9471898 from 2 pinned source files with composer c54501a, byte-identical to the release
verified  yes
```

`propose` records the composer bundle's digest and the Node version beside each candidate. `--composer FILE` rebuilds with another bundle, and the report names the different bundle along with the bytes it made. A changed source file is refused before anything is composed:

```sh
cp parts/rally-v2.glb rally-v2.glb.bak
printf x >> parts/rally-v2.glb
botty-shop verify rally-v2 --rebuild
mv rally-v2.glb.bak parts/rally-v2.glb
```

```text
Error: Verification found 1 problem
  Source parts/rally-v2.glb differs from its pinned digest
```

## Check an attestation without Botty Shop

[`tools/intoto_verify.py`](https://github.com/jeffreykentjr/botty-shop/blob/main/tools/intoto_verify.py) checks an envelope with the in-toto project's own Python libraries: [securesystemslib](https://github.com/secure-systems-lab/securesystemslib) verifies the DSSE signature, and [in-toto-attestation](https://github.com/in-toto/attestation) parses the statement and its SLSA predicate against their published schemas. Give it the public key `botty.json` pins for the release manager, and the GLB with `--artifact` to require the subject's SHA-256 too:

```sh
key=$(python3 -c 'import json; print(json.load(open("botty.json"))["signers"]["showcase maker"]["public_key"])')
uv run -q ../tools/intoto_verify.py .botty-shop/exports/rally-v2.intoto.jsonl --key "$key" \
  --artifact .botty-shop/exports/rally-v2.glb
```

```text
accepted  rally-v2.glb sha256 947189850d448dd03ec6b971627f135875c4a53e7d760ee32e3db57bb5305723
builder   https://github.com/jeffreykentjr/botty-shop
inputs    5 resolved dependencies
```

[`tests/provenance.py`](https://github.com/jeffreykentjr/botty-shop/blob/main/tests/provenance.py) runs both verifiers on the real envelope, which both accept, and on tampered copies. A changed subject under the original signature fails both, and `intoto_verify.py` rejects the real envelope when `--artifact` names another release's GLB. A statement the release manager signed that the ledger does not support passes the signature check and fails `verify`, which names the field that differs.
