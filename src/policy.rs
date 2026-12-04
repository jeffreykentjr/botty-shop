//! Pure support and release rules. The service calls these functions, the Kani
//! harnesses below check them over bounded inputs, and `models/Release.tla`
//! states the same gate as `Allowed`.
//!
//! The support and withdrawal design follows De Lore Is
//! (<https://github.com/jeffreykentjr/deloreis>): withdrawing a record retires
//! everything interpreted from it, and an inspection decision stands while any
//! one of the observations it cites is still live. Requiring every cited
//! observation to stay live would be the stricter alternative; Botty Shop keeps
//! any-one-live so a reviewer can cite redundant evidence.

/// One review record reduced to what support depends on.
#[derive(Clone, Copy, Debug)]
pub struct Event<K> {
    pub id: K,
    /// Earlier record this one retires: a withdrawal, or a decision that supersedes another.
    pub retracts: Option<K>,
    /// Observation this one was interpreted from. A record dies with its source.
    pub source: Option<K>,
}

/// A recorded verdict before support is taken into account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Accept,
    Reject,
}

/// Where a standing decision is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Accept,
    Reject,
    NeedsReview,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Accept => "accept",
            Status::Reject => "reject",
            Status::NeedsReview => "needs-review",
        }
    }
}

/// An inspection decision and the observations it cites.
#[derive(Clone, Copy, Debug)]
pub struct Decision<'a, K> {
    pub id: K,
    pub verdict: Verdict,
    pub cited: &'a [K],
}

fn closure<K: Copy + PartialEq>(chain: &[Event<K>], extra: Option<K>) -> Vec<bool> {
    let mut dead = vec![false; chain.len()];
    // Records are appended after their sources, so one pass in chain order
    // reaches the fixpoint.
    for i in 0..chain.len() {
        let id = chain[i].id;
        let mut out = extra == Some(id);
        for w in chain {
            out |= w.retracts == Some(id);
        }
        if let Some(source) = chain[i].source {
            for j in 0..i {
                out |= dead[j] && chain[j].id == source;
            }
        }
        dead[i] = out;
    }
    dead
}

/// Which records in an append-ordered review chain are withdrawn, directly or
/// through the observation they were interpreted from.
pub fn withdrawn<K: Copy + PartialEq>(chain: &[Event<K>]) -> Vec<bool> {
    closure(chain, None)
}

/// The withdrawn set after a hypothetical withdrawal of `root`.
pub fn withdrawn_if<K: Copy + PartialEq>(chain: &[Event<K>], root: K) -> Vec<bool> {
    closure(chain, Some(root))
}

/// Whether `id` names a record in the chain that is still live.
pub fn live<K: Copy + PartialEq>(chain: &[Event<K>], dead: &[bool], id: K) -> bool {
    let mut found = false;
    for i in 0..chain.len() {
        found |= chain[i].id == id && !dead[i];
    }
    found
}

/// A decision stands while it cites nothing, or while any one cited observation is live.
pub fn supported<K: Copy + PartialEq>(chain: &[Event<K>], dead: &[bool], cited: &[K]) -> bool {
    cited.is_empty() || cited.iter().any(|c| live(chain, dead, *c))
}

/// Status of each decision: `None` once it is withdrawn or superseded,
/// needs-review once its cited support is gone, otherwise its verdict.
pub fn standing<K: Copy + PartialEq>(
    chain: &[Event<K>],
    dead: &[bool],
    decisions: &[Decision<K>],
) -> Vec<Option<Status>> {
    decisions
        .iter()
        .map(|d| {
            if !live(chain, dead, d.id) {
                None
            } else if !supported(chain, dead, d.cited) {
                Some(Status::NeedsReview)
            } else {
                Some(match d.verdict {
                    Verdict::Accept => Status::Accept,
                    Verdict::Reject => Status::Reject,
                })
            }
        })
        .collect()
}

/// Standing decisions that hold a release: anything not currently accepted.
pub fn blockers(statuses: &[Option<Status>]) -> usize {
    statuses
        .iter()
        .filter(|s| matches!(s, Some(x) if *x != Status::Accept))
        .count()
}

/// A requirement is covered by an accepted decision with at least one cited
/// observation that is live and meets the requirement.
pub fn covers(status: Option<Status>, live_and_applicable: impl IntoIterator<Item = bool>) -> bool {
    status == Some(Status::Accept) && live_and_applicable.into_iter().any(|x| x)
}

/// Records derived from `root`: the root itself and every observation
/// interpreted from it, directly or transitively.
pub fn derived<K: Copy + PartialEq>(chain: &[Event<K>], root: K) -> Vec<bool> {
    let mut hit = vec![false; chain.len()];
    for i in 0..chain.len() {
        let mut out = chain[i].id == root;
        if let Some(source) = chain[i].source {
            for j in 0..i {
                out |= hit[j] && chain[j].id == source;
            }
        }
        hit[i] = out;
    }
    hit
}

pub fn publishable(blockers: usize, missing_inspections: usize) -> bool {
    blockers == 0 && missing_inspections == 0
}

/// Whether the decisions answering one requirement cover it. `answers(k)` says
/// decision `k` answers the requirement; `applicable(k, j)` says its `j`th
/// citation meets the requirement, which does not depend on withdrawals.
pub fn requirement_covered<K: Copy + PartialEq>(
    chain: &[Event<K>],
    dead: &[bool],
    decisions: &[Decision<K>],
    statuses: &[Option<Status>],
    answers: impl Fn(usize) -> bool,
    applicable: impl Fn(usize, usize) -> bool,
) -> bool {
    let mut covered = false;
    for (k, d) in decisions.iter().enumerate() {
        covered |= answers(k)
            && covers(
                statuses[k],
                d.cited
                    .iter()
                    .enumerate()
                    .map(|(j, c)| applicable(k, j) && live(chain, dead, *c)),
            );
    }
    covered
}

/// The evidence half of the release gate: each decision's status, the
/// decisions that block, and the required inspections left uncovered.
#[derive(Debug, PartialEq, Eq)]
pub struct Gate {
    pub statuses: Vec<Option<Status>>,
    pub blocking: Vec<usize>,
    pub missing: Vec<usize>,
}

impl Gate {
    pub fn open(&self) -> bool {
        publishable(self.blocking.len(), self.missing.len())
    }
}

/// The release gate `publish` applies, `coverage` reports and `why` replays
/// under a hypothetical withdrawal. Requirements are numbered `0..requirements`;
/// `answers(k, r)` says decision `k` answers requirement `r`. A concession can
/// waive a blocking decision or a missing requirement.
#[allow(clippy::too_many_arguments)]
pub fn gate<K: Copy + PartialEq>(
    chain: &[Event<K>],
    dead: &[bool],
    decisions: &[Decision<K>],
    requirements: usize,
    answers: impl Fn(usize, usize) -> bool,
    applicable: impl Fn(usize, usize) -> bool,
    waived_decision: impl Fn(usize) -> bool,
    waived_requirement: impl Fn(usize) -> bool,
) -> Gate {
    let statuses = standing(chain, dead, decisions);
    let mut blocking = Vec::new();
    for (k, s) in statuses.iter().enumerate() {
        if blockers(std::slice::from_ref(s)) > 0 && !waived_decision(k) {
            blocking.push(k);
        }
    }
    let mut missing = Vec::new();
    for r in 0..requirements {
        if !waived_requirement(r)
            && !requirement_covered(
                chain,
                dead,
                decisions,
                &statuses,
                |k| answers(k, r),
                &applicable,
            )
        {
            missing.push(r);
        }
    }
    Gate {
        statuses,
        blocking,
        missing,
    }
}

pub fn concession_in_effect(
    policy_matches: bool,
    target_matches: bool,
    first: u64,
    last: u64,
    build: u64,
) -> bool {
    policy_matches && target_matches && first <= build && build <= last
}

#[cfg(kani)]
mod proofs {
    use super::*;

    const N: usize = 5;
    const BLANK: Event<u8> = Event {
        id: 0,
        retracts: None,
        source: None,
    };

    /// A review chain in append order: record `i` can only retract or derive
    /// from a record appended before it, as `Session::append` guarantees.
    fn any_chain() -> [Event<u8>; N] {
        let mut chain = [BLANK; N];
        for i in 0..N {
            let retracts: Option<u8> = kani::any();
            let source: Option<u8> = kani::any();
            kani::assume(retracts.is_none_or(|r| (r as usize) < i));
            kani::assume(source.is_none_or(|s| (s as usize) < i));
            chain[i] = Event {
                id: i as u8,
                retracts,
                source,
            };
        }
        chain
    }

    /// Least fixpoint of "retracted by some record, or derived from a
    /// withdrawn record", recomputed until nothing changes.
    fn reference(chain: &[Event<u8>; N], extra: Option<u8>) -> [bool; N] {
        let mut dead = [false; N];
        let mut changed = true;
        while changed {
            changed = false;
            for i in 0..N {
                let mut now = extra == Some(chain[i].id);
                for j in 0..N {
                    now |= chain[j].retracts == Some(chain[i].id);
                    now |= dead[j] && chain[i].source == Some(chain[j].id);
                }
                if now && !dead[i] {
                    dead[i] = true;
                    changed = true;
                }
            }
        }
        dead
    }

    #[kani::proof]
    #[kani::unwind(7)]
    fn closure_matches_fixpoint() {
        let chain = any_chain();
        assert!(withdrawn(&chain)[..] == reference(&chain, None)[..]);
        let root: u8 = kani::any();
        kani::assume((root as usize) < N);
        assert!(withdrawn_if(&chain, root)[..] == reference(&chain, Some(root))[..]);
    }

    /// Withdrawing an observation never revives a record, never turns an
    /// unsupported decision into a supported one, and never unblocks a release.
    /// The hypothetical withdrawal equals appending a real withdrawal record,
    /// and an open gate is backed by live, applicable evidence.
    #[kani::proof]
    #[kani::unwind(7)]
    fn withdrawal_is_monotone() {
        let chain = any_chain();
        let root: u8 = kani::any();
        kani::assume((root as usize) < N);
        // Three decisions citing two, one and no records. Repeated citations
        // cover the remaining shapes.
        let cited2: [u8; 2] = kani::any();
        let cited1: [u8; 1] = kani::any();
        kani::assume(cited2.iter().chain(&cited1).all(|x| (*x as usize) < N));
        let ids: [u8; 3] = kani::any();
        let accept: [bool; 3] = kani::any();
        for id in ids {
            // Withdrawal targets an observation, and decisions are never
            // interpreted from one.
            kani::assume((id as usize) < N && id != root);
            kani::assume(chain[id as usize].source.is_none());
        }
        let cites: [&[u8]; 3] = [&cited2, &cited1, &[]];
        let decisions = [0, 1, 2].map(|k| Decision {
            id: ids[k],
            verdict: if accept[k] {
                Verdict::Accept
            } else {
                Verdict::Reject
            },
            cited: cites[k],
        });

        let before = withdrawn(&chain);
        let after = withdrawn_if(&chain, root);
        for i in 0..N {
            assert!(!before[i] || after[i]);
        }
        let mut appended = [BLANK; N + 1];
        appended[..N].copy_from_slice(&chain);
        appended[N] = Event {
            id: N as u8,
            retracts: Some(root),
            source: None,
        };
        assert!(withdrawn(&appended)[..N] == after[..]);

        let was = standing(&chain, &before, &decisions);
        let now = standing(&chain, &after, &decisions);
        for k in 0..3 {
            if supported(&chain, &after, decisions[k].cited) {
                assert!(supported(&chain, &before, decisions[k].cited));
            }
            if now[k] == Some(Status::Accept) {
                assert!(was[k] == Some(Status::Accept));
            }
        }
        // Each decision answers its own requirement, required or not, and any
        // decision or requirement may be waived. Whether a citation meets its
        // requirement does not depend on withdrawals.
        let required: [bool; 3] = kani::any();
        let applicable: [[bool; 2]; 3] = kani::any();
        let waived: [bool; 3] = kani::any();
        let waived_requirement: [bool; 3] = kani::any();
        let release = |dead: &[bool]| {
            gate(
                &chain,
                dead,
                &decisions,
                3,
                |k, r| k == r && required[r],
                |k, j| applicable[k][j],
                |k| waived[k],
                |r| waived_requirement[r] || !required[r],
            )
        };
        let now = release(&after);
        if now.open() {
            assert!(release(&before).open());
            // An open gate means every standing decision is accepted or waived,
            // and every required requirement not waived has an accepted
            // decision citing a live observation that meets it.
            for k in 0..3 {
                let s = now.statuses[k];
                assert!(s.is_none() || s == Some(Status::Accept) || waived[k]);
                if required[k] && !waived_requirement[k] {
                    let mut evidenced = false;
                    for (j, c) in decisions[k].cited.iter().enumerate() {
                        evidenced |= applicable[k][j] && live(&chain, &after, *c);
                    }
                    assert!(s == Some(Status::Accept) && evidenced);
                }
            }
        }
    }

    /// `Allowed` from models/Release.tla over grounds {"a", "b"}, transcribed
    /// literally. Ruling 0 is open, 1 accept, 2 reject; bit g is ground g.
    fn allowed(ruling: u8, cited: u8, withdrawn: u8, required: bool) -> bool {
        let live = cited & !withdrawn != 0;
        ruling != 2 && (cited == 0 || live) && (!required || (ruling == 1 && live))
    }

    /// One requirement that the single decision answers, every citation
    /// applicable, no concessions: the abstraction `Release.tla` models.
    fn model_gate(chain: &[Event<u8>; 5], decisions: &[Decision<u8>], required: bool) -> bool {
        let dead = withdrawn(chain);
        gate(
            chain,
            &dead,
            decisions,
            usize::from(required),
            |_, _| true,
            |_, _| true,
            |_| false,
            |_| false,
        )
        .open()
    }

    /// `gate`, the function `publish` calls, agrees with the model's `Allowed`
    /// on every abstract state the model can reach, without concessions or
    /// holds. Grounds become observations 0 and 1, the
    /// ruling becomes decision 2 and withdrawals become records 3 and 4.
    /// Absent records get ids nothing refers to.
    #[kani::proof]
    #[kani::unwind(7)]
    fn publishable_matches_model() {
        let ruling: u8 = kani::any();
        let observed: u8 = kani::any();
        let withdrawn_mask: u8 = kani::any();
        let cited_mask: u8 = kani::any();
        let required: bool = kani::any();
        kani::assume(ruling <= 2 && observed < 4);
        kani::assume(withdrawn_mask & !observed == 0 && cited_mask & !observed == 0);
        // Decide cites a subset of the observations; Reopen clears citations.
        kani::assume(ruling != 0 || cited_mask == 0);

        let mut chain = [BLANK; 5];
        for g in 0..2u8 {
            chain[g as usize].id = if observed & (1 << g) != 0 { g } else { 10 + g };
            chain[3 + g as usize] = Event {
                id: 3 + g,
                retracts: (withdrawn_mask & (1 << g) != 0).then_some(g),
                source: None,
            };
        }
        chain[2].id = if ruling == 0 { 12 } else { 2 };
        let verdict = if ruling == 1 {
            Verdict::Accept
        } else {
            Verdict::Reject
        };
        let decision = |cited| {
            [Decision {
                id: 2,
                verdict,
                cited,
            }]
        };
        let expected = allowed(ruling, cited_mask, withdrawn_mask, required);
        let actual = match (ruling, cited_mask) {
            (0, _) => model_gate(&chain, &[], required),
            (_, 0) => model_gate(&chain, &decision(&[]), required),
            (_, 1) => model_gate(&chain, &decision(&[0]), required),
            (_, 2) => model_gate(&chain, &decision(&[1]), required),
            _ => model_gate(&chain, &decision(&[0, 1]), required),
        };
        assert!(actual == expected);
    }
}
