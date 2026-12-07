//! Provenance: release attestations in in-toto and SLSA form, reproducible
//! rebuilds, signed package loads, and the chain from a saved car or a GLB
//! back to the source bytes, with a verdict on every link.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD as B64};

/// DSSE payload type of an in-toto statement.
pub const IN_TOTO: &str = "application/vnd.in-toto+json";
/// DSSE payload type of a package's `load.json`.
pub const LOAD_TYPE: &str = "application/vnd.botty-shop.load+json";
const STATEMENT: &str = "https://in-toto.io/Statement/v1";
const SLSA: &str = "https://slsa.dev/provenance/v1";
/// The role that signs package loads.
pub const PACKAGER: &str = "packager";

fn builder_id() -> String {
    env!("CARGO_PKG_REPOSITORY").to_owned()
}

/// DSSE's pre-authentication encoding of a payload: what a signature covers.
pub fn pae(kind: &str, payload: &[u8]) -> Vec<u8> {
    let mut message = format!("DSSEv1 {} {kind} {} ", kind.len(), payload.len()).into_bytes();
    message.extend_from_slice(payload);
    message
}

/// A DSSE envelope of `payload`, signed by `key`. The key ID is the
/// signer's public key in hex, as `botty.json` pins it.
pub fn seal(key: &signing::Key, kind: &str, payload: &[u8]) -> Value {
    json!({"payload": B64.encode(payload), "payloadType": kind,
        "signatures": [{"keyid": key.public_key(), "sig": B64.encode(key.sign_bytes(&pae(kind, payload)))}]})
}

/// Open a DSSE envelope of `kind`: its payload and the name of a pinned
/// signer holding `role` whose signature verifies.
pub fn opened(
    envelope: &Value,
    kind: &str,
    signers: &signing::Signers,
    role: &str,
) -> Result<(Vec<u8>, String)> {
    refuse_unless!(
        envelope["payloadType"] == kind,
        "invalid-signature",
        json!({"payload_type": envelope["payloadType"], "expected": kind}),
        "The envelope carries {}; expected {kind}",
        envelope["payloadType"]
    );
    let payload = envelope["payload"]
        .as_str()
        .and_then(|p| B64.decode(p).ok())
        .ok_or_else(|| {
            refusal(
                "invalid-signature",
                "The envelope has no base64 payload",
                json!({}),
            )
        })?;
    let message = pae(kind, &payload);
    let mut valid: Vec<(&String, &signing::Signer)> = Vec::new();
    for sig in envelope["signatures"].as_array().into_iter().flatten() {
        let Some(bytes) = sig["sig"].as_str().and_then(|s| B64.decode(s).ok()) else {
            continue;
        };
        let keyid = sig["keyid"].as_str().unwrap_or("");
        for (name, signer) in signers {
            if (keyid.is_empty() || signer.public_key == keyid)
                && signing::verify_bytes(&signer.public_key, &message, &bytes)
                && !valid.iter().any(|(n, _)| *n == name)
            {
                valid.push((name, signer));
            }
        }
    }
    refuse_unless!(
        !valid.is_empty(),
        "invalid-signature",
        json!({"payload_type": kind}),
        "The envelope carries no valid signature by a signer botty.json pins"
    );
    let Some((name, _)) = valid.iter().find(|(_, s)| s.roles.contains(role)) else {
        let name = valid[0].0;
        return Err(refusal(
            "lacks-authority",
            format!("{name} signed the envelope without the {role} role"),
            json!({"signer": name, "role": role}),
        ));
    };
    Ok((payload, (*name).clone()))
}

/// Check a registered load against the envelope it carries: the payload is
/// the load as stored and a pinned packager signed it. Returns the packager.
pub fn check_load(row: &Value, signers: &signing::Signers) -> Result<String> {
    let event = row["event"].as_str().unwrap_or("");
    let envelope = row
        .get("envelope")
        .filter(|e| !e.is_null())
        .ok_or_else(|| {
            refusal(
                "unsigned-load",
                format!("Load {event} carries no packager signature"),
                json!({"load": event}),
            )
        })?;
    let (payload, name) = opened(envelope, LOAD_TYPE, signers, PACKAGER)?;
    let mut expected: Value = serde_json::from_slice(&payload).map_err(|_| {
        refusal(
            "invalid-signature",
            "The signed load is not JSON",
            json!({}),
        )
    })?;
    if row["subject"] == "staged" {
        expected["trial_label"] = expected["edition"].take();
        expected["subject"] = json!("staged");
    }
    expected["event"] = json!(event);
    expected["packager"] = json!(name);
    expected["envelope"] = envelope.clone();
    refuse_unless!(
        expected == *row,
        "invalid-signature",
        json!({"load": event}),
        "Load {event} differs from the load its packager signed"
    );
    Ok(name)
}

/// The record `propose` keeps beside a new candidate: the tool, composer
/// bundle and Node version that composed its GLB.
pub(super) fn build_record(candidate: &str) -> Result<Value> {
    let node = crate::node::version()?;
    Ok(json!({"candidate": candidate, "builder": builder_id(),
        "version": env!("CARGO_PKG_VERSION"), "composer_sha256": digest(COMPOSER),
        "node": node}))
}

/// The public keys each signer signed with.
pub(super) type SignerKeys = BTreeMap<String, BTreeSet<String>>;

/// What `verify` finds in the log, kept per transaction for provenance.
pub(super) struct LedgerCheck {
    pub audit: ledger::Audit,
    pub problems: Vec<String>,
    /// Transactions that fail a signature, admission or authorship check.
    pub bad: BTreeSet<i64>,
    pub signed_by: Value,
    /// Review events, heads and release records that read as their types
    /// and write back to their stored bytes.
    pub typed: usize,
    /// Each transaction's signer.
    pub signer: BTreeMap<i64, Option<String>>,
    /// The public keys each signer signed with.
    pub keys: SignerKeys,
    /// Transactions that changed the signers or the release policy.
    pub catalog_changes: Vec<Value>,
}

/// The first few paths where two JSON values differ.
fn differences(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    if out.len() >= 3 || a == b {
        return;
    }
    let here = |key: &str| {
        if path.is_empty() {
            key.to_owned()
        } else {
            format!("{path}.{key}")
        }
    };
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for key in x.keys().chain(y.keys()).collect::<BTreeSet<_>>() {
                differences(
                    x.get(key).unwrap_or(&Value::Null),
                    y.get(key).unwrap_or(&Value::Null),
                    &here(key),
                    out,
                );
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                differences(p, q, &here(&i.to_string()), out);
            }
        }
        _ => out.push(if path.is_empty() {
            "the root".into()
        } else {
            path.to_owned()
        }),
    }
}

impl Session {
    /// Run `f` with the ledger in audit mode, so reads report records
    /// written outside the log or altered attachments instead of refusing,
    /// and restore the mode it had.
    pub(super) fn audited<T>(&self, f: impl FnOnce() -> T) -> T {
        let was = self.db.auditing();
        self.db.set_auditing(true);
        let out = f();
        self.db.set_auditing(was);
        out
    }

    /// Every evidence attachment an observation names is stored with the
    /// bytes of its digest.
    fn check_attachments(&self, problems: &mut Vec<String>) -> Result<()> {
        let dir = self.store().join("attachments");
        let mut named = BTreeSet::new();
        for key in self.db.keys("events")? {
            // A record that fails its own digest is reported by the audit.
            let Some(bytes) = self.db.current("events", &key).ok().flatten() else {
                continue;
            };
            if let Ok(Event::Observation(o)) = records::parse::<Event>("events", &key, &bytes)
                && let Some(a) = o.attachment
            {
                named.insert(a.sha256);
            }
        }
        for sha in named {
            match fs::read(dir.join(&sha)) {
                Err(_) => problems.push(format!("Evidence attachment {sha} is missing")),
                Ok(bytes) if digest(&bytes) != sha => {
                    problems.push(format!("Evidence attachment {sha} differs from its digest"))
                }
                Ok(_) => {}
            }
        }
        Ok(())
    }

    /// The keys each signer signed with, and the transactions that changed
    /// the signers or the release policy, with the fields each changed.
    fn signer_keys_and_changes(&self, log: &[ledger::Logged]) -> Result<(SignerKeys, Vec<Value>)> {
        let mut keys = BTreeMap::<String, BTreeSet<String>>::new();
        let mut changes = Vec::new();
        let mut in_force: Option<Value> = None;
        for t in log {
            if let (Some(name), Some(key)) = (&t.body.signer, &t.body.public_key) {
                keys.entry(name.clone()).or_default().insert(key.clone());
            }
            let Some(sha) = &t.body.catalog else {
                continue;
            };
            let Some(next) = self
                .db
                .current("catalogs", sha)
                .ok()
                .flatten()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            else {
                continue;
            };
            let field = |c: &Option<Value>, k: &str| {
                c.as_ref()
                    .and_then(|c| c.get(k))
                    .cloned()
                    .unwrap_or_default()
            };
            let fields: Vec<&str> = ["signers", "policy"]
                .into_iter()
                .filter(|k| field(&in_force, k) != next.get(*k).cloned().unwrap_or_default())
                .collect();
            if !fields.is_empty() {
                changes.push(json!({"tx": t.body.seq, "action": t.body.action,
                    "signer": t.body.signer, "fields": fields}));
            }
            in_force = Some(next);
        }
        Ok((keys, changes))
    }

    /// Check the log as `verify` does, keeping which transactions failed.
    pub(super) fn ledger_check(&self, trust: Option<&str>) -> Result<LedgerCheck> {
        let audit = self.db.audit()?;
        let mut problems: Vec<String> = audit.broken.iter().cloned().collect();
        let mut bad: BTreeSet<i64> = audit
            .unsigned
            .iter()
            .chain(&audit.forged)
            .copied()
            .collect();
        for seq in &audit.unsigned {
            problems.push(format!("Transaction {seq} is unsigned"));
        }
        for seq in &audit.forged {
            problems.push(format!(
                "Transaction {seq} carries a signature its public key did not make"
            ));
        }
        // A trust root given by name is the public key of the local key of
        // that name.
        let trust = match trust {
            Some(t) if signing::check_public_key(t).is_err() => {
                Some(signing::load(&signing::keys_dir()?, t)?.public_key())
            }
            other => other.map(str::to_owned),
        };
        let signed_by =
            self.audited(|| self.check_signers(trust.as_deref(), &mut problems, &mut bad))?;
        let typed = self.audited(|| records::check_all(&self.db, &mut problems))?;
        self.audited(|| self.check_attachments(&mut problems))?;
        for (collection, key) in &audit.altered {
            problems.push(format!(
                "Record {collection} {key} differs from its logged digest"
            ));
        }
        for (collection, key) in &audit.missing {
            problems.push(format!("Logged record {collection} {key} is missing"));
        }
        if audit.transactions == 0 && !audit.unstamped.is_empty() {
            problems.push(format!(
                "The ledger predates its transaction log; the next write logs its {} records as one import",
                audit.unstamped.len()
            ));
        } else {
            for (collection, key) in &audit.unstamped {
                problems.push(format!(
                    "Record {collection} {key} was written outside the transaction log"
                ));
            }
        }
        let log = self.db.transactions(0)?;
        let (keys, catalog_changes) = self.audited(|| self.signer_keys_and_changes(&log))?;
        let signer = log
            .into_iter()
            .map(|t| (t.body.seq, t.body.signer))
            .collect();
        Ok(LedgerCheck {
            audit,
            problems,
            bad,
            signed_by,
            typed,
            signer,
            keys,
            catalog_changes,
        })
    }

    /// Who signed the transaction that wrote a record, and whether the
    /// record and that transaction verify.
    fn attribution(&self, check: &LedgerCheck, collection: &str, key: &str) -> Result<Value> {
        let seq = self.db.written(collection, key)?;
        let changed =
            |rows: &[(String, String)]| rows.iter().any(|(c, k)| c == collection && k == key);
        let verified = check.audit.broken.is_none()
            && seq.is_some_and(|s| !check.bad.contains(&s))
            && !changed(&check.audit.altered)
            && !changed(&check.audit.missing);
        let signer = seq.and_then(|s| check.signer.get(&s).cloned().flatten());
        Ok(json!({"tx": seq, "signer": signer, "verified": verified}))
    }

    /// The pinned signers in force at transaction `seq`.
    fn signers_at(&self, seq: i64) -> Result<signing::Signers> {
        match self.db.catalog_at(seq)? {
            Some(sha) => signing::pinned(&serde_json::from_slice(
                &self.db.require("catalogs", &sha)?,
            )?),
            None => Ok(signing::Signers::new()),
        }
    }

    fn transaction(&self, seq: i64) -> Result<ledger::Logged> {
        self.db
            .transactions(seq - 1)?
            .into_iter()
            .next()
            .filter(|t| t.body.seq == seq)
            .with_context(|| format!("Missing transaction {seq}"))
    }

    /// The in-toto statement for an edition: the released GLB as subject and
    /// SLSA provenance built from the ledger, so the same ledger always gives
    /// the same statement.
    pub(super) fn statement(&self, edition: &str) -> Result<Value> {
        let release = self.release(edition)?;
        let candidate = release.candidate.as_str();
        let bom_bytes = self.db.require("candidates", candidate)?;
        let bom: Value = serde_json::from_slice(&bom_bytes)?;
        let build: Option<Value> = self
            .db
            .get("builds", candidate)?
            .map(|b| serde_json::from_slice(&b))
            .transpose()?;
        let composed = self
            .db
            .written("candidates", candidate)?
            .context("The candidate was never logged")?;
        let published = self
            .db
            .written("editions", edition)?
            .context("The edition was never logged")?;
        let mut dependencies = Vec::new();
        if let Some(catalog) = self.db.catalog_at(composed)? {
            dependencies.push(json!({"name": "botty.json", "digest": {"sha256": catalog}}));
        }
        dependencies.push(json!({"name": "bom", "digest": {"sha256": candidate},
            "mediaType": "application/json", "content": B64.encode(&bom_bytes)}));
        for (file, sha) in bom["file"]["dependencies"]
            .as_object()
            .context("Missing source list")?
        {
            dependencies.push(json!({"name": file, "digest": {"sha256": sha}}));
        }
        let mut version = json!({});
        let mut internal = json!({});
        if let Some(b) = &build {
            dependencies.push(
                json!({"name": "geometry/worker.mjs", "digest": {"sha256": b["composer_sha256"]}}),
            );
            version["botty-shop"] = b["version"].clone();
            version["node"] = b["node"].clone();
            internal["node"] = b["node"].clone();
        }
        let publish = self.transaction(published)?;
        let started = self.transaction(composed)?.body.recorded_unix_ms;
        let mut byproducts = vec![
            json!({"name": "release record", "digest": {"sha256": release.receipt_id}}),
            json!({"name": "release transaction", "digest": {"sha256": publish.hash},
                "annotations": {"tx": published, "signer": publish.body.signer, "public_key": publish.body.public_key}}),
        ];
        let (_, events) = self.events(candidate)?;
        let mut cited = Vec::new();
        for d in &release.dispositions {
            let id = d.id.as_str();
            let ruling = events
                .get(id)
                .and_then(Event::ruling)
                .with_context(|| format!("Decision {id} is not a ruling on the review"))?;
            let support = ruling.support.clone();
            byproducts.push(
                json!({"name": format!("decision {}", d.scope), "digest": {"sha256": id},
                "annotations": {"type": "decision", "scope": d.scope, "verdict": ruling.verdict,
                    "status_at_release": d.status, "author": ruling.author, "support": support}}),
            );
            for o in support {
                if !cited.contains(&o) {
                    cited.push(o);
                }
            }
        }
        for o in &cited {
            let Some(record) = events.get(o).and_then(Event::observation) else {
                continue;
            };
            byproducts.push(json!({"name": format!("observation {}", record.scope), "digest": {"sha256": o},
                "annotations": {"type": "observation", "scope": record.scope, "observer": record.observer,
                    "method": record.method}}));
            if let Some(a) = &record.attachment {
                byproducts.push(json!({"name": a.file, "digest": {"sha256": a.sha256},
                    "annotations": {"type": "attachment", "observation": o}}));
            }
        }
        Ok(json!({
            "_type": STATEMENT,
            "subject": [{"name": format!("{edition}.glb"), "digest": {"sha256": release.sha256}}],
            "predicateType": SLSA,
            "predicate": {
                "buildDefinition": {
                    "buildType": format!("{}/compose/v1", builder_id()),
                    "externalParameters": {"edition": edition, "candidate": candidate,
                        "trim": bom["trim"], "work_order": bom["work_order"]},
                    "internalParameters": internal,
                    "resolvedDependencies": dependencies,
                },
                "runDetails": {
                    "builder": {"id": builder_id(), "version": version},
                    "metadata": {"invocationId": format!("tx:{published}"),
                        "startedOn": replay::format_instant(started),
                        "finishedOn": replay::format_instant(publish.body.recorded_unix_ms)},
                    "byproducts": byproducts,
                },
            },
        }))
    }

    /// Sign an edition's statement as a release manager, keep the envelope in
    /// the ledger and write it beside the released GLB.
    pub(super) fn attest(&self, edition: &str) -> Result<Value> {
        let key = self.db.key().context("attest is signed")?;
        let catalog = self.catalog()?;
        let roles = catalog
            .signers
            .get(&key.name)
            .map(|s| s.roles.clone())
            .unwrap_or_default();
        refuse_unless!(
            roles.contains(signing::RELEASE_MANAGER),
            "lacks-authority",
            json!({"signer": key.name, "role": signing::RELEASE_MANAGER}),
            "Attesting a release takes the {} role, which {} lacks",
            signing::RELEASE_MANAGER,
            key.name
        );
        refuse_unless!(
            self.db.get("editions", edition)?.is_some(),
            "unknown-edition",
            json!({"edition": edition}),
            "No edition named {edition}"
        );
        let statement = self.statement(edition)?;
        let envelope = seal(key, IN_TOTO, &serde_json::to_vec(&statement)?);
        let mut bytes = serde_json::to_vec(&envelope)?;
        bytes.push(b'\n');
        if let Some(existing) = self.db.get("attestations", edition)? {
            refuse_unless!(
                existing == bytes,
                "already-attested",
                json!({"edition": edition}),
                "{edition} already carries an attestation by another signer"
            );
        } else {
            self.db.insert("attestations", edition, &bytes)?;
        }
        let deps = &statement["predicate"]["buildDefinition"]["resolvedDependencies"];
        let byproducts = &statement["predicate"]["runDetails"]["byproducts"];
        Ok(
            json!({"edition": edition, "attestation": format!(".botty-shop/exports/{edition}.intoto.jsonl"),
            "sha256": digest(&bytes), "signer": key.name, "subject": statement["subject"][0],
            "predicate_type": SLSA, "resolved_dependencies": deps.as_array().map_or(0, Vec::len),
            "byproducts": byproducts.as_array().map_or(0, Vec::len)}),
        )
    }

    /// Write an attestation the ledger holds to its file beside the GLB.
    pub(super) fn export_attestation(&self, receipt: &Value) -> Result<()> {
        let edition = receipt["edition"].as_str().context("Missing edition")?;
        let bytes = self.db.require("attestations", edition)?;
        immutable(
            &self
                .root
                .join(receipt["attestation"].as_str().context("Missing path")?),
            &bytes,
        )
    }

    /// Check an edition's attestation, from the ledger or from `file`: a
    /// release manager in force when it was recorded signed it, and its
    /// statement is the one the ledger gives now.
    pub(super) fn check_attestation(
        &self,
        edition: &str,
        file: Option<&str>,
        problems: &mut Vec<String>,
    ) -> Result<Value> {
        let recorded = self.db.written("attestations", edition)?;
        let bytes = match (file, recorded) {
            (Some(f), _) => fs::read(self.local(f)?)?,
            (None, Some(_)) => self.db.require("attestations", edition)?,
            (None, None) => return Ok(Value::Null),
        };
        // The exported file is the one an outside verifier reads, so it must
        // be the ledger's copy byte for byte.
        let export = format!(".botty-shop/exports/{edition}.intoto.jsonl");
        let exported_differs = file.is_none()
            && fs::read(self.root.join(&export)).is_ok_and(|exported| exported != bytes);
        if exported_differs {
            problems.push(format!(
                "{export} differs from the attestation the ledger holds"
            ));
        }
        let seq = match recorded {
            Some(seq) => seq,
            None => self.db.tip()?.0,
        };
        let signers = self.signers_at(seq)?;
        let mut report = json!({"source": file.unwrap_or("ledger"), "sha256": digest(&bytes),
            "tx": recorded, "signer": null, "verified": false});
        let envelope: Value = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(_) => {
                problems.push("The attestation is not a JSON envelope".into());
                return Ok(report);
            }
        };
        let (payload, name) = match opened(&envelope, IN_TOTO, &signers, signing::RELEASE_MANAGER) {
            Ok(opened) => opened,
            Err(e) => {
                problems.push(format!("Attestation: {e}"));
                return Ok(report);
            }
        };
        report["signer"] = json!(name);
        let statement: Value = serde_json::from_slice(&payload).unwrap_or(Value::Null);
        let mut differ = Vec::new();
        differences(&statement, &self.statement(edition)?, "", &mut differ);
        if differ.is_empty() {
            report["verified"] = json!(!exported_differs);
        } else {
            problems.push(format!(
                "The attested statement differs from the ledger at {}",
                differ.join(", ")
            ));
        }
        Ok(report)
    }

    /// Recompose an edition's GLB in a scratch directory from the source
    /// files its BOM pinned, with the bundled composer or `composer`, and
    /// require the released bytes.
    pub(super) fn rebuild(
        &self,
        edition: &str,
        composer: Option<&str>,
        problems: &mut Vec<String>,
    ) -> Result<Value> {
        let release = self.release(edition)?;
        let candidate = release.candidate.as_str();
        let bom = self.candidate(candidate)?;
        let bundle = match composer {
            Some(path) => fs::read(self.local(path)?)?,
            None => COMPOSER.to_vec(),
        };
        let used = digest(&bundle);
        let recorded: Option<String> = self
            .db
            .get("builds", candidate)?
            .map(|b| serde_json::from_slice::<Value>(&b))
            .transpose()?
            .and_then(|b| b["composer_sha256"].as_str().map(str::to_owned));
        match &recorded {
            Some(r) if *r != used => problems.push(format!(
                "The composer bundle {} differs from the recorded {}",
                &used[..12],
                &r[..12.min(r.len())]
            )),
            None => problems.push(format!(
                "No composer was recorded for candidate {}",
                self.display(candidate)
            )),
            _ => {}
        }
        let scratch = tempfile::tempdir()?;
        let dir = scratch.path().canonicalize()?;
        let mut sources = Vec::new();
        let mut refused = false;
        for (file, sha) in bom["file"]["dependencies"]
            .as_object()
            .context("Missing source list")?
        {
            let mut hint = "";
            let state = match fs::read(self.root.join(file)) {
                Err(_) => "missing",
                Ok(bytes) if digest(&bytes) != *sha => {
                    hint = lfs_hint(&bytes);
                    "differs"
                }
                Ok(bytes) => {
                    let to = dir.join(file);
                    fs::create_dir_all(to.parent().context("Missing parent")?)?;
                    fs::write(to, bytes)?;
                    "matches"
                }
            };
            if state != "matches" {
                refused = true;
                problems.push(format!(
                    "Source {file} {state} from its pinned digest{hint}"
                ));
            }
            sources.push(json!({"file": file, "sha256": sha, "state": state}));
        }
        let mut report = json!({"composer": {"recorded": recorded, "used": used},
            "sources": sources, "released": release.sha256, "sha256": null, "identical": false});
        if refused {
            return Ok(report);
        }
        let out = dir.join("rebuilt.glb");
        let composed = self.compose_in(
            &dir,
            &bundle,
            json!({"slots": bom["slots"], "finish": bom["finish"]}),
            Some(&out),
        );
        if let Err(e) = composed {
            problems.push(format!("The composer failed: {e:#}"));
            return Ok(report);
        }
        let sha = digest(&fs::read(&out)?);
        report["sha256"] = json!(sha);
        report["identical"] = json!(release.sha256 == sha.as_str());
        if report["identical"] != true {
            problems.push(format!(
                "The rebuilt GLB {} differs from the released {}",
                &sha[..12],
                &release.sha256[..12]
            ));
        }
        Ok(report)
    }

    /// The chain behind a saved car, an edition or a GLB file or digest:
    /// installation, package load, release and attestation, decisions,
    /// observations, part revisions and pinned source files, each with
    /// its signer and a verdict.
    pub(super) fn provenance(&self, target: &str, trust: Option<&str>) -> Result<Value> {
        self.audited(|| self.provenance_of(target, trust))
    }

    fn provenance_of(&self, target: &str, trust: Option<&str>) -> Result<Value> {
        let check = self.ledger_check(trust)?;
        let mut problems = check.problems.clone();
        let mut out = json!({"target": target, "save": null, "load": null, "glb": null});
        let edition = if self.db.get("editions", target)?.is_some() {
            out["kind"] = json!("edition");
            target.to_owned()
        } else if let Some(sha) = self.glb_digest(target)? {
            out["kind"] = json!("glb");
            let edition = self.bytes_of(&json!(sha))?;
            refuse_unless!(
                edition.is_some(),
                "unknown-glb",
                json!({"sha256": sha}),
                "No release has the GLB bytes {}",
                &sha[..12]
            );
            out["glb"] = json!({"sha256": sha, "edition": edition, "verified": true});
            edition.unwrap_or_default()
        } else {
            let history = self.service_history(target)?;
            refuse_unless!(
                !history.is_empty(),
                "unknown-handle",
                json!({"target": target}),
                "{target} names no edition, GLB or saved car"
            );
            out["kind"] = json!("save");
            let installed = history.last().cloned().unwrap_or_default();
            let event = s(&installed["event"]);
            let mut save = json!({"instance": target, "event": event, "load": installed["load"],
                "installed_sha256": installed["installed_sha256"], "installations": history.len()});
            merge(
                &mut save,
                self.attribution(&check, "service-events", event)?,
            );
            let id = s(&installed["load"]);
            let load = self.record("loads", id)?;
            let registered = self.attribution(&check, "loads", id)?;
            let seq = registered["tx"].as_i64().unwrap_or(0);
            let packager = check_load(&load, &self.signers_at(seq)?);
            if let Err(e) = &packager {
                problems.push(format!("Load {id}: {e}"));
            }
            let bytes_of = self.bytes_of(&load["selected_sha256"])?;
            out["load"] = json!({"event": id, "packager": packager.as_ref().ok(),
                "registered_by": registered["signer"], "tx": registered["tx"],
                "package_sha256": load["package_sha256"], "requested_edition": load["edition"],
                "requested_sha256": load["requested_sha256"], "selected_resource": load["selected_resource"],
                "selected_sha256": load["selected_sha256"], "bytes_of": bytes_of,
                "fallback_reason": load["fallback_reason"],
                "matches_release": load["selected_sha256"] == load["requested_sha256"],
                "verified": registered["verified"] == true && packager.is_ok()});
            out["save"] = save;
            refuse_unless!(
                bytes_of.is_some(),
                "unknown-glb",
                json!({"sha256": load["selected_sha256"]}),
                "No release has the bytes load {id} ran"
            );
            bytes_of.unwrap_or_default()
        };
        let release = self.release(&edition)?;
        let candidate = release.candidate.clone();
        let mut replayed = Vec::new();
        self.replay(&edition, &mut replayed)?;
        problems.extend(replayed.iter().cloned());
        let build: Value = self
            .db
            .get("builds", &candidate)?
            .map(|b| serde_json::from_slice(&b))
            .transpose()?
            .unwrap_or(Value::Null);
        let mut r = json!({"edition": edition, "candidate": candidate, "receipt_id": release.receipt_id,
            "sha256": release.sha256, "build": build});
        merge(&mut r, self.attribution(&check, "editions", &edition)?);
        if !replayed.is_empty() {
            r["verified"] = json!(false);
        }
        out["release"] = r;
        out["attestation"] = match self.check_attestation(&edition, None, &mut problems)? {
            Value::Null => Value::Null,
            mut a => {
                let by = self.attribution(&check, "attestations", &edition)?;
                a["verified"] = json!(a["verified"] == true && by["verified"] == true);
                a["file"] = json!(format!(".botty-shop/exports/{edition}.intoto.jsonl"));
                a
            }
        };
        let (_, events) = self.events(&candidate)?;
        let now = self.history(&candidate)?;
        let mut decisions = Vec::new();
        let mut cited: Vec<String> = Vec::new();
        for d in &release.dispositions {
            let id = d.id.as_str();
            let ruling = events.get(id).and_then(Event::ruling);
            let current = now
                .current
                .iter()
                .find(|c| c.id == id)
                .map_or(json!("withdrawn"), |c| json!(c.status));
            let mut row = json!({"id": id, "handle": self.display(id), "scope": d.scope,
                "author": ruling.map(|r| &r.author), "at_release": d.status, "now": current});
            merge(&mut row, self.attribution(&check, "events", id)?);
            decisions.push(row);
            for o in ruling.into_iter().flat_map(|r| &r.support) {
                if !cited.contains(o) {
                    cited.push(o.clone());
                }
            }
        }
        let mut observations = Vec::new();
        for o in &cited {
            let Some(record) = events.get(o).and_then(Event::observation) else {
                continue;
            };
            let attachment = match &record.attachment {
                Some(a) => {
                    let sha = &a.sha256;
                    let stored = fs::read(self.store().join("attachments").join(sha)).ok();
                    json!({"file": a.file, "sha256": sha,
                        "verified": stored.is_some_and(|b| digest(&b) == *sha)})
                }
                None => Value::Null,
            };
            let mut row = json!({"id": o, "handle": self.display(o), "scope": record.scope,
                "observer": record.observer, "attachment": attachment});
            merge(&mut row, self.attribution(&check, "events", o)?);
            if row["attachment"]["verified"] == false {
                row["verified"] = json!(false);
            }
            observations.push(row);
        }
        let bom = &release.bom;
        let mut parts = Vec::new();
        for (role, slot) in bom["slots"].as_object().into_iter().flatten() {
            let part = slot["id"].as_str().unwrap_or(role);
            let fingerprint = &bom["file"]["part_bindings"][part];
            let bound = self.db.get("parts", part)?;
            let mut row = json!({"role": role, "part": part, "fingerprint": fingerprint});
            merge(&mut row, self.attribution(&check, "parts", part)?);
            if bound.as_deref() != fingerprint.as_str().map(str::as_bytes) {
                row["verified"] = json!(false);
                problems.push(format!("Part {part} is bound to other source bytes"));
            }
            parts.push(row);
        }
        // Source digests are pinned in the catalog the candidate was
        // composed under; the transaction that first recorded it vouches
        // for them.
        let pinned_by = match self
            .db
            .written("candidates", &candidate)?
            .map(|seq| self.db.catalog_at(seq))
            .transpose()?
            .flatten()
        {
            Some(sha) => self.attribution(&check, "catalogs", &sha)?,
            None => json!({"tx": null, "signer": null, "verified": false}),
        };
        let mut sources = Vec::new();
        for (file, sha) in bom["file"]["dependencies"]
            .as_object()
            .into_iter()
            .flatten()
        {
            let mut hint = "";
            let state = match fs::read(self.root.join(file)) {
                Err(_) => "missing",
                Ok(bytes) if digest(&bytes) != *sha => {
                    hint = lfs_hint(&bytes);
                    "differs"
                }
                Ok(_) => "matches",
            };
            if state != "matches" {
                problems.push(format!(
                    "Source {file} {state} from its pinned digest{hint}"
                ));
            }
            let mut row = json!({"file": file, "sha256": sha, "state": state});
            merge(&mut row, pinned_by.clone());
            row["verified"] = json!(state == "matches" && pinned_by["verified"] == true);
            sources.push(row);
        }
        out["decisions"] = json!(decisions);
        out["observations"] = json!(observations);
        out["parts"] = json!(parts);
        out["sources"] = json!(sources);
        let links_verified = ["save", "load", "release"]
            .iter()
            .all(|k| out[*k].is_null() || out[*k]["verified"] == true)
            && (out["attestation"].is_null() || out["attestation"]["verified"] == true)
            && ["decisions", "observations", "parts", "sources"]
                .iter()
                .all(|k| {
                    out[*k]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .all(|r| r["verified"] == true)
                });
        // The keys behind every signer named above, so a project rebuilt
        // under other keys with the same names reads differently.
        let mut named = BTreeSet::new();
        for k in ["save", "load", "release", "attestation"] {
            named.extend(out[k]["signer"].as_str().map(str::to_owned));
            named.extend(out[k]["packager"].as_str().map(str::to_owned));
        }
        for k in ["decisions", "observations", "parts", "sources"] {
            for r in out[k].as_array().into_iter().flatten() {
                named.extend(r["signer"].as_str().map(str::to_owned));
            }
        }
        // A packager signs load envelopes rather than transactions; its key is
        // the one botty.json pins.
        let pinned = self.signers_at(self.db.tip()?.0)?;
        let keys: BTreeMap<&String, BTreeSet<String>> = named
            .iter()
            .map(|name| {
                let keys = check.keys.get(name).cloned().unwrap_or_else(|| {
                    pinned
                        .get(name)
                        .map(|s| s.public_key.clone())
                        .into_iter()
                        .collect()
                });
                (name, keys)
            })
            .collect();
        out["keys"] = json!(keys);
        out["verified"] = json!(links_verified && problems.is_empty());
        out["problems"] = json!(problems);
        Ok(out)
    }

    /// The SHA-256 of a GLB named by a file path or given as a digest.
    fn glb_digest(&self, target: &str) -> Result<Option<String>> {
        let path = self.root.join(target);
        if path.is_file() {
            return Ok(Some(digest(&fs::read(path)?)));
        }
        Ok(identifier(target).is_ok().then(|| target.to_owned()))
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn merge(into: &mut Value, from: Value) {
    if let (Some(a), Value::Object(b)) = (into.as_object_mut(), from) {
        a.extend(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelopes_open_only_for_a_pinned_signer_with_the_role() {
        let ana = signing::Key::generate("ana");
        let mut signers = signing::Signers::new();
        signers.insert(
            "ana".into(),
            signing::Signer {
                public_key: ana.public_key(),
                roles: [PACKAGER.to_owned()].into(),
            },
        );
        let envelope = seal(&ana, LOAD_TYPE, b"{}");
        let (payload, name) = opened(&envelope, LOAD_TYPE, &signers, PACKAGER).unwrap();
        assert_eq!(
            (payload.as_slice(), name.as_str()),
            (b"{}".as_slice(), "ana")
        );
        let code = |r: Result<(Vec<u8>, String)>| {
            r.unwrap_err()
                .downcast_ref::<crate::refusal::Refusal>()
                .unwrap()
                .code
        };
        assert_eq!(
            code(opened(&envelope, IN_TOTO, &signers, PACKAGER)),
            "invalid-signature"
        );
        assert_eq!(
            code(opened(&envelope, LOAD_TYPE, &signers, "inspector")),
            "lacks-authority"
        );
        let mut forged = envelope.clone();
        forged["payload"] = json!(B64.encode(b"{\"x\":1}"));
        assert_eq!(
            code(opened(&forged, LOAD_TYPE, &signers, PACKAGER)),
            "invalid-signature"
        );
        let mallory = signing::Key::generate("ana");
        let other = seal(&mallory, LOAD_TYPE, b"{}");
        assert_eq!(
            code(opened(&other, LOAD_TYPE, &signers, PACKAGER)),
            "invalid-signature"
        );
    }

    #[test]
    fn pae_follows_dsse() {
        assert_eq!(pae("t", b"ab"), b"DSSEv1 1 t 2 ab".to_vec());
    }
}
