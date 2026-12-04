//! Support and withdrawal over an append-only review chain, proved for every
//! chain length. `src/policy.rs` implements the same rules and Kani checks the
//! implementation against a fixpoint reference over bounded chains.
//!
//! Run with `sail verify proofs/verus/support.rs`.
use vstd::prelude::*;

verus! {

/// One review record: its id, the record it retracts (a withdrawal or a
/// superseding decision) and the observation it was interpreted from.
pub struct Event {
    pub id: nat,
    pub retracts: Option<nat>,
    pub source: Option<nat>,
}

pub open spec fn present(chain: Seq<Event>, x: nat) -> bool {
    exists|i: int| 0 <= i < chain.len() && #[trigger] chain[i].id == x
}

pub open spec fn retracted(chain: Seq<Event>) -> ISet<nat> {
    ISet::new(|x: nat| exists|i: int| 0 <= i < chain.len() && #[trigger] chain[i].retracts == Some(x))
}

/// Records interpreted from something already in `dead`.
pub open spec fn derived_from(chain: Seq<Event>, dead: ISet<nat>) -> ISet<nat> {
    ISet::new(|x: nat| exists|i: int|
        0 <= i < chain.len() && #[trigger] chain[i].id == x && chain[i].source.is_some()
            && dead.contains(chain[i].source.unwrap()))
}

/// Withdrawn records after `k` rounds of following sources.
pub open spec fn dead_at(chain: Seq<Event>, k: nat) -> ISet<nat>
    decreases k,
{
    if k == 0 {
        retracted(chain)
    } else {
        let d = dead_at(chain, (k - 1) as nat);
        d.union(derived_from(chain, d))
    }
}

/// Every withdrawn record: retracted directly or derived from one that is.
/// A chain of n records needs at most n rounds.
pub open spec fn dead(chain: Seq<Event>) -> ISet<nat> {
    dead_at(chain, chain.len())
}

pub open spec fn live(chain: Seq<Event>, x: nat) -> bool {
    present(chain, x) && !dead(chain).contains(x)
}

/// A decision stands while it cites nothing or any one cited observation is live.
pub open spec fn supported(chain: Seq<Event>, cited: ISet<nat>) -> bool {
    (forall|c: nat| !cited.contains(c)) || exists|c: nat| cited.contains(c) && #[trigger] live(chain, c)
}

/// What a release freezes: the length of the review chain it saw and the
/// cited observations that were live then.
pub struct Release {
    pub order_len: nat,
    pub live_support: ISet<nat>,
}

pub open spec fn freeze(chain: Seq<Event>, cited: ISet<nat>) -> Release {
    Release {
        order_len: chain.len(),
        live_support: cited.filter(|c: nat| live(chain, c)),
    }
}

proof fn lemma_rounds_grow(chain: Seq<Event>, j: nat, k: nat)
    requires
        j <= k,
    ensures
        dead_at(chain, j).subset_of(dead_at(chain, k)),
    decreases k - j,
{
    if j < k {
        lemma_rounds_grow(chain, j, (k - 1) as nat);
    }
}

proof fn lemma_extend_round(s: Seq<Event>, t: Seq<Event>, k: nat)
    ensures
        dead_at(s, k).subset_of(dead_at(s + t, k)),
    decreases k,
{
    let st = s + t;
    if k == 0 {
        assert forall|x: nat| retracted(s).contains(x) implies retracted(st).contains(x) by {
            let i = choose|i: int| 0 <= i < s.len() && #[trigger] s[i].retracts == Some(x);
            assert(st[i] == s[i]);
        }
    } else {
        let k1 = (k - 1) as nat;
        lemma_extend_round(s, t, k1);
        let ds = dead_at(s, k1);
        let dst = dead_at(st, k1);
        assert forall|x: nat| derived_from(s, ds).contains(x) implies derived_from(st, dst).contains(x) by {
            let i = choose|i: int|
                0 <= i < s.len() && #[trigger] s[i].id == x && s[i].source.is_some()
                    && ds.contains(s[i].source.unwrap());
            assert(st[i] == s[i]);
        }
    }
}

/// Appending records, withdrawals included, never revives a withdrawn record.
proof fn lemma_append_keeps_dead(s: Seq<Event>, t: Seq<Event>)
    ensures
        dead(s).subset_of(dead(s + t)),
{
    lemma_extend_round(s, t, s.len());
    lemma_rounds_grow(s + t, s.len(), (s + t).len());
}

proof fn lemma_present_extends(s: Seq<Event>, t: Seq<Event>, x: nat)
    requires
        present(s, x),
    ensures
        present(s + t, x),
{
    let i = choose|i: int| 0 <= i < s.len() && #[trigger] s[i].id == x;
    assert((s + t)[i] == s[i]);
}

/// Withdrawal is monotone: whatever is appended later (a withdrawal, a new
/// observation, a superseding decision), a decision whose cited records all
/// existed already is supported afterwards only if it was supported before.
pub proof fn withdrawal_never_restores_support(s: Seq<Event>, t: Seq<Event>, cited: ISet<nat>)
    requires
        forall|c: nat| cited.contains(c) ==> present(s, c),
        supported(s + t, cited),
    ensures
        supported(s, cited),
{
    if !(forall|c: nat| !cited.contains(c)) {
        let c = choose|c: nat| cited.contains(c) && #[trigger] live(s + t, c);
        lemma_append_keeps_dead(s, t);
        assert(live(s, c));
    }
}

/// The record frozen at release is a function of the review prefix it saw, so
/// later appends cannot change it; and the evidence live now is a subset of
/// the evidence recorded at release.
pub proof fn frozen_release_unaffected_by_appends(s: Seq<Event>, t: Seq<Event>, cited: ISet<nat>)
    requires
        forall|c: nat| cited.contains(c) ==> present(s, c),
    ensures
        ({
            let r = freeze(s, cited);
            &&& freeze((s + t).subrange(0, r.order_len as int), cited) == r
            &&& freeze(s + t, cited).live_support.subset_of(r.live_support)
        }),
{
    assert((s + t).subrange(0, s.len() as int) =~= s);
    lemma_append_keeps_dead(s, t);
    let now = freeze(s + t, cited).live_support;
    let then = freeze(s, cited).live_support;
    assert forall|c: nat| now.contains(c) implies then.contains(c) by {
        assert(live(s + t, c));
        assert(live(s, c));
    }
}

fn main() {
}

} // verus!
