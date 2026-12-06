//! Review events, review heads and release records as Rust types.
//!
//! The ledger stores each record as pretty-printed JSON with sorted keys.
//! Readers parse a record into its type once, where the ledger hands it
//! over, and a malformed record fails with `malformed-record` naming its
//! collection and key. Writing a typed record back through [`bytes`] gives
//! the stored bytes, so its digest is unchanged.
use super::*;
use botty_release::support::Status;

/// A record's bytes as the ledger stores them: pretty JSON with sorted keys.
pub(super) fn bytes<T: Serialize>(record: &T) -> Result<Vec<u8>> {
    encoded(&serde_json::to_value(record)?)
}

/// Parse one stored record, or refuse naming the record and the key at fault.
pub(super) fn parse<T: serde::de::DeserializeOwned>(
    collection: &str,
    key: &str,
    bytes: &[u8],
) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|e| {
        refusal(
            "malformed-record",
            format!("Malformed {collection} record {key}: {e}"),
            json!({"collection": collection, "key": key, "detail": e.to_string()}),
        )
    })
}

/// A review head: the id of the newest event on a candidate's chain.
pub(super) fn head(candidate: &str, bytes: &[u8]) -> Result<String> {
    let id = String::from_utf8(bytes.to_vec()).ok();
    match id {
        Some(id) if id.is_empty() || identifier(&id).is_ok() => Ok(id),
        _ => Err(refusal(
            "malformed-record",
            format!("Malformed heads record {candidate}: expected an event id"),
            json!({"collection": "heads", "key": candidate, "detail": "expected an event id"}),
        )),
    }
}

/// Read every review event, head and release record as its type and write
/// it back, reporting each one that fails to parse or whose bytes change.
/// Returns how many round-trip.
pub(super) fn check_all(db: &Ledger, problems: &mut Vec<String>) -> Result<usize> {
    let mut typed = 0;
    for collection in ["events", "heads", "editions", "releases"] {
        for key in db.keys(collection)? {
            // A record that differs from its logged digest is reported by
            // the audit already.
            let Ok(Some(stored)) = db.current(collection, &key) else {
                continue;
            };
            let written = match collection {
                "events" => parse::<Event>(collection, &key, &stored).and_then(|e| bytes(&e)),
                "heads" => head(&key, &stored).map(String::into_bytes),
                _ => parse::<Release>(collection, &key, &stored).and_then(|r| bytes(&r)),
            };
            match written {
                Ok(bytes) if bytes == stored => typed += 1,
                Ok(_) => problems.push(format!(
                    "Record {collection} {key} does not write back to its stored bytes"
                )),
                Err(e) => problems.push(e.to_string()),
            }
        }
    }
    Ok(typed)
}

/// One record on a candidate's review chain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Event {
    /// The candidate entered review.
    Proposal(Proposal),
    /// An inspection result.
    Observation(Box<Observation>),
    /// A decision on one requirement.
    Ruling(Ruling),
    /// The retraction of an observation or ruling.
    Withdrawal(Withdrawal),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Proposal {
    pub candidate: String,
    pub parent: String,
    pub recorded_unix_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Attachment {
    pub file: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Observation {
    pub candidate: String,
    pub parent: String,
    pub recorded_unix_ms: u64,
    pub scope: String,
    pub observer: String,
    pub depends_on: Vec<String>,
    pub method: String,
    pub engine: Option<String>,
    pub camera: Option<String>,
    pub lighting: Option<String>,
    pub note: String,
    pub attachment: Option<Attachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Revision of the requirement the method exercises.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requirement: Option<String>,
    /// The observation this one interprets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_observation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit_report: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_event: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Ruling {
    pub candidate: String,
    pub parent: String,
    pub recorded_unix_ms: u64,
    pub scope: String,
    pub author: String,
    pub verdict: Verdict,
    pub note: String,
    pub support: Vec<String>,
    pub supersedes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Withdrawal {
    pub candidate: String,
    pub parent: String,
    pub recorded_unix_ms: u64,
    pub withdraws: String,
    pub author: String,
    pub reason: String,
}

impl Event {
    /// The record's `type`.
    pub fn kind(&self) -> &'static str {
        match self {
            Event::Proposal(_) => "proposal",
            Event::Observation(_) => "observation",
            Event::Ruling(_) => "ruling",
            Event::Withdrawal(_) => "withdrawal",
        }
    }
    pub fn candidate(&self) -> &str {
        match self {
            Event::Proposal(e) => &e.candidate,
            Event::Observation(e) => &e.candidate,
            Event::Ruling(e) => &e.candidate,
            Event::Withdrawal(e) => &e.candidate,
        }
    }
    /// The previous event on the chain, empty for the first.
    pub fn parent(&self) -> &str {
        match self {
            Event::Proposal(e) => &e.parent,
            Event::Observation(e) => &e.parent,
            Event::Ruling(e) => &e.parent,
            Event::Withdrawal(e) => &e.parent,
        }
    }
    pub fn label(&self) -> Option<&str> {
        match self {
            Event::Observation(e) => e.label.as_deref(),
            Event::Ruling(e) => e.label.as_deref(),
            _ => None,
        }
    }
    /// The requirement an observation or ruling answers.
    pub fn scope(&self) -> Option<&str> {
        match self {
            Event::Observation(e) => Some(&e.scope),
            Event::Ruling(e) => Some(&e.scope),
            _ => None,
        }
    }
    /// Who recorded it: an observation's observer, a ruling's or
    /// withdrawal's author.
    pub fn by(&self) -> Option<&str> {
        match self {
            Event::Observation(e) => Some(&e.observer),
            Event::Ruling(e) => Some(&e.author),
            Event::Withdrawal(e) => Some(&e.author),
            Event::Proposal(_) => None,
        }
    }
    /// The record this one retires: the one a withdrawal names or a ruling
    /// supersedes.
    pub fn retracts(&self) -> Option<&str> {
        match self {
            Event::Ruling(e) => e.supersedes.as_deref(),
            Event::Withdrawal(e) => Some(&e.withdraws),
            _ => None,
        }
    }
    /// The observation this one was interpreted from.
    pub fn source(&self) -> Option<&str> {
        self.observation()
            .and_then(|o| o.source_observation.as_deref())
    }
    pub fn observation(&self) -> Option<&Observation> {
        match self {
            Event::Observation(o) => Some(o.as_ref()),
            _ => None,
        }
    }
    pub fn ruling(&self) -> Option<&Ruling> {
        match self {
            Event::Ruling(r) => Some(r),
            _ => None,
        }
    }
    pub fn note(&self) -> Option<&str> {
        match self {
            Event::Observation(e) => Some(&e.note),
            Event::Ruling(e) => Some(&e.note),
            Event::Withdrawal(e) => Some(&e.reason),
            Event::Proposal(_) => None,
        }
    }
    pub fn json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// Where a standing decision is, as history, release records and `verify`
/// write it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Standing {
    Accept,
    Reject,
    NeedsReview,
}

impl From<Status> for Standing {
    fn from(s: Status) -> Self {
        match s {
            Status::Accept => Standing::Accept,
            Status::Reject => Standing::Reject,
            Status::NeedsReview => Standing::NeedsReview,
        }
    }
}

impl From<Standing> for Status {
    fn from(s: Standing) -> Self {
        match s {
            Standing::Accept => Status::Accept,
            Standing::Reject => Status::Reject,
            Standing::NeedsReview => Status::NeedsReview,
        }
    }
}

impl Standing {
    pub fn name(self) -> &'static str {
        quality::status_name(self.into())
    }
}

/// One standing decision: its id, requirement and status.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Disposition {
    pub id: String,
    pub scope: String,
    pub status: Standing,
}

/// What `publish` froze for an edition.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Release {
    pub edition: String,
    pub candidate: String,
    /// The candidate record as released.
    pub bom: Value,
    pub glb: String,
    pub sha256: String,
    pub policy: ReleasePolicy,
    pub published_unix_ms: u64,
    /// The candidate's review chain at release, oldest first.
    pub review_order: Vec<String>,
    /// Each decision standing at release.
    pub dispositions: Vec<Disposition>,
    /// The transaction before publication and its hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ledger_seq: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ledger_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orders: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concessions: Option<Vec<Value>>,
    /// Digest of the record without this field, kept in `releases`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt_id: Option<String>,
}

impl Release {
    /// The record's bytes in `releases`, the ones its receipt id digests.
    pub fn receipt_bytes(&self) -> Result<Vec<u8>> {
        let mut value = serde_json::to_value(self)?;
        value
            .as_object_mut()
            .context("Invalid release")?
            .remove("receipt_id");
        encoded(&value)
    }
    /// The status the record stores for a decision, if it stores one.
    pub fn status_of(&self, decision: &str) -> Option<Standing> {
        self.dispositions
            .iter()
            .find(|d| d.id == decision)
            .map(|d| d.status)
    }
    pub fn waivers(&self) -> &[Value] {
        self.concessions.as_deref().unwrap_or(&[])
    }
    pub fn json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// A candidate's review as the service reads it: the BOM, the chain in
/// append order, its records, each standing decision and the decisions that
/// block release.
#[derive(Debug, Serialize)]
pub(super) struct History {
    pub candidate: String,
    pub bom: Value,
    pub order: Vec<String>,
    pub records: Map<Event>,
    pub current: Vec<Disposition>,
    pub blockers: Vec<String>,
}

impl History {
    /// The requirement a record answers, if the record is on this chain.
    pub fn scope(&self, id: &str) -> Option<&str> {
        self.records.get(id).and_then(Event::scope)
    }
    pub fn json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    /// A typed 39e-23 becomes a candidate, the release freezes the candidate
    /// as read, and verify compares the two as values.
    #[test]
    fn a_typed_float_survives_candidate_and_release() {
        let typed: serde_json::Value =
            serde_json::from_str(r#"{"x": 39e-23, "y": 0.19499999999999995}"#).unwrap();
        let candidate: serde_json::Value =
            serde_json::from_slice(&crate::encoded(&typed).unwrap()).unwrap();
        let bom: serde_json::Value =
            serde_json::from_slice(&crate::encoded(&candidate).unwrap()).unwrap();
        assert_eq!(candidate, typed);
        assert_eq!(bom, candidate);
    }
}
