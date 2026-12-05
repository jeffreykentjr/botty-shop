//! Verification job: prove the code. Verus proves each transition here is
//! the matching action of `models/Release.tla` and keeps `Safe`; that is the
//! proof that `publish` never releases what the rule forbids.
//!
//! One candidate's review against one requirement, kept as the ledger keeps
//! it: an append-ordered chain of records. Each transition appends what the
//! service would append and is proved to be the matching action of
//! `models/Release.tla`, read through [`Review::view`], with `Safe`
//! preserved. [`Review::publish`] decides with [`support::gate`], the
//! function `publish` calls in the service.
#[cfg(verus_only)]
use crate::model;
use crate::model::{Disposition, Frozen, Ground, Grounds, Ruling, State};
use crate::support::{self, Citation, Decision, Record, Verdict, withdrawn};
#[cfg(verus_only)]
use crate::support::{dead_set, is_open, live, retracted_before};
use vstd::prelude::*;

verus! {

/// One candidate's review chain for one requirement.
#[derive(Clone, Debug)]
#[verifier::allow(autoderive_clone_without_spec)]
pub struct Review {
    /// The candidate exists; its proposal is the first record.
    pub proposed: bool,
    /// Every review record in append order, whatever it concerns.
    pub chain: Vec<Record>,
    /// Position of the observation that is the ground `"a"`, once recorded.
    pub ground_a: Option<usize>,
    /// Position of the observation that is the ground `"b"`, once recorded.
    pub ground_b: Option<usize>,
    /// Decisions on the requirement in chain order.
    pub decisions: Vec<Decision>,
    /// The policy requires the inspection.
    pub required: bool,
    /// What publication froze.
    pub frozen: Frozen,
}

/// Decision `d` cites the record at `p`.
pub open spec fn cites(d: Decision, p: Option<usize>) -> bool {
    match p {
        Some(p) => exists|j: int| 0 <= j < d.cited@.len() && (#[trigger] d.cited@[j]).record == p,
        None => false,
    }
}

/// The ruling a verdict stands for.
pub open spec fn ruling(v: Verdict) -> Ruling {
    match v {
        Verdict::Accept => Ruling::Accept,
        Verdict::Reject => Ruling::Reject,
    }
}

/// Every record points back at an earlier one, and none is interpreted from
/// another: the model has no derived observations.
pub open spec fn backward(c: Seq<Record>) -> bool {
    forall|i: int|
        0 <= i < c.len() ==> (#[trigger] c[i]).source.is_none() && (c[i].retracts matches Some(t)
            ==> (t as int) < i)
}

/// In a backward chain a record is withdrawn exactly when a record retracts it.
proof fn lemma_dead_is_retracted(c: Seq<Record>, i: int)
    requires
        backward(c),
        0 <= i < c.len(),
    ensures
        dead_set(c, None)[i] == retracted_before(c, c.len() as int, i),
{
    assert(c[i].source.is_none());
}

/// Appending `x` to a backward chain withdraws exactly what `x` retracts and
/// leaves the new record live.
proof fn lemma_push(c: Seq<Record>, x: Record)
    requires
        backward(c),
        c.len() < usize::MAX,
        x.source.is_none(),
        x.retracts matches Some(t) ==> (t as int) < c.len(),
    ensures
        backward(c.push(x)),
        dead_set(c.push(x), None).len() == c.len() + 1,
        forall|i: int|
            0 <= i < c.len() ==> #[trigger] dead_set(c.push(x), None)[i] == (dead_set(c, None)[i]
                || x.retracts == Some(i as usize)),
        !dead_set(c.push(x), None)[c.len() as int],
{
    let cx = c.push(x);
    assert forall|i: int| 0 <= i < cx.len() implies (#[trigger] cx[i]).source.is_none() && (
    cx[i].retracts matches Some(t) ==> (t as int) < i) by {
        if i < c.len() {
            assert(cx[i] == c[i]);
        }
    }
    assert forall|i: int| 0 <= i < c.len() implies #[trigger] dead_set(cx, None)[i] == (dead_set(
        c,
        None,
    )[i] || x.retracts == Some(i as usize)) by {
        lemma_dead_is_retracted(c, i);
        lemma_dead_is_retracted(cx, i);
        if retracted_before(cx, cx.len() as int, i) {
            let k = choose|k: int| 0 <= k < cx.len() && #[trigger] cx[k].retracts == Some(i as usize);
            if k < c.len() {
                assert(cx[k] == c[k]);
                assert(retracted_before(c, c.len() as int, i));
            }
        }
        if retracted_before(c, c.len() as int, i) {
            let k = choose|k: int| 0 <= k < c.len() && #[trigger] c[k].retracts == Some(i as usize);
            assert(cx[k] == c[k]);
            assert(retracted_before(cx, cx.len() as int, i));
        }
        if x.retracts == Some(i as usize) {
            assert(cx[c.len() as int].retracts == Some(i as usize));
            assert(retracted_before(cx, cx.len() as int, i));
        }
    }
    let n = c.len() as int;
    lemma_dead_is_retracted(cx, n);
    if retracted_before(cx, cx.len() as int, n) {
        let k = choose|k: int| 0 <= k < cx.len() && #[trigger] cx[k].retracts == Some(n as usize);
        if k < n {
            assert(cx[k] == c[k]);
        }
    }
}

impl Review {
    /// The withdrawn flag of every record.
    pub open spec fn dead(self) -> Seq<bool> {
        dead_set(self.chain@, None)
    }

    /// The observation recorded at `p` has been withdrawn.
    pub open spec fn gone(self, p: Option<usize>) -> bool {
        match p {
            Some(p) => (p as int) < self.chain@.len() && self.dead()[p as int],
            None => false,
        }
    }

    /// The decision that stands: the newest one, while it is live.
    pub open spec fn current(self) -> Option<Decision> {
        let n = self.decisions@.len();
        if n > 0 && live(self.dead(), self.decisions@[n - 1].record as int) {
            Some(self.decisions@[n - 1])
        } else {
            None
        }
    }

    /// The model state the review is in.
    pub open spec fn view(self) -> State {
        State {
            proposed: self.proposed,
            observed: Grounds { a: self.ground_a.is_some(), b: self.ground_b.is_some() },
            withdrawn: Grounds { a: self.gone(self.ground_a), b: self.gone(self.ground_b) },
            ruling: match self.current() {
                Some(d) => ruling(d.verdict),
                None => Ruling::Open,
            },
            cited: match self.current() {
                Some(d) => Grounds { a: cites(d, self.ground_a), b: cites(d, self.ground_b) },
                None => Grounds::none(),
            },
            required: self.required,
            frozen: self.frozen,
        }
    }

    /// A decision as the transitions record it: an accepted or rejected
    /// answer to requirement 0 that cites the grounds.
    pub open spec fn shaped(self, d: Decision) -> bool {
        &&& (d.record as int) < self.chain@.len()
        &&& d.scope == 0 && !d.waived
        &&& self.ground_a != Some(d.record) && self.ground_b != Some(d.record)
        &&& forall|j: int|
            0 <= j < d.cited@.len() ==> (#[trigger] d.cited@[j]).applicable && (self.ground_a
                == Some(d.cited@[j].record) || self.ground_b == Some(d.cited@[j].record))
    }

    /// The shape every transition keeps.
    pub open spec fn inv(self) -> bool {
        let n = self.chain@.len();
        let d = self.decisions@;
        &&& backward(self.chain@)
        &&& !self.proposed ==> n == 0 && d.len() == 0 && self.ground_a.is_none()
            && self.ground_b.is_none()
        &&& self.ground_a matches Some(p) ==> (p as int) < n
        &&& self.ground_b matches Some(p) ==> (p as int) < n
        &&& self.ground_a.is_some() ==> self.ground_a != self.ground_b
        &&& forall|k: int| 0 <= k < d.len() ==> self.shaped(#[trigger] d[k])
        &&& forall|k: int| 0 <= k < d.len() - 1 ==> self.dead()[(#[trigger] d[k]).record as int]
    }

    /// The model's `Init`: nothing proposed and the inspection required.
    pub fn new() -> (r: Review)
        ensures
            r.inv(),
            r.view() == State::init(),
            r.view().safe(),
    {
        let r = Review {
            proposed: false,
            chain: Vec::new(),
            ground_a: None,
            ground_b: None,
            decisions: Vec::new(),
            required: true,
            frozen: Frozen {
                policy: false,
                decision: Disposition::Empty,
                claimed: false,
                evidence: false,
            },
        };
        assert(r.view().observed == Grounds::none());
        r
    }

    /// The model state the review is in.
    pub fn state(&self) -> (s: State)
        ensures
            s == self.view(),
    {
        let dead = withdrawn(&self.chain, None);
        let gone_a = match self.ground_a {
            Some(p) => p < dead.len() && dead[p],
            None => false,
        };
        let gone_b = match self.ground_b {
            Some(p) => p < dead.len() && dead[p],
            None => false,
        };
        let n = self.decisions.len();
        let mut ruling = Ruling::Open;
        let mut cited = Grounds { a: false, b: false };
        if n > 0 && support::is_live(&dead, self.decisions[n - 1].record) {
            let d = &self.decisions[n - 1];
            ruling = match d.verdict {
                Verdict::Accept => Ruling::Accept,
                Verdict::Reject => Ruling::Reject,
            };
            cited = Grounds { a: cites_exec(d, self.ground_a), b: cites_exec(d, self.ground_b) };
        }
        State {
            proposed: self.proposed,
            observed: Grounds { a: self.ground_a.is_some(), b: self.ground_b.is_some() },
            withdrawn: Grounds { a: gone_a, b: gone_b },
            ruling,
            cited,
            required: self.required,
            frozen: self.frozen,
        }
    }

    /// `Propose`: the service's `propose` stores the candidate and appends its
    /// proposal record.
    pub fn propose(self) -> (out: (Review, bool))
        requires
            self.inv(),
            self.view().safe(),
        ensures
            out.0.inv(),
            out.0.view().safe(),
            out.1 == !self.view().proposed,
            out.1 ==> model::propose(self.view(), out.0.view()),
            !out.1 ==> out.0 == self,
    {
        if self.proposed {
            return (self, false);
        }
        let ghost before = self;
        let x = Record { retracts: None, source: None };
        let mut next = self;
        next.chain.push(x);
        next.proposed = true;
        proof {
            vstd::std_specs::vec::axiom_spec_len(&next.chain);
            lemma_push(before.chain@, x);
        }
        assert(next.view() == State { proposed: true, ..before.view() });
        (next, true)
    }

    /// `Inspect`: an observation of the requirement becomes the ground `g`.
    pub fn inspect(self, g: Ground) -> (out: (Review, bool))
        requires
            self.inv(),
            self.view().safe(),
        ensures
            out.0.inv(),
            out.0.view().safe(),
            out.1 == (self.view().proposed && !self.view().observed.has(g)),
            out.1 ==> model::inspect(self.view(), out.0.view(), g),
            !out.1 ==> out.0 == self,
    {
        let taken = match g {
            Ground::A => self.ground_a.is_some(),
            Ground::B => self.ground_b.is_some(),
        };
        if !self.proposed || taken {
            return (self, false);
        }
        let ghost before = self;
        let n = self.chain.len();
        let x = Record { retracts: None, source: None };
        let mut next = self;
        next.chain.push(x);
        match g {
            Ground::A => next.ground_a = Some(n),
            Ground::B => next.ground_b = Some(n),
        }
        proof {
            before.lemma_after_append(next, x);
            let d = before.decisions@;
            if d.len() > 0 {
                let last = d[d.len() - 1];
                assert(before.shaped(last));
                assert(cites(last, next.ground_a) == cites(last, before.ground_a)) by {
                    if before.ground_a.is_none() && next.ground_a.is_some() {
                        if cites(last, next.ground_a) {
                            let j = choose|j: int|
                                0 <= j < last.cited@.len() && (#[trigger] last.cited@[j]).record == n;
                            assert(before.ground_b == Some(last.cited@[j].record));
                        }
                    }
                }
                assert(cites(last, next.ground_b) == cites(last, before.ground_b)) by {
                    if before.ground_b.is_none() && next.ground_b.is_some() {
                        if cites(last, next.ground_b) {
                            let j = choose|j: int|
                                0 <= j < last.cited@.len() && (#[trigger] last.cited@[j]).record == n;
                            assert(before.ground_a == Some(last.cited@[j].record));
                        }
                    }
                }
            }
            assert forall|k: int| 0 <= k < d.len() implies next.shaped(#[trigger] d[k]) by {
                assert(before.shaped(d[k]));
            }
            assert(next.view() == State { observed: before.view().observed.insert(g), ..before.view() });
        }
        (next, true)
    }

    /// `Decide`: a decision citing live grounds supersedes the one that stands.
    pub fn decide(self, verdict: Verdict, grounds: Grounds) -> (out: (Review, bool))
        requires
            self.inv(),
            self.view().safe(),
        ensures
            out.0.inv(),
            out.0.view().safe(),
            out.1 == (self.view().proposed && grounds.subset_of(
                self.view().observed.minus(self.view().withdrawn),
            )),
            out.1 ==> model::decide(self.view(), out.0.view()),
            out.1 ==> out.0.view().ruling == ruling(verdict) && out.0.view().cited == grounds,
            !out.1 ==> out.0 == self,
    {
        let s = self.state();
        let ok = s.proposed && (!grounds.a || (s.observed.a && !s.withdrawn.a)) && (!grounds.b || (
        s.observed.b && !s.withdrawn.b));
        if !ok {
            return (self, false);
        }
        let ghost before = self;
        let dead = withdrawn(&self.chain, None);
        let n = self.chain.len();
        let k = self.decisions.len();
        let retracts = if k > 0 && support::is_live(&dead, self.decisions[k - 1].record) {
            Some(self.decisions[k - 1].record)
        } else {
            None
        };
        let mut cited: Vec<Citation> = Vec::new();
        if grounds.a {
            cited.push(Citation { record: self.ground_a.unwrap(), applicable: true });
        }
        if grounds.b {
            cited.push(Citation { record: self.ground_b.unwrap(), applicable: true });
        }
        let x = Record { retracts, source: None };
        let d = Decision { record: n, scope: 0, verdict, cited, waived: false };
        let ghost ground_a = before.ground_a;
        let ghost ground_b = before.ground_b;
        let mut next = self;
        next.chain.push(x);
        next.decisions.push(d);
        proof {
            before.lemma_after_append(next, x);
            let old = before.decisions@;
            assert(next.decisions@ == old.push(d));
            assert(cites(d, ground_a) == grounds.a) by {
                if grounds.a {
                    assert(d.cited@[0].record == ground_a->Some_0);
                }
                if cites(d, ground_a) {
                    let j = choose|j: int| 0 <= j < d.cited@.len() && (#[trigger] d.cited@[j]).record
                        == ground_a->Some_0;
                    if !grounds.a {
                        assert(d.cited@[j].record == ground_b->Some_0);
                    }
                }
            }
            assert(cites(d, ground_b) == grounds.b) by {
                if grounds.b {
                    assert(d.cited@[d.cited@.len() - 1].record == ground_b->Some_0);
                }
                if cites(d, ground_b) {
                    let j = choose|j: int| 0 <= j < d.cited@.len() && (#[trigger] d.cited@[j]).record
                        == ground_b->Some_0;
                    if !grounds.b {
                        assert(d.cited@[j].record == ground_a->Some_0);
                    }
                }
            }
            assert forall|i: int| 0 <= i < next.decisions@.len() implies next.shaped(
                #[trigger] next.decisions@[i],
            ) by {
                if i < old.len() {
                    assert(next.decisions@[i] == old[i]);
                    assert(before.shaped(old[i]));
                }
            }
            assert forall|i: int| 0 <= i < next.decisions@.len() - 1 implies next.dead()[(
            #[trigger] next.decisions@[i]).record as int] by {
                assert(next.decisions@[i] == old[i]);
                assert(before.shaped(old[i]));
            }
            assert(next.current() == Some(d));
            assert(next.view() == State { ruling: ruling(verdict), cited: grounds, ..before.view() });
        }
        (next, true)
    }

    /// `Withdraw`: a withdrawal record names the ground `g`'s observation.
    pub fn withdraw(self, g: Ground) -> (out: (Review, bool))
        requires
            self.inv(),
            self.view().safe(),
        ensures
            out.0.inv(),
            out.0.view().safe(),
            out.1 == (self.view().observed.has(g) && !self.view().withdrawn.has(g)),
            out.1 ==> model::withdraw(self.view(), out.0.view(), g),
            !out.1 ==> out.0 == self,
    {
        let target = match g {
            Ground::A => self.ground_a,
            Ground::B => self.ground_b,
        };
        let p = match target {
            Some(p) => p,
            None => return (self, false),
        };
        let dead = withdrawn(&self.chain, None);
        if p < dead.len() && dead[p] {
            return (self, false);
        }
        let ghost before = self;
        let x = Record { retracts: Some(p), source: None };
        let mut next = self;
        next.chain.push(x);
        proof {
            before.lemma_after_append(next, x);
            let d = before.decisions@;
            assert forall|k: int| 0 <= k < d.len() implies next.shaped(#[trigger] d[k]) by {
                assert(before.shaped(d[k]));
            }
            if d.len() > 0 {
                assert(before.shaped(d[d.len() - 1]));
            }
            assert(next.view() == State {
                withdrawn: before.view().withdrawn.insert(g),
                ..before.view()
            });
        }
        (next, true)
    }

    /// `Reopen`: the standing decision is withdrawn. The service has nothing
    /// to withdraw while no decision stands, so this happens only when one does.
    pub fn reopen(self) -> (out: (Review, bool))
        requires
            self.inv(),
            self.view().safe(),
        ensures
            out.0.inv(),
            out.0.view().safe(),
            out.1 == (self.view().ruling != Ruling::Open),
            out.1 ==> model::reopen(self.view(), out.0.view()),
            !out.1 ==> out.0 == self,
    {
        let dead = withdrawn(&self.chain, None);
        let k = self.decisions.len();
        if k == 0 || !support::is_live(&dead, self.decisions[k - 1].record) {
            return (self, false);
        }
        let ghost before = self;
        let p = self.decisions[k - 1].record;
        let x = Record { retracts: Some(p), source: None };
        let mut next = self;
        next.chain.push(x);
        proof {
            before.lemma_after_append(next, x);
            let d = before.decisions@;
            assert(before.shaped(d[d.len() - 1]));
            assert forall|i: int| 0 <= i < d.len() implies next.shaped(#[trigger] d[i]) by {
                assert(before.shaped(d[i]));
            }
            assert forall|i: int| 0 <= i < d.len() - 1 implies next.dead()[(
            #[trigger] d[i]).record as int] by {
                assert(before.shaped(d[i]));
            }
            assert(next.current().is_none());
            assert(next.view() == State {
                ruling: Ruling::Open,
                cited: Grounds::none(),
                ..before.view()
            });
        }
        (next, true)
    }

    /// `Policy`: the catalog's policy stops or starts requiring the inspection.
    pub fn policy(self) -> (out: (Review, bool))
        requires
            self.inv(),
            self.view().safe(),
        ensures
            out.0.inv(),
            out.0.view().safe(),
            out.1,
            model::policy(self.view(), out.0.view()),
    {
        let required = !self.required;
        (Review { required, ..self }, true)
    }

    /// `Publish`: the edition freezes what the review shows, if the release
    /// gate is open. The `weak` feature skips the gate.
    pub fn publish(self) -> (out: (Review, bool))
        requires
            self.inv(),
            self.view().safe(),
        ensures
            out.0.inv(),
            out.0.view().safe(),
            out.1 == (self.view().proposed && self.view().frozen.decision == Disposition::Empty
                && self.view().allowed()),
            out.1 ==> model::publish(self.view(), out.0.view()),
            !out.1 ==> out.0 == self,
    {
        if !self.proposed {
            return (self, false);
        }
        match self.frozen.decision {
            Disposition::Empty => {},
            _ => return (self, false),
        }
        #[cfg(not(feature = "weak"))]
        {
            let dead = withdrawn(&self.chain, None);
            let mut requirements: Vec<support::Requirement> = Vec::new();
            if self.required {
                requirements.push(support::Requirement { scope: 0, waived: false });
            }
            let gate = support::gate(&dead, &self.decisions, &requirements);
            proof {
                self.lemma_gate_is_allowed(requirements@);
            }
            if !gate.open {
                return (self, false);
            }
        }
        let s = self.state();
        let frozen = Frozen {
            policy: s.required,
            decision: match s.ruling {
                Ruling::Open => Disposition::Open,
                Ruling::Accept => Disposition::Accept,
                Ruling::Reject => Disposition::Reject,
            },
            claimed: s.cited.a || s.cited.b,
            evidence: (s.cited.a && !s.withdrawn.a) || (s.cited.b && !s.withdrawn.b),
        };
        let next = Review { frozen, ..self };
        assert(next.view() == State { frozen, ..self.view() });
        (next, true)
    }

    /// What appending `x` leaves of the view, before the transition sets its
    /// own fields.
    proof fn lemma_after_append(self, next: Review, x: Record)
        requires
            self.inv(),
            x.source.is_none(),
            x.retracts matches Some(t) ==> (t as int) < self.chain@.len(),
            next.chain@ == self.chain@.push(x),
            next.proposed == self.proposed || self.chain@.len() == 0,
            next.decisions@.len() >= self.decisions@.len(),
            forall|k: int|
                0 <= k < self.decisions@.len() ==> next.decisions@[k] == self.decisions@[k],
            self.ground_a.is_some() ==> next.ground_a == self.ground_a,
            self.ground_b.is_some() ==> next.ground_b == self.ground_b,
            next.ground_a.is_some() && self.ground_a.is_none() ==> next.ground_a == Some(
                self.chain@.len() as usize,
            ) && x.retracts.is_none(),
            next.ground_b.is_some() && self.ground_b.is_none() ==> next.ground_b == Some(
                self.chain@.len() as usize,
            ) && x.retracts.is_none(),
            next.ground_a.is_some() && next.ground_b.is_some() ==> next.ground_a != next.ground_b,
        ensures
            backward(next.chain@),
            next.dead().len() == next.chain@.len(),
            forall|i: int|
                0 <= i < self.chain@.len() ==> #[trigger] next.dead()[i] == (self.dead()[i]
                    || x.retracts == Some(i as usize)),
            !next.dead()[self.chain@.len() as int],
            next.gone(next.ground_a) == (self.gone(self.ground_a) || (self.ground_a.is_some()
                && x.retracts == self.ground_a)),
            next.gone(next.ground_b) == (self.gone(self.ground_b) || (self.ground_b.is_some()
                && x.retracts == self.ground_b)),
            next.ground_a matches Some(p) ==> (p as int) < next.chain@.len(),
            next.ground_b matches Some(p) ==> (p as int) < next.chain@.len(),
    {
        vstd::std_specs::vec::axiom_spec_len(&next.chain);
        lemma_push(self.chain@, x);
    }

    /// The gate [`Review::publish`] calls is open exactly when the model's
    /// `Allowed` holds.
    proof fn lemma_gate_is_allowed(self, requirements: Seq<support::Requirement>)
        requires
            self.inv(),
            requirements.len() == (if self.required {
                1int
            } else {
                0int
            }),
            forall|r: int|
                0 <= r < requirements.len() ==> requirements[r] == (support::Requirement {
                    scope: 0,
                    waived: false,
                }),
        ensures
            is_open(self.dead(), self.decisions@, requirements) == self.view().allowed(),
    {
        let dd = self.dead();
        let d = self.decisions@;
        let n = d.len();
        let s = self.view();
        assert forall|k: int| 0 <= k < n - 1 implies support::status(dd, #[trigger] d[k]).is_none() by {
            assert(self.shaped(d[k]));
        }
        if self.current().is_none() {
            assert(s.ruling == Ruling::Open && s.cited == Grounds::none());
            assert forall|k: int| 0 <= k < n implies !support::blocks(dd, #[trigger] d[k]) by {
                if k < n - 1 {
                    assert(support::status(dd, d[k]).is_none());
                }
            }
            if self.required {
                assert(requirements[0] == (support::Requirement { scope: 0, waived: false }));
                assert(!support::is_covered(dd, d, 0)) by {
                    if support::is_covered(dd, d, 0) {
                        let k = choose|k: int| 0 <= k < n && support::covers(dd, #[trigger] d[k], 0);
                        if k < n - 1 {
                            assert(support::status(dd, d[k]).is_none());
                        }
                    }
                }
                assert(support::is_missing(dd, d, requirements[0]));
            }
        } else {
            let last = d[n - 1];
            assert(self.shaped(last));
            assert(live(dd, last.record as int));
            // The cited grounds are empty exactly when the decision cites nothing.
            assert(s.cited.is_none() == (last.cited@.len() == 0)) by {
                if last.cited@.len() > 0 {
                    let r = last.cited@[0].record;
                    if self.ground_a == Some(r) {
                        assert(cites(last, self.ground_a));
                    } else {
                        assert(cites(last, self.ground_b));
                    }
                }
            }
            // Some cited ground is live exactly when some cited record is.
            let some_live = exists|j: int|
                0 <= j < last.cited@.len() && live(dd, #[trigger] last.cited@[j].record as int);
            assert(s.live() == some_live) by {
                if s.live() {
                    if s.cited.a && !s.withdrawn.a {
                        let pa = self.ground_a->Some_0;
                        let j = choose|j: int|
                            0 <= j < last.cited@.len() && (#[trigger] last.cited@[j]).record == pa;
                        assert(live(dd, last.cited@[j].record as int));
                    } else {
                        let pb = self.ground_b->Some_0;
                        let j = choose|j: int|
                            0 <= j < last.cited@.len() && (#[trigger] last.cited@[j]).record == pb;
                        assert(live(dd, last.cited@[j].record as int));
                    }
                }
                if some_live {
                    let j = choose|j: int|
                        0 <= j < last.cited@.len() && live(dd, #[trigger] last.cited@[j].record as int);
                    let r = last.cited@[j].record;
                    if self.ground_a == Some(r) {
                        assert(cites(last, self.ground_a));
                        assert(s.cited.a && !s.withdrawn.a);
                    } else {
                        assert(self.ground_b == Some(r));
                        assert(cites(last, self.ground_b));
                        assert(s.cited.b && !s.withdrawn.b);
                    }
                }
            }
            assert(support::evidenced(dd, last) == some_live) by {
                if some_live {
                    let j = choose|j: int|
                        0 <= j < last.cited@.len() && live(dd, #[trigger] last.cited@[j].record as int);
                    assert(last.cited@[j].applicable);
                }
            }
            let accepted = support::supported(dd, last) && last.verdict == Verdict::Accept;
            assert(support::blocks(dd, last) == !accepted);
            assert((forall|k: int| 0 <= k < n ==> !support::blocks(dd, #[trigger] d[k])) == !support::blocks(
                dd,
                last,
            )) by {
                if !support::blocks(dd, last) {
                    assert forall|k: int| 0 <= k < n implies !support::blocks(dd, #[trigger] d[k]) by {
                        if k < n - 1 {
                            assert(support::status(dd, d[k]).is_none());
                        }
                    }
                }
            }
            assert(support::is_covered(dd, d, 0) == (accepted && some_live)) by {
                if support::is_covered(dd, d, 0) {
                    let k = choose|k: int| 0 <= k < n && support::covers(dd, #[trigger] d[k], 0);
                    if k < n - 1 {
                        assert(support::status(dd, d[k]).is_none());
                    }
                    assert(k == n - 1);
                }
                if accepted && some_live {
                    assert(support::covers(dd, d[n - 1], 0));
                }
            }
            if self.required {
                assert(requirements[0] == (support::Requirement { scope: 0, waived: false }));
                assert((forall|r: int|
                    0 <= r < requirements.len() ==> !support::is_missing(
                        dd,
                        d,
                        #[trigger] requirements[r],
                    )) == support::is_covered(dd, d, 0));
            }
        }
    }
}

/// Whether decision `d` cites the record at `p`.
fn cites_exec(d: &Decision, p: Option<usize>) -> (b: bool)
    ensures
        b == cites(*d, p),
{
    let q = match p {
        Some(q) => q,
        None => return false,
    };
    let n = d.cited.len();
    let mut j: usize = 0;
    while j < n
        invariant
            n == d.cited@.len(),
            j <= n,
            p == Some(q),
            forall|i: int| 0 <= i < j ==> (#[trigger] d.cited@[i]).record != q,
        decreases n - j,
    {
        if d.cited[j].record == q {
            assert(d.cited@[j as int].record == q);
            return true;
        }
        j += 1;
    }
    false
}

} // verus!

impl Default for Review {
    fn default() -> Self {
        Review::new()
    }
}
