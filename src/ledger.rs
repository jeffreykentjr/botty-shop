//! The transaction is the visibility boundary for every shop operation.
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use std::{path::Path, time::Duration};
pub struct Ledger(Connection);

impl Ledger {
    pub fn open(dir: &Path, writing: bool) -> Result<Self> {
        let path = dir.join("ledger.sqlite");
        let db = if writing || path.exists() {
            if writing {
                std::fs::create_dir_all(dir)?;
            }
            Connection::open(path)?
        } else {
            Connection::open_in_memory()?
        };
        db.busy_timeout(Duration::from_secs(30))?;
        // Every collection is write-once except the per-candidate review heads,
        // and a head may only advance to an event whose parent is the previous
        // head. The triggers refuse other edits, replacements and deletions at
        // write time from any SQL client that leaves the schema intact; readers
        // check each content-addressed record against its digest, which catches
        // edits made after dropping the triggers.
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
        db.execute_batch(if writing { "BEGIN IMMEDIATE" } else { "BEGIN" })?;
        Ok(Self(db))
    }
    pub fn commit(&self) -> Result<()> {
        Ok(self.0.execute_batch("COMMIT")?)
    }
    pub fn get(&self, collection: &str, key: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .0
            .query_row(
                "SELECT value FROM records WHERE collection=?1 AND key=?2",
                params![collection, key],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn require(&self, collection: &str, key: &str) -> Result<Vec<u8>> {
        self.get(collection, key)?
            .with_context(|| format!("Missing {collection} record {key}"))
    }
    pub fn insert(&self, collection: &str, key: &str, bytes: &[u8]) -> Result<()> {
        if let Some(existing) = self.get(collection, key)? {
            ensure!(
                existing == bytes,
                "Immutable {collection} record {key} has different contents"
            );
        } else {
            self.0.execute(
                "INSERT INTO records VALUES (?1,?2,?3)",
                params![collection, key, bytes],
            )?;
        }
        Ok(())
    }
    /// Advance a candidate's review head to a newly appended event.
    pub fn set_head(&self, candidate: &str, id: &str) -> Result<()> {
        let sql = if self.get("heads", candidate)?.is_some() {
            "UPDATE records SET value=?2 WHERE collection='heads' AND key=?1"
        } else {
            "INSERT INTO records VALUES ('heads',?1,?2)"
        };
        self.0.execute(sql, params![candidate, id.as_bytes()])?;
        Ok(())
    }
    pub fn keys(&self, collection: &str) -> Result<Vec<String>> {
        let mut q = self
            .0
            .prepare("SELECT key FROM records WHERE collection=?1 ORDER BY key")?;
        Ok(q.query_map([collection], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_sql_cannot_rewrite_or_remove_records() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger::open(dir.path(), true).unwrap();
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
        ledger.commit().unwrap();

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
        let reader = Ledger::open(dir.path(), false).unwrap();
        assert_eq!(reader.require("editions", "street-v1").unwrap(), b"frozen");
        assert_eq!(reader.require("heads", "abc").unwrap(), b"second");
    }
}
