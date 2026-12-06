//! Signed transactions: every logged write is signed by a key the project
//! trusted at that point, and `verify` checks each signature offline on a
//! copy of the project. Each test tampers with a copy the way someone with
//! file access could and requires `verify` to reject it.
use ed25519_dalek::{Signer as _, SigningKey};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct Project {
    _dir: tempfile::TempDir,
    keys: PathBuf,
    path: PathBuf,
}

impl Project {
    fn run(&self, project: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_botty-shop"))
            .env("BOTTY_SHOP_KEYS", &self.keys)
            .env("BOTTY_SHOP_SIGNER", "ana")
            .arg("--project")
            .arg(project)
            .arg("--json")
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> Value {
        let out = self.run(&self.path, args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn fail(&self, args: &[&str]) -> Value {
        let out = self.run(&self.path, args);
        assert!(!out.status.success(), "{args:?} succeeded");
        serde_json::from_slice(&out.stdout).unwrap()
    }

    /// A copy of the project, as someone given the files would hold it.
    fn copy(&self, name: &str) -> PathBuf {
        let to = self.path.parent().unwrap().join(name);
        copy_dir(&self.path, &to);
        to
    }

    /// `verify` on a copy, with the first signer's key as the trust root.
    fn verify(&self, copy: &Path) -> (bool, Value) {
        let ana = self.public_key("ana");
        let out = self.run(copy, &["verify", "--trust", &ana]);
        (
            out.status.success(),
            serde_json::from_slice(&out.stdout).unwrap(),
        )
    }

    fn key(&self, name: &str) -> SigningKey {
        let text = std::fs::read_to_string(self.keys.join(format!("{name}.key"))).unwrap();
        let seed: [u8; 32] = hex::decode(text.trim()).unwrap().try_into().unwrap();
        SigningKey::from_bytes(&seed)
    }

    fn public_key(&self, name: &str) -> String {
        hex::encode(self.key(name).verifying_key().to_bytes())
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A project where ana manages releases, lea inspects and dana makes, and
/// mallory holds a key the project never trusted. car.engine needs an
/// inspector's acceptance. Lea has observed and accepted the engine.
fn project() -> Project {
    let dir = tempfile::tempdir().unwrap();
    let keys = dir.path().join("keys");
    let path = dir.path().join("garage");
    let made = Command::new(env!("CARGO_BIN_EXE_botty-shop"))
        .env("BOTTY_SHOP_KEYS", &keys)
        .args(["key", "new", "ana", "lea", "dana", "mallory"])
        .output()
        .unwrap();
    assert!(made.status.success());
    let p = Project {
        _dir: dir,
        keys,
        path,
    };
    p.ok(&["init"]);
    p.ok(&["trust", "lea", "--role", "inspector"]);
    p.ok(&["trust", "dana", "--role", "maker"]);
    p.ok(&[
        "policy",
        "--condition",
        "car.engine.approver_role=inspector",
        "--condition",
        "car.engine.revision=engine-1",
    ]);
    p.ok(&["propose", "street", "--name", "street"]);
    p.ok(&[
        "evidence",
        "street",
        "car.engine",
        "lea",
        "Engine loads",
        "--label",
        "run",
        "--requirement",
        "engine-1",
    ]);
    p
}

/// A logged transaction as the ledger hashes it.
#[derive(Serialize)]
struct Tx {
    seq: i64,
    prev: String,
    recorded_unix_ms: i64,
    action: String,
    channel: String,
    catalog: Option<String>,
    writes: Vec<Write>,
    #[serde(skip_serializing_if = "Option::is_none")]
    signer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    public_key: Option<String>,
}

#[derive(Serialize)]
struct Write {
    collection: String,
    key: String,
    sha256: String,
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Open a copied ledger with every append-only trigger dropped.
fn raw(project: &Path) -> Connection {
    let db = Connection::open(project.join(".botty-shop/ledger.sqlite")).unwrap();
    let triggers: Vec<String> = db
        .prepare("SELECT name FROM sqlite_master WHERE type = 'trigger'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for t in triggers {
        db.execute_batch(&format!("DROP TRIGGER {t}")).unwrap();
    }
    db
}

/// Recompute every transaction's hash from `from` on so the chain links
/// again, and re-sign each with `signer` holding `key`, or keep the stored
/// signer and signature when `key` is `None`.
fn rebuild(db: &Connection, from: i64, signer: Option<(&str, &SigningKey)>) {
    let log: Vec<Tx> = db
        .prepare(
            "SELECT seq, prev, recorded_unix_ms, action, channel, catalog, signer, public_key
            FROM tx ORDER BY seq",
        )
        .unwrap()
        .query_map([], |r| {
            Ok(Tx {
                seq: r.get(0)?,
                prev: r.get(1)?,
                recorded_unix_ms: r.get(2)?,
                action: r.get(3)?,
                channel: r.get(4)?,
                catalog: r.get(5)?,
                writes: Vec::new(),
                signer: r.get(6)?,
                public_key: r.get(7)?,
            })
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let mut prev = String::new();
    for mut body in log {
        let seq = body.seq;
        if seq < from {
            prev = db
                .query_row("SELECT hash FROM tx WHERE seq = ?1", [seq], |r| r.get(0))
                .unwrap();
            continue;
        }
        let writes = db
            .prepare(
                "SELECT collection, key, sha256 FROM writes WHERE tx = ?1 ORDER BY collection, key",
            )
            .unwrap()
            .query_map([seq], |r| {
                Ok(Write {
                    collection: r.get(0)?,
                    key: r.get(1)?,
                    sha256: r.get(2)?,
                })
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        if let Some((name, key)) = signer {
            body.signer = Some(name.to_owned());
            body.public_key = Some(hex::encode(key.verifying_key().to_bytes()));
        }
        body.prev = prev.clone();
        body.writes = writes;
        let hash = sha(&serde_json::to_vec_pretty(&body).unwrap());
        db.execute(
            "UPDATE tx SET prev = ?2, hash = ?3, signer = ?4, public_key = ?5 WHERE seq = ?1",
            params![seq, prev, hash, body.signer, body.public_key],
        )
        .unwrap();
        if let Some((_, key)) = signer {
            let signature = hex::encode(key.sign(&hex::decode(&hash).unwrap()).to_bytes());
            db.execute(
                "UPDATE tx SET signature = ?2 WHERE seq = ?1",
                params![seq, signature],
            )
            .unwrap();
        }
        prev = hash;
    }
}

/// Rewrite the note on the engine observation and return the transaction
/// that logged it.
fn edit_observation(db: &Connection) -> i64 {
    let (key, value): (String, Vec<u8>) = db
        .query_row(
            "SELECT key, value FROM records WHERE collection = 'events'
            AND json_extract(CAST(value AS TEXT), '$.label') = 'run'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let edited = String::from_utf8(value)
        .unwrap()
        .replace("Engine loads", "Engine loads and drives");
    db.execute(
        "UPDATE records SET value = ?2 WHERE collection = 'events' AND key = ?1",
        params![key, edited.as_bytes()],
    )
    .unwrap();
    db.execute(
        "UPDATE writes SET sha256 = ?2 WHERE collection = 'events' AND key = ?1",
        params![key, sha(edited.as_bytes())],
    )
    .unwrap();
    db.query_row(
        "SELECT tx FROM writes WHERE collection = 'events' AND key = ?1",
        [&key],
        |r| r.get(0),
    )
    .unwrap()
}

fn problems(report: &Value) -> Vec<String> {
    report["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn an_intact_copy_verifies_offline() {
    let p = project();
    p.ok(&[
        "decide",
        "street",
        "car.engine",
        "lea",
        "accept",
        "Loads",
        "--support",
        "run",
    ]);
    let copy = p.copy("copy");
    let (verified, report) = p.verify(&copy);
    assert!(verified, "{report}");
    assert_eq!(
        report["ledger"]["signed_by"],
        json!({"ana": 5, "lea": 2}),
        "{report}"
    );
    // A different trust root rejects the same copy.
    let out = p.run(&copy, &["verify", "--trust", &p.public_key("mallory")]);
    assert!(!out.status.success());
}

#[test]
fn a_chain_re_signed_by_an_untrusted_key_is_rejected() {
    let p = project();
    let copy = p.copy("forged");
    let db = raw(&copy);
    let from = edit_observation(&db);
    rebuild(&db, from, Some(("mallory", &p.key("mallory"))));
    drop(db);
    let (verified, report) = p.verify(&copy);
    assert!(!verified);
    // The rebuilt chain recomputes, so only the signatures give it away.
    assert_eq!(report["ledger"]["chain"], "intact", "{report}");
    assert_eq!(report["ledger"]["altered"], json!([]), "{report}");
    assert!(
        problems(&report)
            .iter()
            .any(|m| m.contains("mallory is not a trusted signer")),
        "{report}"
    );

    // Signing as lea with mallory's key fails the same way.
    let copy = p.copy("impersonated");
    let db = raw(&copy);
    let from = edit_observation(&db);
    rebuild(&db, from, Some(("lea", &p.key("mallory"))));
    drop(db);
    let (verified, report) = p.verify(&copy);
    assert!(!verified);
    assert!(
        problems(&report)
            .iter()
            .any(|m| m.contains("lea signed with a key botty.json does not pin for lea")),
        "{report}"
    );
}

#[test]
fn changed_evidence_bytes_are_rejected() {
    let p = project();
    // Edited in place, the record no longer matches its logged digest.
    let copy = p.copy("edited");
    let db = raw(&copy);
    let (key, value): (String, Vec<u8>) = db
        .query_row(
            "SELECT key, value FROM records WHERE collection = 'events'
            AND json_extract(CAST(value AS TEXT), '$.label') = 'run'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let edited = String::from_utf8(value).unwrap().replace("loads", "drives");
    db.execute(
        "UPDATE records SET value = ?2 WHERE collection = 'events' AND key = ?1",
        params![key, edited.as_bytes()],
    )
    .unwrap();
    drop(db);
    let (verified, report) = p.verify(&copy);
    assert!(!verified);
    assert_eq!(report["ledger"]["altered"][0]["key"], key, "{report}");

    // With digests and hashes rebuilt, the old signatures no longer match.
    let copy = p.copy("rehashed");
    let db = raw(&copy);
    let from = edit_observation(&db);
    rebuild(&db, from, None);
    drop(db);
    let (verified, report) = p.verify(&copy);
    assert!(!verified);
    assert_eq!(report["ledger"]["chain"], "intact", "{report}");
    assert!(
        problems(&report).contains(&format!(
            "Transaction {from} carries a signature its public key did not make"
        )),
        "{report}"
    );
}

/// Append an acceptance of `scope` by `author`, citing the engine
/// observation, written around the shop and signed with `key`. Returns its
/// transaction.
fn forge_acceptance(copy: &Path, scope: &str, author: &str, key: &SigningKey) -> i64 {
    let db = raw(copy);
    let (candidate, head): (String, String) = db
        .query_row(
            "SELECT key, CAST(value AS TEXT) FROM records WHERE collection = 'heads'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let support: String = db
        .query_row(
            "SELECT key FROM records WHERE collection = 'events'
            AND json_extract(CAST(value AS TEXT), '$.label') = 'run'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let record = serde_json::to_vec_pretty(&json!({"type":"ruling","scope":scope,
        "author":author,"verdict":"accept","note":"Loads","support":[support],"supersedes":null,
        "parent":head,"candidate":candidate,"recorded_unix_ms":4102444800000u64}))
    .unwrap();
    let id = sha(&record);
    let (seq, catalog): (i64, String) = db
        .query_row(
            "SELECT MAX(seq) + 1, (SELECT catalog FROM tx WHERE catalog IS NOT NULL
            ORDER BY seq DESC LIMIT 1) FROM tx",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    db.execute(
        "INSERT INTO records VALUES ('events', ?1, ?2)",
        params![id, record],
    )
    .unwrap();
    db.execute(
        "UPDATE records SET value = ?2 WHERE collection = 'heads' AND key = ?1",
        params![candidate, id.as_bytes()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO tx (seq, prev, hash, recorded_unix_ms, action, channel, catalog)
        VALUES (?1, '', 'pending', 4102444800000, 'decide', 'cli', ?2)",
        params![seq, catalog],
    )
    .unwrap();
    for (collection, key, digest) in [
        ("events", id.clone(), sha(&record)),
        ("heads", candidate.clone(), sha(id.as_bytes())),
    ] {
        db.execute(
            "INSERT INTO writes VALUES (?1, ?2, ?3, ?4)",
            params![seq, collection, key, digest],
        )
        .unwrap();
    }
    rebuild(&db, seq, Some((author, key)));
    seq
}

#[test]
fn a_decision_without_the_required_role_is_rejected() {
    let p = project();
    // At write time: dana is trusted but is no inspector.
    let refused = p.fail(&[
        "decide",
        "street",
        "car.engine",
        "dana",
        "accept",
        "Loads",
        "--support",
        "run",
    ]);
    assert_eq!(refused["code"], "acceptance-lacks-evidence", "{refused}");
    assert!(
        refused["gaps"][0]
            .as_str()
            .unwrap()
            .contains("dana lacks the inspector role"),
        "{refused}"
    );

    // At verify time: the same acceptance written around the shop and signed
    // with dana's own trusted key.
    let copy = p.copy("forged-decision");
    let seq = forge_acceptance(&copy, "car.engine", "dana", &p.key("dana"));
    let (verified, report) = p.verify(&copy);
    assert!(!verified);
    assert_eq!(
        problems(&report),
        [format!(
            "Transaction {seq} (decide): dana accepted car.engine without the inspector role"
        )],
        "{report}"
    );
}

#[test]
fn unsigned_and_mismatched_writes_are_refused() {
    let p = project();
    let mut unsigned = Command::new(env!("CARGO_BIN_EXE_botty-shop"));
    unsigned
        .env("BOTTY_SHOP_KEYS", &p.keys)
        .env_remove("BOTTY_SHOP_SIGNER")
        .arg("--project")
        .arg(&p.path)
        .args(["--json", "propose", "rally"]);
    let out = unsigned.output().unwrap();
    assert!(!out.status.success());
    let error: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(error["code"], "unsigned-write");
    let code = |args: &[&str]| p.fail(args)["code"].clone();
    assert_eq!(
        code(&[
            "--signer",
            "ana",
            "evidence",
            "street",
            "car.engine",
            "lea",
            "x"
        ]),
        "signer-mismatch"
    );
    assert_eq!(
        code(&["evidence", "street", "car.engine", "mallory", "x"]),
        "untrusted-signer"
    );
    assert_eq!(
        code(&["evidence", "street", "car.engine", "nobody", "x"]),
        "unknown-key"
    );
    assert_eq!(
        code(&[
            "--signer",
            "lea",
            "trust",
            "lea",
            "--role",
            "release-manager"
        ]),
        "lacks-authority"
    );
    assert_eq!(code(&["untrust", "ana"]), "last-release-manager");
    assert_eq!(
        code(&["trust", "ana", "--role", "inspector"]),
        "last-release-manager"
    );
}

/// A release manager who hand-edits the signers out of botty.json cannot
/// log that catalog with `policy`, and a log that records it anyway, signed
/// around the shop with the release manager's own key, fails `verify`.
#[test]
fn a_catalog_without_a_release_manager_is_refused() {
    let p = project();
    let catalog_path = p.path.join("botty.json");
    let pinned = std::fs::read(&catalog_path).unwrap();
    let mut catalog: Value = serde_json::from_slice(&pinned).unwrap();
    catalog.as_object_mut().unwrap().remove("signers");
    std::fs::write(&catalog_path, serde_json::to_vec_pretty(&catalog).unwrap()).unwrap();
    let refused = p.fail(&["policy", "--require", "car.paint"]);
    assert_eq!(refused["code"], "last-release-manager", "{refused}");
    std::fs::write(&catalog_path, &pinned).unwrap();

    let copy = p.copy("emptied-signers");
    let db = raw(&copy);
    let bytes = serde_json::to_vec_pretty(&catalog).unwrap();
    let digest = sha(&bytes);
    let seq: i64 = db
        .query_row("SELECT MAX(seq) + 1 FROM tx", [], |r| r.get(0))
        .unwrap();
    db.execute(
        "INSERT INTO records VALUES ('catalogs', ?1, ?2)",
        params![digest, bytes],
    )
    .unwrap();
    db.execute(
        "INSERT INTO tx (seq, prev, hash, recorded_unix_ms, action, channel, catalog)
        VALUES (?1, '', 'pending', 4102444800000, 'policy', 'cli', ?2)",
        params![seq, digest],
    )
    .unwrap();
    db.execute(
        "INSERT INTO writes VALUES (?1, 'catalogs', ?2, ?3)",
        params![seq, digest, sha(&bytes)],
    )
    .unwrap();
    rebuild(&db, seq, Some(("ana", &p.key("ana"))));
    drop(db);
    let (verified, report) = p.verify(&copy);
    assert!(!verified);
    assert!(
        problems(&report).contains(&format!(
            "Transaction {seq} (policy): Once signers are pinned, botty.json must keep a signer \
            with the release-manager role"
        )),
        "{report}"
    );
}

/// `car.paint` is required and has no rule. With the engine accepted, an
/// acceptance of the paint that cites the engine observation, signed around
/// the shop, leaves the gate closed on car.paint alone.
#[test]
fn an_acceptance_citing_another_requirement_keeps_the_gate_closed() {
    let p = project();
    p.ok(&[
        "policy",
        "--require",
        "car.paint",
        "--unrequire",
        "WheelFL.fit",
    ]);
    p.ok(&[
        "decide",
        "street",
        "car.engine",
        "lea",
        "accept",
        "Loads",
        "--support",
        "run",
    ]);
    let copy = p.copy("cross-cited");
    forge_acceptance(&copy, "car.paint", "ana", &p.key("ana"));
    let (verified, report) = p.verify(&copy);
    assert!(verified, "{report}");
    let out = p.run(&copy, &["publish", "street", "street-v1"]);
    assert!(!out.status.success(), "publish opened the gate");
    let refused: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(refused["missing"], json!(["car.paint"]), "{refused}");
}

/// The same cross-cited acceptance in a published edition. The copy
/// publishes under a policy without car.paint, then its release record is
/// rewritten to claim car.paint required and is signed again around the
/// shop. `verify EDITION` replays the gate on the frozen review and finds it
/// closed.
#[test]
fn a_release_resting_on_a_cross_cited_acceptance_fails_its_replay() {
    let p = project();
    p.ok(&[
        "policy",
        "--require",
        "car.paint",
        "--unrequire",
        "WheelFL.fit",
    ]);
    p.ok(&[
        "decide",
        "street",
        "car.engine",
        "lea",
        "accept",
        "Loads",
        "--support",
        "run",
    ]);
    let copy = p.copy("cross-cited-edition");
    let forged = forge_acceptance(&copy, "car.paint", "ana", &p.key("ana"));
    for args in [
        &["policy", "--unrequire", "car.paint"][..],
        &["publish", "street", "street-v1"],
    ] {
        let out = p.run(&copy, args);
        assert!(out.status.success(), "{args:?}");
    }

    let db = raw(&copy);
    let (seq, bytes): (i64, Vec<u8>) = db
        .query_row(
            "SELECT w.tx, r.value FROM writes w JOIN records r
            ON r.collection = w.collection AND r.key = w.key
            WHERE w.collection = 'editions' AND w.key = 'street-v1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(seq > forged);
    let mut release: Value = serde_json::from_slice(&bytes).unwrap();
    let old_receipt = release["receipt_id"].as_str().unwrap().to_owned();
    release["policy"]["required"] = json!(["car.engine", "car.paint"]);
    release.as_object_mut().unwrap().remove("receipt_id");
    let receipt = serde_json::to_vec_pretty(&release).unwrap();
    let receipt_id = sha(&receipt);
    release["receipt_id"] = json!(receipt_id);
    let edition = serde_json::to_vec_pretty(&release).unwrap();
    db.execute(
        "UPDATE records SET value = ?1 WHERE collection = 'editions' AND key = 'street-v1'",
        params![edition],
    )
    .unwrap();
    db.execute(
        "UPDATE records SET key = ?1, value = ?2 WHERE collection = 'releases' AND key = ?3",
        params![receipt_id, receipt, old_receipt],
    )
    .unwrap();
    db.execute(
        "UPDATE writes SET sha256 = ?2 WHERE tx = ?1 AND collection = 'editions'",
        params![seq, sha(&edition)],
    )
    .unwrap();
    db.execute(
        "UPDATE writes SET key = ?2, sha256 = ?3 WHERE tx = ?1 AND collection = 'releases'",
        params![seq, receipt_id, sha(&receipt)],
    )
    .unwrap();
    rebuild(&db, seq, Some(("ana", &p.key("ana"))));
    drop(db);

    let ana = p.public_key("ana");
    let out = p.run(&copy, &["verify", "street-v1", "--trust", &ana]);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(!out.status.success(), "{report}");
    let found = problems(&report);
    assert!(
        found.iter().any(|p| p.starts_with(
            "The gate does not open on the frozen review: blocking [], missing [\"car.paint\"]"
        )),
        "{report}"
    );
}
