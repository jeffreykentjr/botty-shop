//! Resolve ledger ids to chain positions before the verified functions run.
//!
//! The ledger names records by content digest, and the functions in
//! [`crate::support`] take positions. Verus proves that resolving ids with
//! [`chain`], [`position`] and [`citation`] and then running the proved
//! closure gives the withdrawal rule stated over ids, for every chain whose
//! ids are distinct. Ids are digests, and the service refuses a chain that
//! repeats one.
use crate::support::Record;
#[cfg(verus_only)]
use crate::support::{dead, live, retracted_before};
use vstd::prelude::*;

verus! {

/// A ledger record with its references still given as ids.
#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    /// The record's own id.
    pub id: &'a str,
    /// The record a withdrawal names or a decision supersedes.
    pub retracts: Option<&'a str>,
    /// The observation this record was interpreted from.
    pub source: Option<&'a str>,
}

/// Reference `r` names record `i`.
pub open spec fn names(entries: Seq<Entry>, r: Option<&str>, i: int) -> bool {
    match r {
        Some(id) => 0 <= i < entries.len() && entries[i].id@ == id@,
        None => false,
    }
}

/// `p` is where reference `r` resolves: the first record it names, or
/// `None` when it names none.
pub open spec fn resolves(entries: Seq<Entry>, r: Option<&str>, p: Option<usize>) -> bool {
    match p {
        Some(i) => names(entries, r, i as int) && forall|j: int|
            0 <= j < i ==> !#[trigger] names(entries, r, j),
        None => forall|j: int| 0 <= j < entries.len() ==> !#[trigger] names(entries, r, j),
    }
}

/// No two records in the chain share an id.
pub open spec fn distinct(entries: Seq<Entry>) -> bool {
    forall|i: int, j: int|
        #![trigger entries[i], entries[j]]
        0 <= i < entries.len() && 0 <= j < entries.len() && i != j ==> entries[i].id@
            != entries[j].id@
}

/// The withdrawal rule stated over ids: record `i` is withdrawn when the
/// hypothetical withdrawal `root` names it, when some record retracts it, or
/// when its source names an earlier record that is withdrawn.
pub open spec fn dead_by_id(entries: Seq<Entry>, root: Option<&str>, i: int) -> bool
    decreases i,
{
    if 0 <= i < entries.len() {
        ||| names(entries, root, i)
        ||| exists|k: int| 0 <= k < entries.len() && #[trigger] names(entries, entries[k].retracts, i)
        ||| exists|j: int|
            0 <= j < i && #[trigger] names(entries, entries[i].source, j) && dead_by_id(
                entries,
                root,
                j,
            )
    } else {
        false
    }
}

/// Position of the first record with id `id`, if the chain has one.
pub fn position(entries: &[Entry], id: &str) -> (r: Option<usize>)
    ensures
        resolves(entries@, Some(id), r),
{
    let mut i: usize = 0;
    while i < entries.len()
        invariant
            i <= entries@.len(),
            forall|j: int| 0 <= j < i ==> !#[trigger] names(entries@, Some(id), j),
        decreases entries.len() - i,
    {
        if entries[i].id == id {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Where reference `r` resolves.
pub fn resolve(entries: &[Entry], r: Option<&str>) -> (p: Option<usize>)
    ensures
        resolves(entries@, r, p),
{
    match r {
        Some(id) => position(entries, id),
        None => None,
    }
}

/// The chain with each reference resolved to the position of the record it
/// names. A reference to an id outside the chain resolves to `None`.
pub fn chain(entries: &[Entry]) -> (out: Vec<Record>)
    ensures
        out@.len() == entries@.len(),
        forall|k: int|
            0 <= k < entries@.len() ==> resolves(entries@, entries@[k].retracts, (#[trigger] out@[k]).retracts)
                && resolves(entries@, entries@[k].source, out@[k].source),
{
    let mut out: Vec<Record> = Vec::new();
    let mut i: usize = 0;
    while i < entries.len()
        invariant
            i <= entries@.len(),
            out@.len() == i,
            forall|k: int|
                0 <= k < i ==> resolves(entries@, entries@[k].retracts, (#[trigger] out@[k]).retracts)
                    && resolves(entries@, entries@[k].source, out@[k].source),
        decreases entries.len() - i,
    {
        let e = entries[i];
        out.push(Record { retracts: resolve(entries, e.retracts), source: resolve(entries, e.source) });
        i += 1;
    }
    out
}

/// The position a citation of `id` takes: the record's position, or one past
/// the end of the chain when no record has that id. A position outside the
/// chain is never live.
pub fn citation(entries: &[Entry], id: &str) -> (p: usize)
    ensures
        p <= entries@.len(),
        resolves(entries@, Some(id), if p < entries@.len() { Some(p) } else { None }),
{
    match position(entries, id) {
        Some(p) => p,
        None => entries.len(),
    }
}

/// With distinct ids, a resolved position is exactly the record the
/// reference names.
proof fn resolved_is_named(entries: Seq<Entry>, r: Option<&str>, p: Option<usize>, i: int)
    requires
        distinct(entries),
        resolves(entries, r, p),
        0 <= i < entries.len() <= usize::MAX,
    ensures
        (p == Some(i as usize)) == names(entries, r, i),
{
    if let Some(q) = p {
        if names(entries, r, i) && q as int != i {
            assert(entries[q as int].id@ == entries[i].id@);
        }
    }
}

/// With distinct ids, resolving references and applying the proved closure
/// withdraws record `i` exactly when the id-based rule does.
proof fn resolution_preserves_withdrawal(
    entries: Seq<Entry>,
    out: Seq<Record>,
    root: Option<&str>,
    root_pos: Option<usize>,
    i: int,
)
    requires
        distinct(entries),
        out.len() == entries.len(),
        forall|k: int|
            0 <= k < entries.len() ==> resolves(entries, entries[k].retracts, (#[trigger] out[k]).retracts)
                && resolves(entries, entries[k].source, out[k].source),
        resolves(entries, root, root_pos),
        0 <= i < entries.len() <= usize::MAX,
    ensures
        dead(out, root_pos, i) == dead_by_id(entries, root, i),
    decreases i,
{
    resolved_is_named(entries, root, root_pos, i);
    let n = entries.len() as int;
    if retracted_before(out, n, i) {
        let k = choose|k: int| 0 <= k < n && #[trigger] out[k].retracts == Some(i as usize);
        assert(resolves(entries, entries[k].retracts, out[k].retracts));
        resolved_is_named(entries, entries[k].retracts, out[k].retracts, i);
        assert(names(entries, entries[k].retracts, i));
    }
    if exists|k: int| 0 <= k < n && #[trigger] names(entries, entries[k].retracts, i) {
        let k = choose|k: int| 0 <= k < n && #[trigger] names(entries, entries[k].retracts, i);
        assert(resolves(entries, entries[k].retracts, out[k].retracts));
        resolved_is_named(entries, entries[k].retracts, out[k].retracts, i);
        assert(out[k].retracts == Some(i as usize));
    }
    assert(resolves(entries, entries[i].source, out[i].source));
    match out[i].source {
        Some(s) => {
            if (s as int) < i {
                resolution_preserves_withdrawal(entries, out, root, root_pos, s as int);
            }
            if exists|j: int|
                0 <= j < i && #[trigger] names(entries, entries[i].source, j) && dead_by_id(
                    entries,
                    root,
                    j,
                ) {
                let j = choose|j: int|
                    0 <= j < i && #[trigger] names(entries, entries[i].source, j) && dead_by_id(
                        entries,
                        root,
                        j,
                    );
                resolved_is_named(entries, entries[i].source, out[i].source, j);
            }
        },
        None => {
            assert forall|j: int| 0 <= j < i implies !#[trigger] names(
                entries,
                entries[i].source,
                j,
            ) by {}
        },
    }
}

/// Which records are withdrawn, from ids: the chain resolved and the proved
/// closure applied, after a hypothetical withdrawal of `root` if given. For a
/// chain with distinct ids this is exactly the id-based rule.
pub fn withdrawn_by_id(entries: &[Entry], root: Option<&str>) -> (out: Vec<bool>)
    ensures
        out@.len() == entries@.len(),
        distinct(entries@) ==> forall|i: int|
            0 <= i < entries@.len() ==> #[trigger] out@[i] == dead_by_id(entries@, root, i),
{
    let records = chain(entries);
    let root_pos = resolve(entries, root);
    let out = crate::support::withdrawn(&records, root_pos);
    // Tells the proof below that the chain's length fits a usize.
    let _len = entries.len();
    proof {
        if distinct(entries@) {
            assert forall|i: int| 0 <= i < entries@.len() implies #[trigger] out@[i] == dead_by_id(
                entries@,
                root,
                i,
            ) by {
                resolution_preserves_withdrawal(entries@, records@, root, root_pos, i);
            }
        }
    }
    out
}

/// A citation of `id` is live exactly when some record with that id is live.
pub fn cited_live(entries: &[Entry], dead: &[bool], id: &str) -> (b: bool)
    requires
        dead@.len() == entries@.len(),
    ensures
        distinct(entries@) ==> (b == exists|i: int|
            #[trigger] names(entries@, Some(id), i) && live(dead@, i)),
{
    let p = citation(entries, id);
    let b = crate::support::is_live(dead, p);
    // Tells the proof below that the chain's length fits a usize.
    let _len = entries.len();
    proof {
        if distinct(entries@) && !b {
            assert forall|i: int| #[trigger] names(entries@, Some(id), i) implies !live(dead@, i) by {
                if p < entries@.len() {
                    resolved_is_named(entries@, Some(id), Some(p), i);
                }
            }
        }
        if b {
            assert(names(entries@, Some(id), p as int));
        }
    }
    b
}

} // verus!
