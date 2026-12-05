//! Verification job: prove the code. The design model `models/Release.tla`
//! restated as Verus specs, so the proofs in [`crate::review`] are stated
//! against the same actions and the same `Safe` that Dive checks.
//!
//! The state and actions of `models/Release.tla`, written as Verus specs.
//!
//! [`State`] holds the model's seven variables. Each spec function below is
//! one TLA+ definition with the same name in lower case, so the contracts in
//! [`crate::review`] read as the model's actions. The model checks one
//! candidate, one edition, one inspection that policy can require, and two
//! observations, the grounds `"a"` and `"b"`.
use vstd::prelude::*;

verus! {

/// One of the model's two grounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// The ground `"a"`.
    A,
    /// The ground `"b"`.
    B,
}

/// A subset of `Grounds == {"a", "b"}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grounds {
    /// `"a"` is in the set.
    pub a: bool,
    /// `"b"` is in the set.
    pub b: bool,
}

impl Grounds {
    /// `{}`.
    pub open spec fn none() -> Grounds {
        Grounds { a: false, b: false }
    }

    /// `g \in self`.
    pub open spec fn has(self, g: Ground) -> bool {
        match g {
            Ground::A => self.a,
            Ground::B => self.b,
        }
    }

    /// `self \cup {g}`.
    pub open spec fn insert(self, g: Ground) -> Grounds {
        match g {
            Ground::A => Grounds { a: true, ..self },
            Ground::B => Grounds { b: true, ..self },
        }
    }

    /// `self \ other`.
    pub open spec fn minus(self, other: Grounds) -> Grounds {
        Grounds { a: self.a && !other.a, b: self.b && !other.b }
    }

    /// `self \subseteq other`.
    pub open spec fn subset_of(self, other: Grounds) -> bool {
        (self.a ==> other.a) && (self.b ==> other.b)
    }

    /// `self = {}`.
    pub open spec fn is_none(self) -> bool {
        !self.a && !self.b
    }
}

/// The variable `ruling`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ruling {
    /// `"open"`: no decision stands.
    Open,
    /// `"accept"`.
    Accept,
    /// `"reject"`.
    Reject,
}

/// The field `frozen.decision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// `"empty"`: nothing has been published.
    Empty,
    /// `"open"`.
    Open,
    /// `"accept"`.
    Accept,
    /// `"reject"`.
    Reject,
}

/// The variable `frozen`: what `Publish` recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frozen {
    /// `frozen.policy`: the inspection was required.
    pub policy: bool,
    /// `frozen.decision`: the ruling at publication.
    pub decision: Disposition,
    /// `frozen.claimed`: the ruling cited evidence.
    pub claimed: bool,
    /// `frozen.evidence`: some cited evidence was live.
    pub evidence: bool,
}

/// The values of `vars == <<proposed, observed, withdrawn, ruling, cited, required, frozen>>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    /// `proposed`.
    pub proposed: bool,
    /// `observed`.
    pub observed: Grounds,
    /// `withdrawn`.
    pub withdrawn: Grounds,
    /// `ruling`.
    pub ruling: Ruling,
    /// `cited`.
    pub cited: Grounds,
    /// `required`.
    pub required: bool,
    /// `frozen`.
    pub frozen: Frozen,
}

/// The ruling as `frozen.decision` records it.
pub open spec fn disposition(r: Ruling) -> Disposition {
    match r {
        Ruling::Open => Disposition::Open,
        Ruling::Accept => Disposition::Accept,
        Ruling::Reject => Disposition::Reject,
    }
}

impl State {
    /// `Init`.
    pub open spec fn init() -> State {
        State {
            proposed: false,
            observed: Grounds::none(),
            withdrawn: Grounds::none(),
            ruling: Ruling::Open,
            cited: Grounds::none(),
            required: true,
            frozen: Frozen { policy: false, decision: Disposition::Empty, claimed: false, evidence: false },
        }
    }

    /// `Live == (cited \ withdrawn) # {}`.
    pub open spec fn live(self) -> bool {
        !self.cited.minus(self.withdrawn).is_none()
    }

    /// `Allowed`.
    pub open spec fn allowed(self) -> bool {
        &&& self.ruling != Ruling::Reject
        &&& self.cited.is_none() || self.live()
        &&& !self.required || (self.ruling == Ruling::Accept && self.live())
    }

    /// `Safe`.
    pub open spec fn safe(self) -> bool {
        self.frozen.decision == Disposition::Empty || {
            &&& self.frozen.decision != Disposition::Reject
            &&& !self.frozen.claimed || self.frozen.evidence
            &&& !self.frozen.policy || (self.frozen.decision == Disposition::Accept
                && self.frozen.evidence)
        }
    }
}

/// `Propose`.
pub open spec fn propose(s: State, t: State) -> bool {
    !s.proposed && t == State { proposed: true, ..s }
}

/// `Inspect`, for the ground `g`.
pub open spec fn inspect(s: State, t: State, g: Ground) -> bool {
    s.proposed && !s.observed.has(g) && t == State { observed: s.observed.insert(g), ..s }
}

/// `Decide`.
pub open spec fn decide(s: State, t: State) -> bool {
    &&& s.proposed
    &&& t.ruling == Ruling::Accept || t.ruling == Ruling::Reject
    &&& t.cited.subset_of(s.observed.minus(s.withdrawn))
    &&& t == State { ruling: t.ruling, cited: t.cited, ..s }
}

/// `Withdraw`, for the ground `g`.
pub open spec fn withdraw(s: State, t: State, g: Ground) -> bool {
    s.observed.has(g) && !s.withdrawn.has(g) && t == State {
        withdrawn: s.withdrawn.insert(g),
        ..s
    }
}

/// `Reopen`.
pub open spec fn reopen(s: State, t: State) -> bool {
    t == State { ruling: Ruling::Open, cited: Grounds::none(), ..s }
}

/// `Policy`.
pub open spec fn policy(s: State, t: State) -> bool {
    t == State { required: !s.required, ..s }
}

/// `Publish` with `Weak = FALSE`, the configuration in `models/Release.cfg`.
pub open spec fn publish(s: State, t: State) -> bool {
    &&& s.proposed
    &&& s.frozen.decision == Disposition::Empty
    &&& s.allowed()
    &&& t == State {
        frozen: Frozen {
            policy: s.required,
            decision: disposition(s.ruling),
            claimed: !s.cited.is_none(),
            evidence: s.live(),
        },
        ..s
    }
}

/// `Next`.
pub open spec fn next(s: State, t: State) -> bool {
    ||| propose(s, t)
    ||| exists|g: Ground| inspect(s, t, g)
    ||| decide(s, t)
    ||| exists|g: Ground| withdraw(s, t, g)
    ||| reopen(s, t)
    ||| policy(s, t)
    ||| publish(s, t)
}

} // verus!
