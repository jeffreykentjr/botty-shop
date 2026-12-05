# /// script
# requires-python = ">=3.10"
# dependencies = ["securesystemslib[crypto]==1.3.1", "in-toto-attestation==0.9.3", "protobuf==7.36.2"]
# ///
"""Check a release attestation with the in-toto project's own libraries. Run with uv run.

securesystemslib checks the DSSE signature against an Ed25519 public key, and
in-toto-attestation parses the statement and its SLSA provenance predicate
against their published schemas. Nothing here comes from Botty Shop, so it is
an independent second opinion on `botty-shop verify EDITION`.
"""

import argparse
import hashlib
import json
from pathlib import Path
import sys

from google.protobuf import json_format
from in_toto_attestation.predicates.provenance.v1 import provenance_pb2
from in_toto_attestation.v1 import statement_pb2
from in_toto_attestation.v1.statement import Statement
from securesystemslib.dsse import Envelope
from securesystemslib.signer import SSlibKey

SLSA = "https://slsa.dev/provenance/v1"


def check(envelope_path, public_keys, artifact=None):
    envelope = Envelope.from_dict(json.loads(Path(envelope_path).read_text()))
    keys = [
        SSlibKey(keyid=key, keytype="ed25519", scheme="ed25519", keyval={"public": key})
        for key in public_keys
    ]
    envelope.verify(keys, 1)
    if envelope.payload_type != "application/vnd.in-toto+json":
        raise ValueError(f"payload type {envelope.payload_type}")
    parsed = json_format.Parse(envelope.payload.decode(), statement_pb2.Statement())
    statement = Statement.copy_from_pb(parsed)
    statement.validate()
    if parsed.predicate_type != SLSA:
        raise ValueError(f"predicate type {parsed.predicate_type}")
    json_format.ParseDict(
        json_format.MessageToDict(parsed.predicate), provenance_pb2.Provenance()
    )
    payload = json.loads(envelope.payload)
    if artifact is not None:
        sha = hashlib.sha256(Path(artifact).read_bytes()).hexdigest()
        subjects = [s["digest"].get("sha256") for s in payload["subject"]]
        if sha not in subjects:
            raise ValueError(f"{artifact} has sha256 {sha}, which no subject names")
    return payload


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("envelope", help="an .intoto.jsonl file that botty-shop attest wrote")
    parser.add_argument(
        "--key",
        action="append",
        required=True,
        help="a trusted Ed25519 public key in hex, as botty.json pins it",
    )
    parser.add_argument(
        "--artifact", help="the GLB the attestation should describe; its SHA-256 must match"
    )
    options = parser.parse_args()
    try:
        statement = check(options.envelope, options.key, options.artifact)
    except Exception as e:  # every failure is a rejection
        print(f"rejected: {type(e).__name__}: {e}")
        sys.exit(1)
    subject = statement["subject"][0]
    predicate = statement["predicate"]
    print(f"accepted  {subject['name']} sha256 {subject['digest']['sha256']}")
    print(f"builder   {predicate['runDetails']['builder']['id']}")
    print(
        f"inputs    {len(predicate['buildDefinition']['resolvedDependencies'])} resolved dependencies"
    )


if __name__ == "__main__":
    main()
