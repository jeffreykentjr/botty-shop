//! The transaction is the visibility boundary for every shop operation, and
//! the ledger logs each one. A write transaction adds one numbered row to
//! `tx`, hash-linked to the row before it, and lists the digest of every
//! record it wrote in `writes`. Reads check records against those digests
//! and can be held to what had been written by an earlier transaction.
use super::{digest, encoded, now_ms};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params, types::ValueRef};
use serde::Serialize;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    path::Path,
    time::Duration,
};

/// Indexed generated columns and the JSON field each reads.
const INDEXED: [(&str, &str); 8] = [
    ("f_candidate", "candidate"),
    ("f_parent", "parent"),
    ("f_scope", "scope"),
    ("f_edition", "edition"),
    ("f_request", "request"),
    ("f_instance", "instance"),
    ("f_load", "load"),
    ("f_role", "role"),
];

/// Whether a connection is backed by a file rather than memory.
fn path_exists(db: &Connection) -> bool {
    db.path().is_some_and(|p| !p.is_empty())
}

/// The operation a write transaction performs, the channel it arrived on and
/// the key that signs it.
pub struct Writer {
    pub action: String,
    pub channel: &'static str,
    pub key: crate::signing::Key,
}

pub struct Ledger {
    db: Connection,
    writer: Option<Writer>,
    /// Records this transaction wrote, with the SHA-256 of each value.
    pending: RefCell<BTreeMap<(String, String), String>>,
    /// Reads see only records written by transactions up to this number.
    horizon: Cell<Option<i64>>,
    /// Whether the ledger keeps a log. Once it does, a stored record that no
    /// transaction logged was written around the shop and is never read.
    logged: Cell<bool>,
    /// Set while `verify` replays a release, so it can report on records
    /// written outside the log instead of refusing to read them.
    auditing: Cell<bool>,
}

/// One logged transaction. Its hash is the SHA-256 of this struct encoded as
/// the ledger encodes every record, so it covers the hash before it.
#[derive(Clone, Serialize)]
pub struct Transaction {
    pub seq: i64,
    pub prev: String,
    pub recorded_unix_ms: i64,
    pub action: String,
    pub channel: String,
    /// SHA-256 of the catalog in force, stored under `catalogs`.
    pub catalog: Option<String>,
    pub writes: Vec<Write>,
    /// The signer's name and Ed25519 public key. The signature over the hash
    /// is stored beside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_key: Option<String>,
}

/// One record a transaction wrote and the SHA-256 of the value it wrote.
#[derive(Clone, Serialize)]
pub struct Write {
    pub collection: String,
    pub key: String,
    pub sha256: String,
}

/// A logged transaction with its stored hash and the signature over it.
pub struct Logged {
    pub body: Transaction,
    pub hash: String,
    pub signature: Option<String>,
}

/// What `verify` finds when it recomputes the log against the records.
pub struct Audit {
    pub transactions: i64,
    pub head: String,
    pub records: usize,
    /// The first place the hash chain fails to recompute.
    pub broken: Option<String>,
    /// Records no transaction logged.
    pub unstamped: Vec<(String, String)>,
    /// Records that differ from the digest their last transaction logged.
    pub altered: Vec<(String, String)>,
    /// Logged records that are no longer stored.
    pub missing: Vec<(String, String)>,
    /// Transactions with no signature, or one that does not verify under
    /// the public key they name.
    pub unsigned: Vec<i64>,
    pub forged: Vec<i64>,
}

impl Ledger {
    pub fn open(dir: &Path, writer: Option<Writer>) -> Result<Self> {
        let path = dir.join("ledger.sqlite");
        let writing = writer.is_some();
        let db = if writing || path.exists() {
            if writing {
                std::fs::create_dir_all(dir)?;
            }
            Connection::open(path)?
        } else {
            Connection::open_in_memory()?
        };
        db.busy_timeout(Duration::from_secs(30))?;
        // Write-ahead logging lets reads run while a writer holds the lock.
        if writing || path_exists(&db) {
            db.pragma_update(None, "journal_mode", "WAL")?;
        }
        // Every collection is write-once except the per-candidate review heads,
        // and a head may only advance to an event whose parent is the previous
        // head. The triggers refuse other edits, replacements and deletions at
        // write time from any SQL client that leaves the schema intact; readers
        // check each record against the digest its transaction logged, which
        // catches edits made after dropping the triggers.
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS records (
            collection TEXT NOT NULL, key TEXT NOT NULL, value BLOB NOT NULL,
            PRIMARY KEY (collection, key)) WITHOUT ROWID;
            CREATE TRIGGER IF NOT EXISTS records_append_only_update
            BEFORE UPDATE ON records WHEN OLD.collection <> 'heads' OR NEW.collection <> 'heads'
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: records cannot be updated'); END;
            CREATE TRIGGER IF NOT EXISTS records_append_only_delete
            BEFORE DELETE ON records WHEN OLD.collection <> 'heads'
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: records cannot be deleted'); END;
            CREATE TRIGGER IF NOT EXISTS records_append_only_replace
            BEFORE INSERT ON records WHEN NEW.collection <> 'heads' AND EXISTS
            (SELECT 1 FROM records WHERE collection=NEW.collection AND key=NEW.key)
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: records cannot be replaced'); END;
            CREATE TRIGGER IF NOT EXISTS heads_start_at_root
            BEFORE INSERT ON records WHEN NEW.collection = 'heads' AND (EXISTS
            (SELECT 1 FROM records WHERE collection='heads' AND key=NEW.key) OR NOT EXISTS
            (SELECT 1 FROM records WHERE collection='events' AND key=CAST(NEW.value AS TEXT)
            AND json_extract(CAST(value AS TEXT), '$.parent') = ''
            AND json_extract(CAST(value AS TEXT), '$.candidate') = NEW.key))
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: a review head starts at its first event'); END;
            CREATE TRIGGER IF NOT EXISTS heads_move_forward
            BEFORE UPDATE ON records WHEN OLD.collection = 'heads' AND NEW.collection = 'heads'
            AND (NEW.key <> OLD.key OR NOT EXISTS
            (SELECT 1 FROM records WHERE collection='events' AND key=CAST(NEW.value AS TEXT)
            AND json_extract(CAST(value AS TEXT), '$.parent') = CAST(OLD.value AS TEXT)
            AND json_extract(CAST(value AS TEXT), '$.candidate') = OLD.key))
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: a review head only moves forward'); END;
            CREATE TRIGGER IF NOT EXISTS heads_never_deleted
            BEFORE DELETE ON records WHEN OLD.collection = 'heads'
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: records cannot be deleted'); END;",
        )?;
        // The log is append-only too, and a transaction can only extend the
        // chain: its number follows the newest and it names the newest hash.
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS tx (seq INTEGER PRIMARY KEY, prev TEXT NOT NULL,
            hash TEXT NOT NULL UNIQUE, recorded_unix_ms INTEGER NOT NULL, action TEXT NOT NULL,
            channel TEXT NOT NULL, catalog TEXT, signer TEXT, public_key TEXT, signature TEXT)
            STRICT;
            CREATE TABLE IF NOT EXISTS writes (tx INTEGER NOT NULL, collection TEXT NOT NULL,
            key TEXT NOT NULL, sha256 TEXT NOT NULL, PRIMARY KEY (collection, key, tx))
            STRICT, WITHOUT ROWID;
            CREATE TRIGGER IF NOT EXISTS tx_append_only_update BEFORE UPDATE ON tx
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: transactions cannot be updated'); END;
            CREATE TRIGGER IF NOT EXISTS tx_append_only_delete BEFORE DELETE ON tx
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: transactions cannot be deleted'); END;
            CREATE TRIGGER IF NOT EXISTS tx_extends_chain BEFORE INSERT ON tx
            WHEN NEW.seq IS NOT (SELECT COALESCE(MAX(seq), 0) + 1 FROM tx)
            OR NEW.prev IS NOT COALESCE((SELECT hash FROM tx ORDER BY seq DESC LIMIT 1), '')
            OR EXISTS (SELECT 1 FROM tx WHERE hash = NEW.hash)
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: a transaction extends the chain'); END;
            CREATE TRIGGER IF NOT EXISTS writes_append_only_update BEFORE UPDATE ON writes
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: writes cannot be updated'); END;
            CREATE TRIGGER IF NOT EXISTS writes_append_only_delete BEFORE DELETE ON writes
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: writes cannot be deleted'); END;
            CREATE TRIGGER IF NOT EXISTS writes_join_newest BEFORE INSERT ON writes
            WHEN NEW.tx IS NOT (SELECT MAX(seq) FROM tx) OR EXISTS (SELECT 1 FROM writes
            WHERE collection=NEW.collection AND key=NEW.key AND tx=NEW.tx)
            BEGIN SELECT RAISE(ABORT, 'append-only ledger: writes join the newest transaction'); END;",
        )?;
        // Review fields that queries filter on, read from each record's JSON
        // and indexed, so a lookup by candidate, parent or scope is an index
        // seek. Values that are not JSON, such as review heads, give NULL.
        for (column, _) in INDEXED {
            let present: bool = db.query_row(
                "SELECT COUNT(*) FROM pragma_table_xinfo('records') WHERE name = ?1",
                [column],
                |r| r.get(0),
            )?;
            if !present {
                let field = column.trim_start_matches("f_");
                db.execute_batch(&format!(
                    "ALTER TABLE records ADD COLUMN {column} TEXT GENERATED ALWAYS AS
                    (json_extract(CASE WHEN json_valid(CAST(value AS TEXT))
                    THEN CAST(value AS TEXT) END, '$.{field}')) VIRTUAL;"
                ))?;
            }
            db.execute_batch(&format!(
                "CREATE INDEX IF NOT EXISTS records_{column} ON records (collection, {column});"
            ))?;
        }
        // A log from before signing gains the signer columns; its
        // transactions stay unsigned and `verify` names them.
        let signed: bool = db.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('tx') WHERE name = 'signature'",
            [],
            |r| r.get(0),
        )?;
        if !signed {
            db.execute_batch(
                "ALTER TABLE tx ADD COLUMN signer TEXT;
                ALTER TABLE tx ADD COLUMN public_key TEXT;
                ALTER TABLE tx ADD COLUMN signature TEXT;",
            )?;
        }
        db.execute_batch(if writing { "BEGIN IMMEDIATE" } else { "BEGIN" })?;
        let ledger = Self {
            db,
            writer,
            pending: RefCell::default(),
            horizon: Cell::new(None),
            logged: Cell::new(false),
            auditing: Cell::new(false),
        };
        if writing {
            ledger.import()?;
        }
        ledger.logged.set(ledger.tip()?.0 > 0);
        Ok(ledger)
    }

    /// Log every record a ledger held before it kept a log, as one `import`
    /// transaction at the start of the chain.
    fn import(&self) -> Result<()> {
        if self.tip()?.0 > 0 {
            return Ok(());
        }
        let mut writes = Vec::new();
        for (collection, key, value) in self.rows()? {
            writes.push(Write {
                collection,
                key,
                sha256: digest(&value),
            });
        }
        if writes.is_empty() {
            return Ok(());
        }
        self.seal("import", None, writes)
    }

    fn seal(&self, action: &str, catalog: Option<&str>, writes: Vec<Write>) -> Result<()> {
        let writer = self
            .writer
            .as_ref()
            .context("Read-only transaction has writes")?;
        let (last, prev) = self.tip()?;
        // Times never decrease along the chain, so a date names a prefix of
        // the log even if the clock steps back.
        let previous: Option<i64> =
            self.db
                .query_row("SELECT MAX(recorded_unix_ms) FROM tx", [], |r| r.get(0))?;
        let now: i64 = now_ms()?.try_into()?;
        let body = Transaction {
            seq: last + 1,
            prev,
            recorded_unix_ms: previous.map_or(now, |p| now.max(p)),
            action: action.into(),
            channel: writer.channel.into(),
            catalog: catalog.map(Into::into),
            writes,
            signer: Some(writer.key.name.clone()),
            public_key: Some(writer.key.public_key()),
        };
        let hash = digest(&encoded(&body)?);
        let signature = writer.key.sign(&hash)?;
        self.db.execute(
            "INSERT INTO tx (seq, prev, hash, recorded_unix_ms, action, channel, catalog,
            signer, public_key, signature) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                body.seq,
                body.prev,
                hash,
                body.recorded_unix_ms,
                body.action,
                body.channel,
                body.catalog,
                body.signer,
                body.public_key,
                signature
            ],
        )?;
        for w in &body.writes {
            self.db.execute(
                "INSERT INTO writes VALUES (?1,?2,?3,?4)",
                params![body.seq, w.collection, w.key, w.sha256],
            )?;
        }
        Ok(())
    }

    /// Log this transaction's writes, if it made any, under the catalog it
    /// ran with, then commit.
    #[cfg(test)]
    pub fn commit(&self, catalog: Option<&str>) -> Result<()> {
        self.commit_logging(catalog, false)
    }

    /// Commit, logging a transaction even without writes when `catalog_changed`:
    /// a catalog that returns to an earlier stored version writes no record,
    /// and its change must still be logged.
    pub fn commit_logging(&self, catalog: Option<&str>, catalog_changed: bool) -> Result<()> {
        let pending = std::mem::take(&mut *self.pending.borrow_mut());
        if !pending.is_empty() || catalog_changed {
            let writes = pending
                .into_iter()
                .map(|((collection, key), sha256)| Write {
                    collection,
                    key,
                    sha256,
                })
                .collect();
            let action = self.writer.as_ref().map(|w| w.action.clone());
            self.seal(&action.unwrap_or_default(), catalog, writes)?;
        }
        Ok(self.db.execute_batch("COMMIT")?)
    }

    pub fn writing(&self) -> bool {
        self.writer.is_some()
    }

    /// Whether this transaction has written anything to log.
    pub fn has_pending(&self) -> bool {
        !self.pending.borrow().is_empty()
    }

    /// The key that signs this transaction, if it writes.
    pub fn key(&self) -> Option<&crate::signing::Key> {
        self.writer.as_ref().map(|w| &w.key)
    }

    /// The command this write transaction performs.
    pub fn action(&self) -> Option<&str> {
        self.writer.as_ref().map(|w| w.action.as_str())
    }

    /// Hold reads to what transactions up to `seq` had written.
    pub fn set_horizon(&self, seq: Option<i64>) {
        self.horizon.set(seq);
    }

    pub fn horizon(&self) -> Option<i64> {
        self.horizon.get()
    }

    /// Read records written outside the log too, for `verify` to report on.
    pub fn auditing(&self) -> bool {
        self.auditing.get()
    }

    pub fn set_auditing(&self, on: bool) {
        self.auditing.set(on);
    }

    /// A record as stored now, whatever the horizon, after checking it
    /// against the digest its newest transaction logged. Once the ledger
    /// keeps a log, a record no transaction logged or is writing is refused;
    /// before then, records are returned as stored and the first write logs
    /// them as an import.
    pub fn current(&self, collection: &str, key: &str) -> Result<Option<Vec<u8>>> {
        let row: Option<(Vec<u8>, Option<String>)> = self
            .db
            .query_row(
                "SELECT value, (SELECT sha256 FROM writes w WHERE w.collection=r.collection
                AND w.key=r.key ORDER BY tx DESC LIMIT 1) FROM records r
                WHERE collection=?1 AND key=?2",
                params![collection, key],
                |r| Ok((bytes(r.get_ref(0)?), r.get(1)?)),
            )
            .optional()?;
        let Some((value, logged)) = row else {
            return Ok(None);
        };
        let pending = self
            .pending
            .borrow()
            .get(&(collection.to_owned(), key.to_owned()))
            .cloned();
        let Some(expected) = pending.or(logged) else {
            if self.logged.get() && !self.auditing.get() {
                return Err(crate::refusal::refusal(
                    "unlogged-record",
                    format!(
                        "{} record {collection} {key} was written outside the transaction log",
                        noun(collection)
                    ),
                    serde_json::json!({"collection": collection, "key": key}),
                ));
            }
            return Ok(Some(value));
        };
        if digest(&value) != expected {
            return Err(crate::refusal::refusal(
                "digest-mismatch",
                format!(
                    "{} record digest mismatch: {collection} {key} differs from its logged digest",
                    noun(collection)
                ),
                serde_json::json!({"collection": collection, "key": key}),
            ));
        }
        Ok(Some(value))
    }

    /// Whether a transaction at or before the horizon wrote the record.
    pub fn visible(&self, collection: &str, key: &str) -> Result<bool> {
        let Some(horizon) = self.horizon.get() else {
            return Ok(true);
        };
        Ok(self
            .written(collection, key)?
            .is_some_and(|seq| seq <= horizon))
    }

    /// The transaction that first wrote a record.
    pub fn written(&self, collection: &str, key: &str) -> Result<Option<i64>> {
        Ok(self.db.query_row(
            "SELECT MIN(tx) FROM writes WHERE collection=?1 AND key=?2",
            params![collection, key],
            |r| r.get(0),
        )?)
    }

    pub fn get(&self, collection: &str, key: &str) -> Result<Option<Vec<u8>>> {
        // A head moves, so its value as of a past transaction comes from the
        // review chain, which the session walks with `current`.
        ensure!(
            collection != "heads" || self.horizon.get().is_none(),
            "Review heads as of a past transaction come from the review chain"
        );
        if !self.visible(collection, key)? {
            return Ok(None);
        }
        self.current(collection, key)
    }

    pub fn require(&self, collection: &str, key: &str) -> Result<Vec<u8>> {
        self.get(collection, key)?
            .with_context(|| format!("Missing {collection} record {key}"))
    }

    pub fn insert(&self, collection: &str, key: &str, bytes: &[u8]) -> Result<()> {
        ensure!(
            self.writing(),
            "Read-only command tried to write {collection} {key}"
        );
        if let Some(existing) = self.get(collection, key)? {
            crate::refusal::refuse_unless!(
                existing == bytes,
                "immutable-conflict",
                serde_json::json!({"collection": collection, "key": key}),
                "Immutable {collection} record {key} has different contents"
            );
        } else {
            self.db.execute(
                "INSERT INTO records VALUES (?1,?2,?3)",
                params![collection, key, bytes],
            )?;
            self.pending
                .borrow_mut()
                .insert((collection.into(), key.into()), digest(bytes));
        }
        Ok(())
    }

    /// Advance a candidate's review head to a newly appended event.
    pub fn set_head(&self, candidate: &str, id: &str) -> Result<()> {
        ensure!(
            self.writing(),
            "Read-only command tried to move review head {candidate}"
        );
        let sql = if self.current("heads", candidate)?.is_some() {
            "UPDATE records SET value=?2 WHERE collection='heads' AND key=?1"
        } else {
            "INSERT INTO records VALUES ('heads',?1,?2)"
        };
        self.db.execute(sql, params![candidate, id.as_bytes()])?;
        self.pending
            .borrow_mut()
            .insert(("heads".into(), candidate.into()), digest(id.as_bytes()));
        Ok(())
    }

    /// Each key in a collection, optionally under a hex prefix, with the
    /// transaction that first wrote it, kept to what reads may see: records
    /// at or before the horizon and, without one, logged records and those
    /// this transaction wrote. Before the ledger keeps a log, every record.
    fn listed(&self, collection: &str, prefix: Option<&str>) -> Result<Vec<(String, Option<i64>)>> {
        self.listed_where(collection, prefix, None)
    }

    /// `listed`, optionally kept to records whose indexed column equals a value.
    fn listed_where(
        &self,
        collection: &str,
        prefix: Option<&str>,
        matching: Option<(&str, &str)>,
    ) -> Result<Vec<(String, Option<i64>)>> {
        let (column, value) = matching.unwrap_or(("NULL", ""));
        let mut q = self.db.prepare(&format!(
            "SELECT key, (SELECT MIN(tx) FROM writes w WHERE w.collection=r.collection
            AND w.key=r.key) FROM records r WHERE collection=?1
            AND (?2 IS NULL OR (key >= ?2 AND key < ?2 || 'g'))
            AND (?3 IS NULL OR {column}=?3) ORDER BY key"
        ))?;
        let value = matching.map(|_| value);
        let rows: Vec<(String, Option<i64>)> = q
            .query_map(params![collection, prefix, value], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let pending = self.pending.borrow();
        let horizon = self.horizon.get();
        let logged = self.logged.get() && !self.auditing.get();
        Ok(rows
            .into_iter()
            .filter(|(key, first)| match (horizon, first) {
                (Some(h), Some(t)) => *t <= h,
                (Some(_), None) => false,
                (None, Some(_)) => true,
                (None, None) => {
                    !logged || pending.contains_key(&(collection.to_owned(), key.clone()))
                }
            })
            .collect())
    }

    /// Keys of the records in a collection whose JSON field `field` equals
    /// `value`, found through its index, under the same visibility as `keys`.
    /// `None` when the field has no index.
    pub fn keys_where(
        &self,
        collection: &str,
        field: &str,
        value: &str,
    ) -> Result<Option<Vec<String>>> {
        let Some((column, _)) = INDEXED.iter().find(|(_, f)| *f == field) else {
            return Ok(None);
        };
        Ok(Some(
            self.listed_where(collection, None, Some((column, value)))?
                .into_iter()
                .map(|(key, _)| key)
                .collect(),
        ))
    }

    pub fn keys(&self, collection: &str) -> Result<Vec<String>> {
        Ok(self
            .listed(collection, None)?
            .into_iter()
            .map(|(key, _)| key)
            .collect())
    }

    /// Keys in a collection in the order transactions first wrote them, then
    /// by key. Records from before the log come first and records the open
    /// transaction wrote, which it has not logged yet, come last.
    pub fn chronological(&self, collection: &str) -> Result<Vec<String>> {
        let mut rows = self.listed(collection, None)?;
        let pending = self.pending.borrow();
        let open = |key: &String| pending.contains_key(&(collection.to_owned(), key.clone()));
        rows.sort_by_key(|(key, first)| (open(key), *first, key.clone()));
        Ok(rows.into_iter().map(|(key, _)| key).collect())
    }

    /// Keys in a collection that start with a lowercase hex `prefix`. Keys
    /// there are lowercase hex, so they sort between the prefix and the
    /// prefix followed by `g`.
    pub fn keys_with_prefix(&self, collection: &str, prefix: &str) -> Result<Vec<String>> {
        Ok(self
            .listed(collection, Some(prefix))?
            .into_iter()
            .map(|(key, _)| key)
            .collect())
    }

    /// The newest transaction's number and hash: `(0, "")` before the first.
    pub fn tip(&self) -> Result<(i64, String)> {
        Ok(self
            .db
            .query_row(
                "SELECT seq, hash FROM tx ORDER BY seq DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or((0, String::new())))
    }

    /// The last transaction of the prefix of the log recorded at or before
    /// a time, or 0: the one before the first recorded later.
    pub fn at_or_before(&self, unix_ms: i64) -> Result<i64> {
        Ok(self.db.query_row(
            "SELECT COALESCE((SELECT MIN(seq) FROM tx WHERE recorded_unix_ms > ?1) - 1,
            (SELECT COALESCE(MAX(seq), 0) FROM tx))",
            [unix_ms],
            |r| r.get(0),
        )?)
    }

    /// The `import` transaction that logged a ledger kept before the log,
    /// if this ledger started that way.
    pub fn imported(&self) -> Result<Option<i64>> {
        Ok(self
            .db
            .query_row(
                "SELECT seq FROM tx WHERE seq = 1 AND action = 'import'",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The catalog in force at transaction `seq`: the one the newest
    /// transaction up to it recorded.
    pub fn catalog_at(&self, seq: i64) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row(
                "SELECT catalog FROM tx WHERE seq <= ?1 AND catalog IS NOT NULL
                ORDER BY seq DESC LIMIT 1",
                [seq],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Every transaction after `after`, in order, with the writes it logged.
    pub fn transactions(&self, after: i64) -> Result<Vec<Logged>> {
        let mut writes = BTreeMap::<i64, Vec<Write>>::new();
        let mut q = self.db.prepare(
            "SELECT tx, collection, key, sha256 FROM writes WHERE tx > ?1
            ORDER BY tx, collection, key",
        )?;
        for row in q.query_map([after], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                Write {
                    collection: r.get(1)?,
                    key: r.get(2)?,
                    sha256: r.get(3)?,
                },
            ))
        })? {
            let (tx, write) = row?;
            writes.entry(tx).or_default().push(write);
        }
        let mut q = self.db.prepare(
            "SELECT seq, prev, hash, recorded_unix_ms, action, channel, catalog, signer,
            public_key, signature FROM tx WHERE seq > ?1 ORDER BY seq",
        )?;
        let rows = q.query_map([after], |r| {
            Ok(Logged {
                body: Transaction {
                    seq: r.get(0)?,
                    prev: r.get(1)?,
                    recorded_unix_ms: r.get(3)?,
                    action: r.get(4)?,
                    channel: r.get(5)?,
                    catalog: r.get(6)?,
                    writes: Vec::new(),
                    signer: r.get(7)?,
                    public_key: r.get(8)?,
                },
                hash: r.get(2)?,
                signature: r.get(9)?,
            })
        })?;
        let mut logged = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        for t in &mut logged {
            t.body.writes = writes.remove(&t.body.seq).unwrap_or_default();
        }
        Ok(logged)
    }

    fn rows(&self) -> Result<Vec<(String, String, Vec<u8>)>> {
        let mut q = self
            .db
            .prepare("SELECT collection, key, value FROM records ORDER BY collection, key")?;
        Ok(
            q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, bytes(r.get_ref(2)?))))?
                .collect::<rusqlite::Result<_>>()?,
        )
    }

    /// Recompute the hash chain and check every stored record against the
    /// digest its newest transaction logged.
    pub fn audit(&self) -> Result<Audit> {
        let log = self.transactions(0)?;
        let mut broken = None;
        let mut prev = String::new();
        for (i, t) in log.iter().enumerate() {
            let seq = t.body.seq;
            let problem = if seq != i as i64 + 1 {
                Some(format!("Transaction {seq} follows transaction {i}"))
            } else if t.body.prev != prev {
                Some(format!(
                    "Transaction {seq} does not name the hash of transaction {i}"
                ))
            } else if digest(&encoded(&t.body)?) != t.hash {
                Some(format!("Transaction {seq} differs from its hash"))
            } else {
                None
            };
            if problem.is_some() {
                broken = problem;
                break;
            }
            prev = t.hash.clone();
        }
        let orphan: Option<i64> = self.db.query_row(
            "SELECT MIN(tx) FROM writes WHERE tx NOT IN (SELECT seq FROM tx)",
            [],
            |r| r.get(0),
        )?;
        if let (None, Some(seq)) = (&broken, orphan) {
            broken = Some(format!(
                "Writes name transaction {seq}, which is not logged"
            ));
        }
        let mut logged = BTreeMap::new();
        for t in &log {
            for w in &t.body.writes {
                logged.insert((w.collection.clone(), w.key.clone()), w.sha256.clone());
            }
        }
        let rows = self.rows()?;
        let mut audit = Audit {
            transactions: log.len() as i64,
            head: log.last().map(|t| t.hash.clone()).unwrap_or_default(),
            records: rows.len(),
            broken,
            unstamped: Vec::new(),
            altered: Vec::new(),
            missing: Vec::new(),
            unsigned: Vec::new(),
            forged: Vec::new(),
        };
        for t in &log {
            match (&t.body.public_key, &t.signature) {
                (Some(key), Some(signature)) => {
                    if !crate::signing::verify(key, &t.hash, signature) {
                        audit.forged.push(t.body.seq);
                    }
                }
                _ => audit.unsigned.push(t.body.seq),
            }
        }
        for (collection, key, value) in rows {
            match logged.remove(&(collection.clone(), key.clone())) {
                None => audit.unstamped.push((collection, key)),
                Some(sha) if sha != digest(&value) => audit.altered.push((collection, key)),
                Some(_) => {}
            }
        }
        audit.missing = logged.into_keys().collect();
        Ok(audit)
    }
}

/// A stored value's bytes; raw SQL can store text where the shop stores blobs.
fn bytes(value: ValueRef) -> Vec<u8> {
    match value {
        ValueRef::Blob(b) | ValueRef::Text(b) => b.to_vec(),
        _ => Vec::new(),
    }
}

/// How a digest mismatch names the record.
fn noun(collection: &str) -> &'static str {
    match collection {
        "editions" | "releases" => "Release",
        "candidates" => "Candidate",
        "events" | "heads" => "Review",
        _ => "Ledger",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn writer() -> Option<Writer> {
        Some(Writer {
            action: "test".into(),
            channel: "cli",
            key: crate::signing::Key::generate("tester"),
        })
    }

    #[test]
    fn raw_sql_cannot_rewrite_or_remove_records() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger::open(dir.path(), writer()).unwrap();
        ledger.insert("editions", "street-v1", b"frozen").unwrap();
        let event = |parent: &str| format!(r#"{{"candidate":"abc","parent":"{parent}"}}"#);
        ledger
            .insert("events", "first", event("").as_bytes())
            .unwrap();
        ledger
            .insert("events", "second", event("first").as_bytes())
            .unwrap();
        ledger
            .insert("events", "stray", event("").as_bytes())
            .unwrap();
        assert!(ledger.set_head("abc", "second").is_err());
        ledger.set_head("abc", "first").unwrap();
        ledger.set_head("abc", "second").unwrap();
        ledger.commit(None).unwrap();

        let raw = Connection::open(dir.path().join("ledger.sqlite")).unwrap();
        for sql in [
            "UPDATE records SET value=x'00' WHERE collection='editions'",
            "UPDATE records SET collection='heads' WHERE collection='editions'",
            "DELETE FROM records WHERE collection='editions'",
            "INSERT OR REPLACE INTO records VALUES ('editions','street-v1',x'00')",
            // A review head cannot be rewound, restarted, renamed or removed.
            "UPDATE records SET value=CAST('first' AS BLOB) WHERE collection='heads'",
            "UPDATE records SET value=CAST('stray' AS BLOB) WHERE collection='heads'",
            "UPDATE records SET key='xyz' WHERE collection='heads'",
            "INSERT OR REPLACE INTO records VALUES ('heads','abc',CAST('first' AS BLOB))",
            "INSERT INTO records VALUES ('heads','xyz',CAST('second' AS BLOB))",
            "DELETE FROM records WHERE collection='heads'",
        ] {
            let err = raw.execute(sql, []).unwrap_err().to_string();
            assert!(err.contains("append-only ledger"), "{sql}: {err}");
        }
        assert!(
            ledger
                .insert("editions", "street-v1", b"rewritten")
                .is_err()
        );
        let reader = Ledger::open(dir.path(), None).unwrap();
        assert_eq!(reader.require("editions", "street-v1").unwrap(), b"frozen");
        assert_eq!(reader.require("heads", "abc").unwrap(), b"second");
    }

    /// Each write transaction becomes one logged transaction naming the hash
    /// before it; reads can be held to an earlier one, and the audit names
    /// raw-SQL inserts, edits and a rewritten log entry.
    #[test]
    fn transactions_form_a_hash_chain() {
        let dir = tempfile::tempdir().unwrap();
        let write = |records: &[(&str, &str)]| {
            let ledger = Ledger::open(dir.path(), writer()).unwrap();
            for (key, value) in records {
                ledger.insert("parts", key, value.as_bytes()).unwrap();
            }
            ledger.commit(Some("catalog-digest")).unwrap();
        };
        write(&[("a@1", "one")]);
        write(&[("b@1", "two"), ("c@1", "three")]);
        write(&[("a@1", "one")]);

        let reader = Ledger::open(dir.path(), None).unwrap();
        let log = reader.transactions(0).unwrap();
        assert_eq!(
            log.len(),
            2,
            "a transaction that writes nothing is not logged"
        );
        assert_eq!(log[1].body.prev, log[0].hash);
        assert_eq!(log[1].body.writes.len(), 2);
        assert_eq!(
            reader.catalog_at(2).unwrap().as_deref(),
            Some("catalog-digest")
        );
        assert!(reader.insert("parts", "d@1", b"four").is_err());
        let audit = reader.audit().unwrap();
        assert!(audit.broken.is_none() && audit.unstamped.is_empty() && audit.altered.is_empty());

        reader.set_horizon(Some(1));
        assert_eq!(reader.keys("parts").unwrap(), ["a@1"]);
        assert!(reader.get("parts", "b@1").unwrap().is_none());
        reader.set_horizon(None);
        drop(reader);

        let raw = Connection::open(dir.path().join("ledger.sqlite")).unwrap();
        for sql in [
            "UPDATE tx SET action='forged'",
            "DELETE FROM tx",
            "INSERT OR REPLACE INTO tx SELECT * FROM tx WHERE seq=1",
            "UPDATE writes SET sha256='00'",
            "DELETE FROM writes",
            "INSERT INTO writes VALUES (1,'parts','z@1','00')",
        ] {
            let err = raw.execute(sql, []).unwrap_err().to_string();
            assert!(err.contains("append-only ledger"), "{sql}: {err}");
        }
        raw.execute_batch(
            "INSERT INTO records VALUES ('parts','ghost@1',x'00');
            DROP TRIGGER records_append_only_update;
            UPDATE records SET value=CAST('uno' AS BLOB) WHERE key='a@1';
            DROP TRIGGER tx_append_only_update;
            UPDATE tx SET action='forged' WHERE seq=2;",
        )
        .unwrap();
        let reader = Ledger::open(dir.path(), None).unwrap();
        let audit = reader.audit().unwrap();
        let named =
            |rows: &[(String, String)]| rows.iter().map(|r| r.1.clone()).collect::<Vec<_>>();
        assert_eq!(named(&audit.unstamped), ["ghost@1"]);
        assert_eq!(named(&audit.altered), ["a@1"]);
        assert_eq!(
            audit.broken.as_deref(),
            Some("Transaction 2 differs from its hash")
        );
        let err = reader.get("parts", "a@1").unwrap_err().to_string();
        assert!(err.contains("differs from its logged digest"), "{err}");
        // A record no transaction logged is neither read nor listed.
        let err = reader.get("parts", "ghost@1").unwrap_err();
        let refusal = err.downcast_ref::<crate::refusal::Refusal>().unwrap();
        assert_eq!(refusal.code, "unlogged-record");
        assert!(
            !reader
                .keys("parts")
                .unwrap()
                .contains(&"ghost@1".to_owned())
        );
        assert!(
            reader
                .keys_with_prefix("parts", "ghost")
                .unwrap()
                .is_empty()
        );
    }

    /// A date names a prefix of the log even where recorded times step back.
    #[test]
    fn a_date_names_a_prefix_of_the_log() {
        let dir = tempfile::tempdir().unwrap();
        for key in ["a@1", "b@1", "c@1"] {
            let ledger = Ledger::open(dir.path(), writer()).unwrap();
            ledger.insert("parts", key, b"x").unwrap();
            ledger.commit(None).unwrap();
        }
        let raw = Connection::open(dir.path().join("ledger.sqlite")).unwrap();
        raw.execute_batch(
            "DROP TRIGGER tx_append_only_update;
            UPDATE tx SET recorded_unix_ms = 1000 WHERE seq = 1;
            UPDATE tx SET recorded_unix_ms = 3000 WHERE seq = 2;
            UPDATE tx SET recorded_unix_ms = 2000 WHERE seq = 3;",
        )
        .unwrap();
        let reader = Ledger::open(dir.path(), None).unwrap();
        assert_eq!(reader.at_or_before(500).unwrap(), 0);
        assert_eq!(reader.at_or_before(2500).unwrap(), 1);
        assert_eq!(reader.at_or_before(3000).unwrap(), 3);
    }

    /// A ledger written before the log existed stays readable, and its next
    /// write logs every record it held as one `import` transaction first.
    #[test]
    fn a_ledger_from_before_the_log_is_imported() {
        let dir = tempfile::tempdir().unwrap();
        let raw = Connection::open(dir.path().join("ledger.sqlite")).unwrap();
        raw.execute_batch(
            "CREATE TABLE records (collection TEXT NOT NULL, key TEXT NOT NULL,
            value BLOB NOT NULL, PRIMARY KEY (collection, key)) WITHOUT ROWID;
            INSERT INTO records VALUES ('parts','a@1',CAST('one' AS BLOB)),
            ('editions','street-v1',CAST('frozen' AS BLOB));",
        )
        .unwrap();
        drop(raw);

        let reader = Ledger::open(dir.path(), None).unwrap();
        assert_eq!(reader.require("parts", "a@1").unwrap(), b"one");
        let audit = reader.audit().unwrap();
        assert_eq!((audit.transactions, audit.unstamped.len()), (0, 2));
        drop(reader);

        let ledger = Ledger::open(dir.path(), writer()).unwrap();
        ledger.insert("parts", "b@1", b"two").unwrap();
        ledger.commit(None).unwrap();
        let log = ledger.transactions(0).unwrap();
        let shape: Vec<_> = log
            .iter()
            .map(|t| (t.body.action.as_str(), t.body.writes.len()))
            .collect();
        assert_eq!(shape, [("import", 2), ("test", 1)]);
        let audit = ledger.audit().unwrap();
        assert!(audit.broken.is_none() && audit.unstamped.is_empty() && audit.altered.is_empty());
        ledger.set_horizon(Some(1));
        assert_eq!(ledger.keys("parts").unwrap(), ["a@1"]);
    }
}
