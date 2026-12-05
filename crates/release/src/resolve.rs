//! Resolve ledger ids to chain positions before the verified functions run.
//!
//! The ledger names records by content digest, and the functions in
//! [`crate::support`] take positions. The service maps every reference
//! through [`chain`], [`position`] and [`citation`]. Ids in a chain are
//! distinct: they are digests, and the service refuses a chain that repeats
//! one. Verus does not see this file; the Kani harnesses below check it
//! against the id-based rule over every chain of up to five records.
use crate::support::Record;

/// A ledger record with its references still given as ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<K> {
    /// The record's own id.
    pub id: K,
    /// The record a withdrawal names or a decision supersedes.
    pub retracts: Option<K>,
    /// The observation this record was interpreted from.
    pub source: Option<K>,
}

/// Position of the record with id `id`, if the chain has one.
pub fn position<K: PartialEq>(entries: &[Entry<K>], id: &K) -> Option<usize> {
    entries.iter().position(|e| e.id == *id)
}

/// The chain with each reference resolved to the position of the record it
/// names. A reference to an id outside the chain resolves to `None`.
pub fn chain<K: PartialEq>(entries: &[Entry<K>]) -> Vec<Record> {
    entries
        .iter()
        .map(|e| Record {
            retracts: e.retracts.as_ref().and_then(|r| position(entries, r)),
            source: e.source.as_ref().and_then(|s| position(entries, s)),
        })
        .collect()
}

/// The position a citation of `id` takes: the record's position, or one past
/// the end of the chain when no record has that id. A position outside the
/// chain is never live.
pub fn citation<K: PartialEq>(entries: &[Entry<K>], id: &K) -> usize {
    position(entries, id).unwrap_or(entries.len())
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::support::{Citation, Decision, Status, Verdict, is_live, status_of, withdrawn};

    const N: usize = 5;

    /// Ids 10, 11, … in append order. Each reference may name any record in
    /// the chain, a later one included, or an id outside it.
    fn any_chain() -> [Entry<u8>; N] {
        let mut chain = [Entry {
            id: 0,
            retracts: None,
            source: None,
        }; N];
        for (i, entry) in chain.iter_mut().enumerate() {
            *entry = Entry {
                id: 10 + i as u8,
                retracts: kani::any(),
                source: kani::any(),
            };
        }
        chain
    }

    /// The rule stated over ids and iterated to its least fixpoint: a record
    /// is withdrawn when the hypothetical root names it, when some record
    /// retracts its id, or when its source names an earlier withdrawn record.
    fn reference(chain: &[Entry<u8>; N], root: Option<u8>) -> [bool; N] {
        let mut dead = [false; N];
        let mut changed = true;
        while changed {
            changed = false;
            for i in 0..N {
                let mut now = root == Some(chain[i].id);
                for j in 0..N {
                    now |= chain[j].retracts == Some(chain[i].id);
                    now |= j < i && dead[j] && chain[i].source == Some(chain[j].id);
                }
                if now && !dead[i] {
                    dead[i] = true;
                    changed = true;
                }
            }
        }
        dead
    }

    /// Some record with id `id` is live.
    fn live_id(chain: &[Entry<u8>; N], dead: &[bool; N], id: u8) -> bool {
        (0..N).any(|i| chain[i].id == id && !dead[i])
    }

    /// Resolving ids and running the verified closure withdraws exactly the
    /// records the id-based rule does, with or without a hypothetical
    /// withdrawal, and a citation is live exactly when it names a live record.
    #[kani::proof]
    #[kani::unwind(7)]
    fn resolution_preserves_withdrawal() {
        let entries = any_chain();
        let root: Option<u8> = kani::any();
        let expected = reference(&entries, root);
        let resolved = root.and_then(|r| position(&entries, &r));
        let dead = withdrawn(&chain(&entries), resolved);
        assert!(dead[..] == expected[..]);
        let cited: u8 = kani::any();
        assert!(is_live(&dead, citation(&entries, &cited)) == live_id(&entries, &expected, cited));
    }

    /// A decision resolved through the adapter gets the status the id-based
    /// rule gives it: withdrawn or superseded, needs-review once every cited
    /// id is gone, otherwise its verdict.
    #[kani::proof]
    #[kani::unwind(7)]
    fn resolution_preserves_standing() {
        let entries = any_chain();
        let expected = reference(&entries, None);
        let dead = withdrawn(&chain(&entries), None);
        let own: u8 = kani::any();
        kani::assume((own as usize) < N);
        let cites: [u8; 2] = kani::any();
        let count: usize = kani::any();
        kani::assume(count <= 2);
        let accept: bool = kani::any();
        let id = entries[own as usize].id;
        let decision = Decision {
            record: position(&entries, &id).unwrap_or(N),
            scope: 0,
            verdict: if accept {
                Verdict::Accept
            } else {
                Verdict::Reject
            },
            cited: cites[..count]
                .iter()
                .map(|c| Citation {
                    record: citation(&entries, c),
                    applicable: true,
                })
                .collect(),
            waived: false,
        };
        let supported = count == 0
            || cites[..count]
                .iter()
                .any(|c| live_id(&entries, &expected, *c));
        let want = if !live_id(&entries, &expected, id) {
            None
        } else if !supported {
            Some(Status::NeedsReview)
        } else if accept {
            Some(Status::Accept)
        } else {
            Some(Status::Reject)
        };
        assert!(status_of(&dead, &decision) == want);
    }
}
