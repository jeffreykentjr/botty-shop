//! Verification job: prove the code. This is the release check itself:
//! [`gate`] is what the service's `publish` runs, and Verus proves that every
//! exec function here computes the spec function in its `ensures` clause.
//!
//! Support and the release gate over an append-ordered review chain.
//!
//! Records refer to earlier records by position. A record is withdrawn when
//! some record retracts it (a withdrawal, or a decision that supersedes it)
//! or when the observation it was interpreted from is withdrawn. An
//! inspection decision stands while it cites nothing or while any one of its
//! cited observations is live. The design follows De Lore Is
//! (<https://github.com/jeffreykentjr/deloreis>): withdrawing a record
//! retires everything interpreted from it, and any-one-live support lets a
//! reviewer cite redundant evidence.
//!
//! Every exec function here is proved to compute the spec function it names
//! in its `ensures` clause, for every input. The service calls these
//! functions for `publish`, `coverage`, `why`, `history` and `verify`.
use vstd::prelude::*;

verus! {

/// One review record reduced to what support depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    /// Position of the record this one retires: the record a withdrawal
    /// names, or the decision a new decision supersedes.
    pub retracts: Option<usize>,
    /// Position of the observation this one was interpreted from. Only an
    /// earlier record counts.
    pub source: Option<usize>,
}

/// Some record before position `j` retracts record `i`.
pub open spec fn retracted_before(chain: Seq<Record>, j: int, i: int) -> bool {
    exists|k: int| 0 <= k < j && #[trigger] chain[k].retracts == Some(i as usize)
}

/// Record `i` is withdrawn: it is the hypothetical withdrawal `root`, some
/// record retracts it, or it was interpreted from an earlier record that is
/// withdrawn.
pub open spec fn dead(chain: Seq<Record>, root: Option<usize>, i: int) -> bool
    decreases i,
{
    if 0 <= i < chain.len() {
        ||| root == Some(i as usize)
        ||| retracted_before(chain, chain.len() as int, i)
        ||| match chain[i].source {
            Some(s) => (s as int) < i && dead(chain, root, s as int),
            None => false,
        }
    } else {
        false
    }
}

/// The withdrawn flag of every record in the chain.
pub open spec fn dead_set(chain: Seq<Record>, root: Option<usize>) -> Seq<bool> {
    Seq::new(chain.len(), |i: int| dead(chain, root, i))
}

/// Record `i` exists and is not withdrawn.
pub open spec fn live(dead: Seq<bool>, i: int) -> bool {
    0 <= i < dead.len() && !dead[i]
}

/// Which records are withdrawn, directly or through the observation they were
/// interpreted from, after a hypothetical withdrawal of `root` if one is given.
pub fn withdrawn(chain: &[Record], root: Option<usize>) -> (out: Vec<bool>)
    ensures
        out@ == dead_set(chain@, root),
{
    let n = chain.len();
    let mut hit: Vec<bool> = Vec::new();
    while hit.len() < n
        invariant
            hit@.len() <= n,
            forall|t: int| 0 <= t < hit@.len() ==> !hit@[t],
        decreases n - hit@.len(),
    {
        hit.push(false);
    }
    let mut j: usize = 0;
    while j < n
        invariant
            n == chain@.len(),
            j <= n,
            hit@.len() == n,
            forall|t: int| 0 <= t < n ==> #[trigger] hit@[t] == retracted_before(chain@, j as int, t),
        decreases n - j,
    {
        let ghost old_hit = hit@;
        let target = match chain[j].retracts {
            Some(t) => t,
            None => n,
        };
        if target < n {
            hit.set(target, true);
        }
        proof {
            assert forall|t: int| 0 <= t < n implies hit@[t] == retracted_before(
                chain@,
                j + 1,
                t,
            ) by {
                if chain@[j as int].retracts == Some(t as usize) {
                    assert(retracted_before(chain@, j + 1, t));
                } else {
                    assert(hit@[t] == old_hit[t]);
                    if retracted_before(chain@, j + 1, t) {
                        let k = choose|k: int|
                            0 <= k < j + 1 && #[trigger] chain@[k].retracts == Some(t as usize);
                        assert(k != j);
                        assert(retracted_before(chain@, j as int, t));
                    }
                }
            }
        }
        j += 1;
    }
    let mut out: Vec<bool> = Vec::new();
    let mut i: usize = 0;
    while i < n
        invariant
            n == chain@.len(),
            i <= n,
            hit@.len() == n,
            out@.len() == i,
            forall|t: int| 0 <= t < n ==> #[trigger] hit@[t] == retracted_before(chain@, n as int, t),
            forall|k: int| 0 <= k < i ==> #[trigger] out@[k] == dead(chain@, root, k),
        decreases n - i,
    {
        let hypothetical = match root {
            Some(r) => r == i,
            None => false,
        };
        let inherited = match chain[i].source {
            Some(s) => s < i && out[s],
            None => false,
        };
        out.push(hit[i] || hypothetical || inherited);
        i += 1;
    }
    proof {
        assert(out@ =~= dead_set(chain@, root));
    }
    out
}

/// Records derived from `root`: `root` itself and every observation
/// interpreted from it, directly or transitively.
pub open spec fn derives(chain: Seq<Record>, root: int, i: int) -> bool
    decreases i,
{
    if 0 <= i < chain.len() {
        ||| i == root
        ||| match chain[i].source {
            Some(s) => (s as int) < i && derives(chain, root, s as int),
            None => false,
        }
    } else {
        false
    }
}

/// Which records are derived from `root`.
pub fn derived(chain: &[Record], root: usize) -> (out: Vec<bool>)
    ensures
        out@.len() == chain@.len(),
        forall|i: int| 0 <= i < chain@.len() ==> #[trigger] out@[i] == derives(chain@, root as int, i),
{
    let n = chain.len();
    let mut out: Vec<bool> = Vec::new();
    let mut i: usize = 0;
    while i < n
        invariant
            n == chain@.len(),
            i <= n,
            out@.len() == i,
            forall|k: int| 0 <= k < i ==> #[trigger] out@[k] == derives(chain@, root as int, k),
        decreases n - i,
    {
        let inherited = match chain[i].source {
            Some(s) => s < i && out[s],
            None => false,
        };
        out.push(i == root || inherited);
        i += 1;
    }
    out
}

/// A recorded verdict before support is taken into account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The decision accepts the property.
    Accept,
    /// The decision rejects the property.
    Reject,
}

/// Where a standing decision is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Accepted with live support.
    Accept,
    /// Rejected with live support.
    Reject,
    /// Every cited observation has been withdrawn.
    NeedsReview,
}

/// An observation a decision cites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Citation {
    /// Position of the cited observation. A position outside the chain is
    /// never live.
    pub record: usize,
    /// Whether the observation meets the requirement the decision answers.
    /// This does not depend on withdrawals.
    pub applicable: bool,
}

/// An inspection decision as the gate sees it.
#[derive(Clone, Debug)]
#[verifier::allow(autoderive_clone_without_spec)]
pub struct Decision {
    /// Position of the decision's own record.
    pub record: usize,
    /// The requirement the decision answers, numbered by the caller.
    pub scope: usize,
    /// What the decision records.
    pub verdict: Verdict,
    /// The observations it cites.
    pub cited: Vec<Citation>,
    /// A concession waives the decision if it blocks.
    pub waived: bool,
}

/// A requirement the gate checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requirement {
    /// The requirement's number, as in [`Decision::scope`].
    pub scope: usize,
    /// A concession waives the requirement.
    pub waived: bool,
}

/// A decision stands while it cites nothing or any one cited observation is live.
pub open spec fn supported(dead: Seq<bool>, d: Decision) -> bool {
    d.cited@.len() == 0 || exists|j: int|
        0 <= j < d.cited@.len() && live(dead, #[trigger] d.cited@[j].record as int)
}

/// `None` once the decision is withdrawn or superseded, needs-review once its
/// cited support is gone, otherwise its verdict.
pub open spec fn status(dead: Seq<bool>, d: Decision) -> Option<Status> {
    if !live(dead, d.record as int) {
        None
    } else if !supported(dead, d) {
        Some(Status::NeedsReview)
    } else {
        match d.verdict {
            Verdict::Accept => Some(Status::Accept),
            Verdict::Reject => Some(Status::Reject),
        }
    }
}

/// The decision cites a live observation that meets its requirement.
pub open spec fn evidenced(dead: Seq<bool>, d: Decision) -> bool {
    exists|j: int|
        0 <= j < d.cited@.len() && (#[trigger] d.cited@[j]).applicable && live(
            dead,
            d.cited@[j].record as int,
        )
}

/// The decision covers `scope`: it answers it, stands accepted, and cites a
/// live observation that meets it.
pub open spec fn covers(dead: Seq<bool>, d: Decision, scope: usize) -> bool {
    &&& d.scope == scope
    &&& status(dead, d) == Some(Status::Accept)
    &&& evidenced(dead, d)
}

/// Some decision covers `scope`.
pub open spec fn is_covered(dead: Seq<bool>, decisions: Seq<Decision>, scope: usize) -> bool {
    exists|k: int| 0 <= k < decisions.len() && covers(dead, #[trigger] decisions[k], scope)
}

/// A standing decision that is not an accept holds the release unless waived.
pub open spec fn blocks(dead: Seq<bool>, d: Decision) -> bool {
    &&& !d.waived
    &&& match status(dead, d) {
        Some(s) => s != Status::Accept,
        None => false,
    }
}

/// A requirement nothing covers holds the release unless waived.
pub open spec fn is_missing(dead: Seq<bool>, decisions: Seq<Decision>, q: Requirement) -> bool {
    !q.waived && !is_covered(dead, decisions, q.scope)
}

/// The evidence half of the release gate is open.
pub open spec fn is_open(
    dead: Seq<bool>,
    decisions: Seq<Decision>,
    requirements: Seq<Requirement>,
) -> bool {
    &&& forall|k: int| 0 <= k < decisions.len() ==> !blocks(dead, #[trigger] decisions[k])
    &&& forall|r: int|
        0 <= r < requirements.len() ==> !is_missing(dead, decisions, #[trigger] requirements[r])
}

/// Whether record `i` is live.
pub fn is_live(dead: &[bool], i: usize) -> (b: bool)
    ensures
        b == live(dead@, i as int),
{
    i < dead.len() && !dead[i]
}

fn supports(dead: &[bool], d: &Decision) -> (b: bool)
    ensures
        b == supported(dead@, *d),
{
    let n = d.cited.len();
    if n == 0 {
        return true;
    }
    let mut j: usize = 0;
    while j < n
        invariant
            n == d.cited@.len(),
            j <= n,
            forall|i: int| 0 <= i < j ==> !live(dead@, #[trigger] d.cited@[i].record as int),
        decreases n - j,
    {
        if is_live(dead, d.cited[j].record) {
            return true;
        }
        j += 1;
    }
    false
}

fn evidences(dead: &[bool], d: &Decision) -> (b: bool)
    ensures
        b == evidenced(dead@, *d),
{
    let n = d.cited.len();
    let mut j: usize = 0;
    while j < n
        invariant
            n == d.cited@.len(),
            j <= n,
            forall|i: int|
                0 <= i < j ==> !((#[trigger] d.cited@[i]).applicable && live(
                    dead@,
                    d.cited@[i].record as int,
                )),
        decreases n - j,
    {
        if d.cited[j].applicable && is_live(dead, d.cited[j].record) {
            return true;
        }
        j += 1;
    }
    false
}

/// Status of one decision.
pub fn status_of(dead: &[bool], d: &Decision) -> (s: Option<Status>)
    ensures
        s == status(dead@, *d),
{
    if !is_live(dead, d.record) {
        None
    } else if !supports(dead, d) {
        Some(Status::NeedsReview)
    } else {
        match d.verdict {
            Verdict::Accept => Some(Status::Accept),
            Verdict::Reject => Some(Status::Reject),
        }
    }
}

/// Status of each decision.
pub fn standing(dead: &[bool], decisions: &[Decision]) -> (out: Vec<Option<Status>>)
    ensures
        out@.len() == decisions@.len(),
        forall|k: int| 0 <= k < decisions@.len() ==> #[trigger] out@[k] == status(dead@, decisions@[k]),
{
    let n = decisions.len();
    let mut out: Vec<Option<Status>> = Vec::new();
    let mut k: usize = 0;
    while k < n
        invariant
            n == decisions@.len(),
            k <= n,
            out@.len() == k,
            forall|i: int| 0 <= i < k ==> #[trigger] out@[i] == status(dead@, decisions@[i]),
        decreases n - k,
    {
        out.push(status_of(dead, &decisions[k]));
        k += 1;
    }
    out
}

fn covers_exec(dead: &[bool], d: &Decision, scope: usize) -> (b: bool)
    ensures
        b == covers(dead@, *d, scope),
{
    d.scope == scope && match status_of(dead, d) {
        Some(Status::Accept) => evidences(dead, d),
        _ => false,
    }
}

/// Whether some decision covers `scope`.
pub fn covered(dead: &[bool], decisions: &[Decision], scope: usize) -> (b: bool)
    ensures
        b == is_covered(dead@, decisions@, scope),
{
    let n = decisions.len();
    let mut k: usize = 0;
    while k < n
        invariant
            n == decisions@.len(),
            k <= n,
            forall|i: int| 0 <= i < k ==> !covers(dead@, #[trigger] decisions@[i], scope),
        decreases n - k,
    {
        if covers_exec(dead, &decisions[k], scope) {
            return true;
        }
        k += 1;
    }
    false
}

fn blocks_exec(dead: &[bool], d: &Decision) -> (b: bool)
    ensures
        b == blocks(dead@, *d),
{
    !d.waived && match status_of(dead, d) {
        Some(Status::Accept) => false,
        Some(_) => true,
        None => false,
    }
}

/// The evidence half of the release gate: each decision's status, which
/// decisions block, and which requirements nothing covers.
#[derive(Debug)]
pub struct Gate {
    /// Status of each decision, in the order given.
    pub statuses: Vec<Option<Status>>,
    /// Whether each decision blocks the release.
    pub blocking: Vec<bool>,
    /// Whether each requirement is missing.
    pub missing: Vec<bool>,
    /// No decision blocks and no requirement is missing.
    pub open: bool,
}

/// The release gate `publish` applies, `coverage` reports and `why` replays
/// under a hypothetical withdrawal.
pub fn gate(dead: &[bool], decisions: &[Decision], requirements: &[Requirement]) -> (g: Gate)
    ensures
        g.statuses@.len() == decisions@.len(),
        g.blocking@.len() == decisions@.len(),
        forall|k: int|
            0 <= k < decisions@.len() ==> #[trigger] g.statuses@[k] == status(dead@, decisions@[k])
                && g.blocking@[k] == blocks(dead@, decisions@[k]),
        g.missing@.len() == requirements@.len(),
        forall|r: int|
            0 <= r < requirements@.len() ==> #[trigger] g.missing@[r] == is_missing(
                dead@,
                decisions@,
                requirements@[r],
            ),
        g.open == is_open(dead@, decisions@, requirements@),
{
    let statuses = standing(dead, decisions);
    let n = decisions.len();
    let mut blocking: Vec<bool> = Vec::new();
    let mut none_block = true;
    let mut k: usize = 0;
    while k < n
        invariant
            n == decisions@.len(),
            k <= n,
            blocking@.len() == k,
            forall|i: int| 0 <= i < k ==> #[trigger] blocking@[i] == blocks(dead@, decisions@[i]),
            none_block == forall|i: int| 0 <= i < k ==> !blocks(dead@, #[trigger] decisions@[i]),
        decreases n - k,
    {
        let b = blocks_exec(dead, &decisions[k]);
        blocking.push(b);
        none_block = none_block && !b;
        k += 1;
    }
    let m = requirements.len();
    let mut missing: Vec<bool> = Vec::new();
    let mut none_missing = true;
    let mut r: usize = 0;
    while r < m
        invariant
            m == requirements@.len(),
            r <= m,
            missing@.len() == r,
            forall|i: int|
                0 <= i < r ==> #[trigger] missing@[i] == is_missing(dead@, decisions@, requirements@[i]),
            none_missing == forall|i: int|
                0 <= i < r ==> !is_missing(dead@, decisions@, #[trigger] requirements@[i]),
        decreases m - r,
    {
        let q = requirements[r];
        let gap = !q.waived && !covered(dead, decisions, q.scope);
        missing.push(gap);
        none_missing = none_missing && !gap;
        r += 1;
    }
    Gate { statuses, blocking, missing, open: none_block && none_missing }
}

/// Appending records, withdrawals included, never revives a withdrawn record.
pub proof fn append_never_revives(s: Seq<Record>, t: Seq<Record>, root: Option<usize>, i: int)
    requires
        0 <= i < s.len(),
        dead(s, root, i),
    ensures
        dead(s + t, root, i),
    decreases i,
{
    let st = s + t;
    assert(st[i] == s[i]);
    if retracted_before(s, s.len() as int, i) {
        let k = choose|k: int| 0 <= k < s.len() && #[trigger] s[k].retracts == Some(i as usize);
        assert(st[k] == s[k]);
        assert(retracted_before(st, st.len() as int, i));
    } else if root != Some(i as usize) {
        if let Some(src) = s[i].source {
            append_never_revives(s, t, root, src as int);
        }
    }
}

/// Whatever is appended later (a withdrawal, a new observation, a superseding
/// decision), a decision whose cited records all existed already is
/// supported afterward only if it was supported before.
pub proof fn withdrawal_never_restores_support(s: Seq<Record>, t: Seq<Record>, d: Decision)
    requires
        forall|j: int| 0 <= j < d.cited@.len() ==> ((#[trigger] d.cited@[j]).record as int) < s.len(),
        supported(dead_set(s + t, None), d),
    ensures
        supported(dead_set(s, None), d),
{
    if d.cited@.len() != 0 {
        let j = choose|j: int|
            0 <= j < d.cited@.len() && live(dead_set(s + t, None), #[trigger] d.cited@[j].record as int);
        let c = d.cited@[j].record as int;
        if dead(s, None, c) {
            append_never_revives(s, t, None, c);
        }
        assert(live(dead_set(s, None), c));
    }
}

/// What `verify` replays is what `publish` decided. On the first `s.len()`
/// records of any longer chain `s + t`, the gate gives every decision the
/// status it had on `s` and opens exactly when it opened on `s`, whatever
/// `t` appends: new evidence, new decisions, or withdrawals of records in
/// `s`. Every record withdrawn when the release froze `s` is still withdrawn.
pub proof fn release_replays(
    s: Seq<Record>,
    t: Seq<Record>,
    decisions: Seq<Decision>,
    requirements: Seq<Requirement>,
)
    ensures
        dead_set((s + t).subrange(0, s.len() as int), None) == dead_set(s, None),
        forall|k: int|
            0 <= k < decisions.len() ==> status(
                dead_set((s + t).subrange(0, s.len() as int), None),
                #[trigger] decisions[k],
            ) == status(dead_set(s, None), decisions[k]),
        is_open(dead_set((s + t).subrange(0, s.len() as int), None), decisions, requirements)
            == is_open(dead_set(s, None), decisions, requirements),
        forall|i: int| 0 <= i < s.len() && dead(s, None, i) ==> #[trigger] dead(s + t, None, i),
{
    assert((s + t).subrange(0, s.len() as int) =~= s);
    assert forall|i: int| 0 <= i < s.len() && dead(s, None, i) implies #[trigger] dead(
        s + t,
        None,
        i,
    ) by {
        append_never_revives(s, t, None, i);
    }
}

/// A release record holds up on the review it froze: it stores, for each
/// decision, exactly the status the gate gives that decision on the frozen
/// chain, and the gate is open there.
pub open spec fn record_replays(
    chain: Seq<Record>,
    decisions: Seq<Decision>,
    requirements: Seq<Requirement>,
    recorded: Seq<Option<Status>>,
) -> bool {
    &&& recorded.len() == decisions.len()
    &&& forall|k: int|
        0 <= k < decisions.len() ==> #[trigger] recorded[k] == status(
            dead_set(chain, None),
            decisions[k],
        )
    &&& is_open(dead_set(chain, None), decisions, requirements)
}

fn same_status(a: Option<Status>, b: Option<Status>) -> (same: bool)
    ensures
        same == (a == b),
{
    matches!(
        (a, b),
        (None, None) | (Some(Status::Accept), Some(Status::Accept)) | (
            Some(Status::Reject),
            Some(Status::Reject),
        ) | (Some(Status::NeedsReview), Some(Status::NeedsReview))
    )
}

/// A release record checked against the review it froze.
#[derive(Debug)]
pub struct Replay {
    /// The gate on the frozen chain.
    pub gate: Gate,
    /// Whether the record stores each decision's replayed status.
    pub matches: Vec<bool>,
    /// The record replays: every stored status matches and the gate opens.
    pub replays: bool,
}

/// Replay a release record: run the gate on the frozen chain and compare each
/// stored status with the one the gate gives. `verify` calls this for every
/// edition, with `recorded[k]` the status the record stores for decision `k`.
pub fn replay(
    chain: &[Record],
    decisions: &[Decision],
    requirements: &[Requirement],
    recorded: &[Option<Status>],
) -> (r: Replay)
    ensures
        r.gate.statuses@.len() == decisions@.len(),
        forall|k: int|
            0 <= k < decisions@.len() ==> #[trigger] r.gate.statuses@[k] == status(
                dead_set(chain@, None),
                decisions@[k],
            ),
        r.gate.open == is_open(dead_set(chain@, None), decisions@, requirements@),
        r.matches@.len() == decisions@.len(),
        forall|k: int|
            0 <= k < decisions@.len() ==> #[trigger] r.matches@[k] == (k < recorded@.len()
                && recorded@[k] == status(dead_set(chain@, None), decisions@[k])),
        r.replays == record_replays(chain@, decisions@, requirements@, recorded@),
{
    let dead = withdrawn(chain, None);
    let gate = gate(&dead, decisions, requirements);
    let n = decisions.len();
    let mut matches: Vec<bool> = Vec::new();
    let mut all = true;
    let mut k: usize = 0;
    while k < n
        invariant
            n == decisions@.len(),
            k <= n,
            dead@ == dead_set(chain@, None),
            gate.statuses@.len() == n,
            forall|i: int| 0 <= i < n ==> #[trigger] gate.statuses@[i] == status(dead@, decisions@[i]),
            matches@.len() == k,
            forall|i: int|
                0 <= i < k ==> #[trigger] matches@[i] == (i < recorded@.len() && recorded@[i]
                    == status(dead@, decisions@[i])),
            all == forall|i: int| 0 <= i < k ==> #[trigger] matches@[i],
        decreases n - k,
    {
        let m = k < recorded.len() && same_status(recorded[k], gate.statuses[k]);
        let ghost before = matches@;
        matches.push(m);
        proof {
            assert(matches@ =~= before.push(m));
            assert forall|i: int| 0 <= i < k implies #[trigger] matches@[i] == before[i] by {}
            assert((all && m) == forall|i: int| 0 <= i < k + 1 ==> #[trigger] matches@[i]) by {
                if !m {
                    assert(!matches@[k as int]);
                }
                if !all {
                    let j = choose|j: int| 0 <= j < k && !#[trigger] before[j];
                    assert(!matches@[j]);
                }
            }
        }
        all = all && m;
        k += 1;
    }
    let replays = all && recorded.len() == n && gate.open;
    proof {
        if replays {
            assert forall|i: int| 0 <= i < decisions@.len() implies #[trigger] recorded@[i]
                == status(dead_set(chain@, None), decisions@[i]) by {
                assert(matches@[i]);
            }
        }
        if record_replays(chain@, decisions@, requirements@, recorded@) {
            assert forall|i: int| 0 <= i < n implies #[trigger] matches@[i] by {
                assert(recorded@[i] == status(dead_set(chain@, None), decisions@[i]));
            }
        }
    }
    Replay { gate, matches, replays }
}

/// A record that stores an accepted decision the frozen review does not
/// support, because every observation it cites was withdrawn by then or
/// because the decision itself was, never replays.
pub proof fn unsupported_claim_fails(
    chain: Seq<Record>,
    decisions: Seq<Decision>,
    requirements: Seq<Requirement>,
    recorded: Seq<Option<Status>>,
    k: int,
)
    requires
        0 <= k < decisions.len(),
        recorded.len() == decisions.len(),
        recorded[k] == Some(Status::Accept),
        !live(dead_set(chain, None), decisions[k].record as int) || !supported(
            dead_set(chain, None),
            decisions[k],
        ),
    ensures
        !record_replays(chain, decisions, requirements, recorded),
{
    assert(status(dead_set(chain, None), decisions[k]) != Some(Status::Accept));
}

/// A record that replays on the review it froze still replays on the first
/// `s.len()` records of the chain after anything is appended, so `verify`
/// gives the same verdict on a release whenever it runs.
pub proof fn record_replays_after_append(
    s: Seq<Record>,
    t: Seq<Record>,
    decisions: Seq<Decision>,
    requirements: Seq<Requirement>,
    recorded: Seq<Option<Status>>,
)
    ensures
        record_replays((s + t).subrange(0, s.len() as int), decisions, requirements, recorded)
            == record_replays(s, decisions, requirements, recorded),
{
    assert((s + t).subrange(0, s.len() as int) =~= s);
}

/// Withdrawing `root` by hypothesis, as `why` does, withdraws exactly the
/// records that appending a real withdrawal of `root` would.
pub proof fn hypothetical_withdrawal_is_appended(c: Seq<Record>, root: usize, i: int)
    requires
        0 <= i < c.len(),
    ensures
        dead(c, Some(root), i) == dead(c.push(Record { retracts: Some(root), source: None }), None, i),
    decreases i,
{
    let w = Record { retracts: Some(root), source: None };
    let cw = c.push(w);
    assert(cw[i] == c[i]);
    assert(retracted_before(cw, cw.len() as int, i) == (retracted_before(c, c.len() as int, i)
        || root == i as usize)) by {
        if retracted_before(cw, cw.len() as int, i) {
            let k = choose|k: int| 0 <= k < cw.len() && #[trigger] cw[k].retracts == Some(i as usize);
            if k < c.len() {
                assert(cw[k] == c[k]);
                assert(retracted_before(c, c.len() as int, i));
            } else {
                assert(cw[k] == w);
            }
        }
        if retracted_before(c, c.len() as int, i) {
            let k = choose|k: int| 0 <= k < c.len() && #[trigger] c[k].retracts == Some(i as usize);
            assert(cw[k] == c[k]);
            assert(retracted_before(cw, cw.len() as int, i));
        }
        if root == i as usize {
            assert(cw[c.len() as int] == w);
            assert(cw[c.len() as int].retracts == Some(i as usize));
            assert(retracted_before(cw, cw.len() as int, i));
        }
    }
    if let Some(s) = c[i].source {
        if (s as int) < i {
            hypothetical_withdrawal_is_appended(c, root, s as int);
        }
    }
}

/// A hypothetical withdrawal only adds to the withdrawn set.
pub proof fn withdrawal_only_adds(c: Seq<Record>, root: usize, i: int)
    requires
        dead(c, None, i),
    ensures
        dead(c, Some(root), i),
    decreases i,
{
    if 0 <= i < c.len() {
        if let Some(s) = c[i].source {
            if (s as int) < i && dead(c, None, s as int) {
                withdrawal_only_adds(c, root, s as int);
            }
        }
    }
}

/// Withdrawing an observation can close the gate but never opens it. The
/// withdrawn record is not one of the decisions, and decisions are never
/// interpreted from an observation.
pub proof fn withdrawal_never_opens_gate(
    c: Seq<Record>,
    root: usize,
    decisions: Seq<Decision>,
    requirements: Seq<Requirement>,
)
    requires
        forall|k: int|
            0 <= k < decisions.len() ==> (#[trigger] decisions[k]).record != root && ((
            decisions[k].record as int) < c.len() ==> c[decisions[k].record as int].source.is_none()),
        is_open(dead_set(c, Some(root)), decisions, requirements),
    ensures
        is_open(dead_set(c, None), decisions, requirements),
{
    let before = dead_set(c, None);
    let after = dead_set(c, Some(root));
    assert forall|x: int| live(after, x) implies live(before, x) by {
        if dead(c, None, x) {
            withdrawal_only_adds(c, root, x);
        }
    }
    assert forall|k: int|
        0 <= k < decisions.len() && status(after, #[trigger] decisions[k]) == Some(
            Status::Accept,
        ) implies status(before, decisions[k]) == Some(Status::Accept) by {
        let d = decisions[k];
        let x = d.record as int;
        if 0 <= x < c.len() {
            assert(dead(c, Some(root), x) == dead(c, None, x));
        }
        if d.cited@.len() != 0 {
            let j = choose|j: int| 0 <= j < d.cited@.len() && live(after, #[trigger] d.cited@[j].record as int);
            assert(live(before, d.cited@[j].record as int));
        }
    }
    assert forall|k: int| 0 <= k < decisions.len() implies !blocks(before, #[trigger] decisions[k]) by {
        let d = decisions[k];
        let x = d.record as int;
        if 0 <= x < c.len() {
            assert(dead(c, Some(root), x) == dead(c, None, x));
        }
        assert(!blocks(after, d));
        if live(before, x) && supported(after, d) && d.cited@.len() != 0 {
            let j = choose|j: int| 0 <= j < d.cited@.len() && live(after, #[trigger] d.cited@[j].record as int);
            assert(live(before, d.cited@[j].record as int));
        }
    }
    assert forall|r: int| 0 <= r < requirements.len() implies !is_missing(
        before,
        decisions,
        #[trigger] requirements[r],
    ) by {
        let q = requirements[r];
        assert(!is_missing(after, decisions, q));
        if !q.waived {
            let k = choose|k: int| 0 <= k < decisions.len() && covers(after, #[trigger] decisions[k], q.scope);
            let d = decisions[k];
            let j = choose|j: int|
                0 <= j < d.cited@.len() && (#[trigger] d.cited@[j]).applicable && live(after, d.cited@[j].record as int);
            assert(live(before, d.cited@[j].record as int));
            assert(evidenced(before, d));
            assert(covers(before, d, q.scope));
        }
    }
}

/// A concession covers a target build when it was granted under this policy,
/// for this pack and platform, and the build falls in its inclusive range.
pub fn concession_in_effect(
    policy_matches: bool,
    target_matches: bool,
    first: u64,
    last: u64,
    build: u64,
) -> (b: bool)
    ensures
        b == (policy_matches && target_matches && first <= build && build <= last),
{
    policy_matches && target_matches && first <= build && build <= last
}

} // verus!

#[cfg(test)]
mod tests {
    use super::*;

    /// An observation at 0 and an acceptance of requirement 0 citing it at 1,
    /// then whatever `more` appends.
    fn accepted(more: &[Record]) -> (Vec<Record>, Vec<Decision>, Vec<Requirement>) {
        let mut chain = vec![
            Record {
                retracts: None,
                source: None,
            },
            Record {
                retracts: None,
                source: None,
            },
        ];
        chain.extend_from_slice(more);
        let decision = Decision {
            record: 1,
            scope: 0,
            verdict: Verdict::Accept,
            cited: vec![Citation {
                record: 0,
                applicable: true,
            }],
            waived: false,
        };
        (
            chain,
            vec![decision],
            vec![Requirement {
                scope: 0,
                waived: false,
            }],
        )
    }

    #[test]
    fn a_record_replays_only_with_the_statuses_the_gate_gives() {
        let (chain, decisions, requirements) = accepted(&[]);
        let replay = |recorded: &[Option<Status>]| {
            super::replay(&chain, &decisions, &requirements, recorded).replays
        };
        assert!(replay(&[Some(Status::Accept)]));
        assert!(!replay(&[Some(Status::Reject)]));
        assert!(!replay(&[None]));
        assert!(!replay(&[]));
    }

    #[test]
    fn an_accept_whose_support_was_withdrawn_does_not_replay() {
        let withdrawal = Record {
            retracts: Some(0),
            source: None,
        };
        let (chain, decisions, requirements) = accepted(&[withdrawal]);
        let replay = super::replay(&chain, &decisions, &requirements, &[Some(Status::Accept)]);
        assert_eq!(replay.gate.statuses, vec![Some(Status::NeedsReview)]);
        assert!(!replay.gate.open && replay.matches == vec![false] && !replay.replays);
    }
}
