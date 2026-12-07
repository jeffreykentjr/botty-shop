use super::*;
use botty_release::resolve::{self, Entry};
use botty_release::support::{self, Citation, Record, Requirement as Gated, Status};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Requirement {
    pub revision: String,
    pub camera: Option<String>,
    pub lighting: Option<String>,
    pub fit_plan: Option<String>,
    pub loaded: bool,
    pub approver_role: Option<String>,
    pub independent: bool,
}

#[derive(Debug, clap::Args, Serialize, Deserialize, JsonSchema, Default)]
pub struct ObservationContext {
    /// Revision of the requirement this method exercises, such as fit-2.
    #[arg(long)]
    pub requirement: Option<String>,
    /// Existing observation this interpretation relies on, such as night/garage-shot.
    #[arg(long)]
    pub source_observation: Option<String>,
    /// Fit report this observation reads, or the candidate whose report it reads, such as rally-v1.
    #[arg(long)]
    pub fit_report: Option<String>,
    /// Registered package load this observation saw, such as tour-clean.
    #[arg(long)]
    pub load_event: Option<String>,
    /// Stable reference in the artist's review tool, such as REVIEW-42.
    #[arg(long)]
    pub review_ref: Option<String>,
}

/// Review records with their references still given as ids: the record a
/// withdrawal names or a ruling supersedes, and the observation a record was
/// interpreted from.
pub(super) fn entries<'a>(history: &'a Map<Event>, chain: &'a [String]) -> Vec<Entry<'a>> {
    chain
        .iter()
        .map(|id| {
            let e = history.get(id);
            Entry {
                id: id.as_str(),
                retracts: e.and_then(Event::retracts),
                source: e.and_then(Event::source),
            }
        })
        .collect()
}

/// IDs of withdrawn or superseded records, including observations interpreted
/// from a withdrawn source, as the verified closure computes them.
pub(super) fn withdrawn(history: &Map<Event>, chain: &[String]) -> BTreeSet<String> {
    let dead = resolve::withdrawn_by_id(&entries(history, chain), None);
    chain
        .iter()
        .zip(dead)
        .filter(|(_, dead)| *dead)
        .map(|(id, _)| id.clone())
        .collect()
}

/// IDs of `root` and every observation interpreted from it, in chain order.
pub(super) fn derived(history: &Map<Event>, chain: &[String], root: &str) -> BTreeSet<String> {
    let entries = entries(history, chain);
    let hit = match resolve::position(&entries, root) {
        Some(p) => support::derived(&resolve::chain(&entries), p),
        None => vec![false; chain.len()],
    };
    chain
        .iter()
        .zip(hit)
        .filter(|(_, hit)| *hit)
        .map(|(id, _)| id.clone())
        .collect()
}

/// How a status reads in history, coverage and why.
pub(super) fn status_name(status: Status) -> &'static str {
    match status {
        Status::Accept => "accept",
        Status::Reject => "reject",
        Status::NeedsReview => "needs-review",
    }
}

/// One ruling as recorded: its id, its position in the chain, its verdict and
/// the observation ids it cites.
pub(super) struct Ruling<'a> {
    pub id: &'a str,
    pub position: usize,
    pub verdict: support::Verdict,
    pub cited: Vec<&'a str>,
}

/// One candidate's review chain resolved for the verified functions in
/// `botty_release::support`, which take positions where the ledger has ids.
pub(super) struct ReviewChain<'a> {
    entries: Vec<Entry<'a>>,
    records: Vec<Record>,
    /// Every ruling in chain order.
    pub rulings: Vec<Ruling<'a>>,
}

impl<'a> ReviewChain<'a> {
    pub(super) fn new(history: &'a Map<Event>, chain: &'a [String]) -> Result<Self> {
        let entries = entries(history, chain);
        let records = resolve::chain(&entries);
        let mut rulings = Vec::new();
        for (position, id) in chain.iter().enumerate() {
            let Some(e) = history.get(id).and_then(Event::ruling) else {
                continue;
            };
            let verdict = match e.verdict {
                Verdict::Accept => support::Verdict::Accept,
                Verdict::Reject => support::Verdict::Reject,
            };
            let cited = e.support.iter().map(String::as_str).collect();
            rulings.push(Ruling {
                id: id.as_str(),
                position,
                verdict,
                cited,
            });
        }
        Ok(Self {
            entries,
            records,
            rulings,
        })
    }

    /// The records the verified functions read.
    pub(super) fn records(&self) -> &[Record] {
        &self.records
    }

    /// The chain position a citation of `id` resolves to.
    pub(super) fn citation(&self, id: &str) -> usize {
        resolve::citation(&self.entries, id)
    }

    /// Withdrawn flags in chain order, after a hypothetical withdrawal of
    /// `root` if one is given.
    pub(super) fn dead(&self, root: Option<&str>) -> Vec<bool> {
        resolve::withdrawn_by_id(&self.entries, root)
    }

    /// Whether the record `id` is in the chain and not withdrawn.
    pub(super) fn live(&self, dead: &[bool], id: &str) -> bool {
        resolve::cited_live(&self.entries, dead, id)
    }

    /// Records derived from `root`, in chain order.
    pub(super) fn derived(&self, root: &str) -> Vec<bool> {
        match resolve::position(&self.entries, root) {
            Some(p) => support::derived(&self.records, p),
            None => vec![false; self.records.len()],
        }
    }

    /// The rulings as the gate reads them. `scope(k)` numbers ruling `k`'s
    /// requirement, `applicable(k, j)` says whether its `j`th citation meets
    /// that requirement, and `waived(k)` whether a concession waives it.
    pub(super) fn decisions(
        &self,
        scope: impl Fn(usize) -> usize,
        applicable: impl Fn(usize, usize) -> bool,
        waived: impl Fn(usize) -> bool,
    ) -> Vec<support::Decision> {
        self.rulings
            .iter()
            .enumerate()
            .map(|(k, r)| support::Decision {
                record: r.position,
                scope: scope(k),
                verdict: r.verdict,
                cited: r
                    .cited
                    .iter()
                    .enumerate()
                    .map(|(j, c)| Citation {
                        record: self.citation(c),
                        applicable: applicable(k, j),
                    })
                    .collect(),
                waived: waived(k),
            })
            .collect()
    }

    /// Status of each ruling: `None` once withdrawn or superseded.
    pub(super) fn standing(&self, dead: &[bool]) -> Vec<Option<Status>> {
        support::standing(dead, &self.decisions(|_| 0, |_, _| false, |_| false))
    }
}

/// One candidate's release gate as `botty_release::support::gate` computed
/// it, with ids and requirement names in place of indices.
pub(super) struct EvidenceGate {
    /// Each decision in chain order; `None` once withdrawn or superseded.
    pub statuses: Vec<(String, Option<Status>)>,
    pub blocking: Vec<String>,
    pub missing: Vec<String>,
    /// Every gated requirement and every requirement a decision answers.
    pub covered: Map<bool>,
    /// Cited (decision, observation) pairs that meet the decision's requirement.
    pub applicable: BTreeSet<(String, String)>,
    pub open: bool,
}

/// The verified gate's inputs for one review, with names beside indices.
struct GateInputs<'h> {
    review: ReviewChain<'h>,
    decisions: Vec<support::Decision>,
    requirements: Vec<Gated>,
    /// Gated requirement names, numbered as `requirements`.
    required: Vec<String>,
    /// Every requirement name the decisions are numbered by.
    names: Vec<String>,
    applicable: BTreeSet<(String, String)>,
}

impl GateInputs<'_> {
    /// The gate's result with ids and requirement names in place of indices.
    fn named(self, dead: &[bool], gate: support::Gate) -> EvidenceGate {
        let rulings = &self.review.rulings;
        EvidenceGate {
            open: gate.open,
            statuses: rulings
                .iter()
                .zip(&gate.statuses)
                .map(|(r, s)| (r.id.to_owned(), *s))
                .collect(),
            blocking: rulings
                .iter()
                .zip(&gate.blocking)
                .filter(|(_, blocks)| **blocks)
                .map(|(r, _)| r.id.to_owned())
                .collect(),
            missing: self
                .required
                .iter()
                .zip(&gate.missing)
                .filter(|(_, missing)| **missing)
                .map(|(name, _)| name.clone())
                .collect(),
            covered: self
                .names
                .iter()
                .enumerate()
                .map(|(scope, name)| (name.clone(), support::covered(dead, &self.decisions, scope)))
                .collect(),
            applicable: self.applicable,
        }
    }
}

/// A release record replayed on its frozen review by the verified
/// `support::replay`.
pub(super) struct RecordReplay {
    /// The gate on the frozen review.
    pub gate: EvidenceGate,
    /// Each decision on the frozen chain: its id, the status the record
    /// stores for it and whether that is the status the gate gives.
    pub rows: Vec<(String, Option<Status>, bool)>,
    /// Decisions the record stores that are not on the frozen chain.
    pub unknown: Vec<String>,
    /// Every stored status matches, nothing extra is stored and the gate opens.
    pub replays: bool,
}

/// Requirements publication gates on: required inspections and every requirement rule.
pub(super) fn gated(policy: &ReleasePolicy) -> Vec<String> {
    policy
        .required
        .iter()
        .chain(policy.requirements.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect()
}

impl Session {
    pub(super) fn context(
        &self,
        candidate: &str,
        scope: &str,
        ctx: &ObservationContext,
    ) -> Result<Value> {
        if let Some(id) = &ctx.fit_report {
            let r = self.record("fit-reports", id)?;
            ensure!(
                r["candidate"] == candidate && r["scope"] == scope,
                "Fit report {} measures {} on {}, not {scope} on {}",
                self.display(id),
                r["scope"].as_str().unwrap_or("?"),
                self.display(r["candidate"].as_str().unwrap_or("?")),
                self.display(candidate)
            );
        }
        if let Some(id) = &ctx.load_event {
            let r = self.record("loads", id)?;
            ensure!(
                r["selected_sha256"] == self.candidate(candidate)?["file"]["sha256"],
                "Observed build loaded different bytes"
            );
        }
        if let Some(id) = &ctx.source_observation {
            let (order, all) = self.events(candidate)?;
            ensure!(
                all.get(id).is_some_and(|x| x.observation().is_some())
                    && !withdrawn(&all, &order).contains(id),
                "Source observation is missing or withdrawn"
            );
        }
        Ok(serde_json::to_value(ctx)?)
    }

    pub(super) fn covered(
        &self,
        policy: &ReleasePolicy,
        scope: &str,
        author: &str,
        support: &[String],
        h: &History,
    ) -> Result<bool> {
        Ok(self
            .acceptance_gaps(policy, scope, author, support, h)?
            .is_empty())
    }

    /// Why an accept by `author` citing `support` would not meet the policy's
    /// requirement on `scope`: empty when it would.
    pub(super) fn acceptance_gaps(
        &self,
        policy: &ReleasePolicy,
        scope: &str,
        author: &str,
        support: &[String],
        h: &History,
    ) -> Result<Vec<String>> {
        let Some(rule) = policy.requirements.get(scope) else {
            return Ok(Vec::new());
        };
        ensure!(
            !rule.revision.trim().is_empty(),
            "Requirement needs a revision"
        );
        let mut gaps = Vec::new();
        if let Some(role) = &rule.approver_role
            && !policy.roles.get(author).is_some_and(|r| r.contains(role))
        {
            gaps.push(format!("{author} lacks the {role} role"));
        }
        let events = &h.records;
        let dead = withdrawn(events, &h.order);
        let text = |v: Option<&str>| v.unwrap_or("none").to_owned();
        let mut cited = Vec::new();
        for id in support {
            let Some(event) = events.get(id) else {
                continue;
            };
            let mut why = Vec::new();
            if dead.contains(id) {
                why.push("withdrawn".to_owned());
            }
            if event.scope() != Some(scope) {
                why.push(format!("observes {}", text(event.scope())));
            }
            let Some(e) = event.observation() else {
                why.push(format!("is a {}, not an observation", event.kind()));
                cited.push(format!("{}: {}", self.display(id), why.join("; ")));
                continue;
            };
            if e.requirement.as_deref() != Some(rule.revision.as_str()) {
                why.push(format!(
                    "requirement {}, needs {}",
                    text(e.requirement.as_deref()),
                    rule.revision
                ));
            }
            if rule.loaded && e.load_event.is_none() {
                why.push("not an observation of a packaged load".to_owned());
            }
            let mut source = e;
            loop {
                let derived = !std::ptr::eq(source, e);
                let from = if derived { " in its source" } else { "" };
                if rule.independent && source.observer == author {
                    why.push(format!(
                        "observed{from} by {author}, who may not approve it"
                    ));
                }
                if let Some(camera) = &rule.camera
                    && source.camera.as_ref() != Some(camera)
                {
                    why.push(format!(
                        "camera {}{from}, needs {camera}",
                        text(source.camera.as_deref())
                    ));
                }
                if let Some(light) = &rule.lighting
                    && source.lighting.as_ref() != Some(light)
                {
                    why.push(format!(
                        "lighting {}{from}, needs {light}",
                        text(source.lighting.as_deref())
                    ));
                }
                match source
                    .source_observation
                    .as_deref()
                    .and_then(|key| events.get(key))
                    .and_then(Event::observation)
                {
                    Some(parent) => source = parent,
                    None => break,
                }
            }
            if let Some(plan) = &rule.fit_plan {
                match e.fit_report.as_deref() {
                    None => why.push(format!("no fit report against {plan}")),
                    Some(report_id) => {
                        let report = self.record("fit-reports", report_id)?;
                        if report["plan"] != *plan || report["status"] != "pass" {
                            why.push(format!("its fit report is not a pass against {plan}"));
                        }
                    }
                }
            }
            if why.is_empty() {
                cited.clear();
                break;
            }
            cited.push(format!("{}: {}", self.display(id), why.join("; ")));
        }
        if support.is_empty() {
            cited.push("no observation cited".to_owned());
        }
        gaps.extend(cited);
        Ok(gaps)
    }

    /// What the verified gate reads for one candidate's review: its chain
    /// resolved to positions, its decisions and its gated requirements, with
    /// requirement names and ids kept beside the indices.
    fn gate_inputs<'h>(
        &self,
        policy: &ReleasePolicy,
        h: &'h History,
        waivers: &[Value],
    ) -> Result<GateInputs<'h>> {
        let events = &h.records;
        let review = ReviewChain::new(events, &h.order)?;
        let scopes: Vec<&str> = review
            .rulings
            .iter()
            .map(|r| events[r.id].scope().unwrap_or(""))
            .collect();
        let mut applicable = Vec::new();
        for (r, scope) in review.rulings.iter().zip(&scopes) {
            let author = events[r.id].by().unwrap_or("");
            let mut row = Vec::new();
            for c in &r.cited {
                // Evidence is an observation of the requirement the ruling
                // answers, whether or not the policy adds a rule for it.
                let observes = events
                    .get(*c)
                    .and_then(Event::observation)
                    .is_some_and(|o| o.scope == **scope);
                row.push(observes && self.covered(policy, scope, author, &[c.to_string()], h)?);
            }
            applicable.push(row);
        }
        let required = gated(policy);
        // Requirements are numbered with the gated ones first, then any other
        // scope a ruling answers.
        let mut names: Vec<String> = required.clone();
        for scope in &scopes {
            if !names.iter().any(|n| n == scope) {
                names.push(scope.to_string());
            }
        }
        let number = |scope: &str| names.iter().position(|n| n == scope).unwrap_or(names.len());
        let decisions = review.decisions(
            |k| number(scopes[k]),
            |k, j| applicable[k][j],
            |k| waivers.iter().any(|w| w["ruling"] == review.rulings[k].id),
        );
        let requirements: Vec<Gated> = required
            .iter()
            .enumerate()
            .map(|(scope, name)| Gated {
                scope,
                waived: waivers.iter().any(|w| w["scope"] == name.as_str()),
            })
            .collect();
        let mut usable = BTreeSet::new();
        for (k, r) in review.rulings.iter().enumerate() {
            for (j, c) in r.cited.iter().enumerate() {
                if applicable[k][j] {
                    usable.insert((r.id.to_owned(), c.to_string()));
                }
            }
        }
        Ok(GateInputs {
            review,
            decisions,
            requirements,
            required,
            names,
            applicable: usable,
        })
    }

    /// The release gate for one candidate, computed by the verified
    /// `botty_release::support::gate` from its review chain, optionally after
    /// a hypothetical withdrawal of one record. `publish`, `coverage` and
    /// `why` all read it.
    pub(super) fn evidence_gate(
        &self,
        policy: &ReleasePolicy,
        h: &History,
        waivers: &[Value],
        withdraw: Option<&str>,
    ) -> Result<EvidenceGate> {
        let inputs = self.gate_inputs(policy, h, waivers)?;
        let dead = inputs.review.dead(withdraw);
        let gate = support::gate(&dead, &inputs.decisions, &inputs.requirements);
        Ok(inputs.named(&dead, gate))
    }

    /// Replay a release record on the review it froze with the verified
    /// `botty_release::support::replay`: the gate on the frozen chain, and
    /// whether the record stores exactly the status the gate gives each
    /// decision. A stored decision the frozen review never made is reported
    /// beside it.
    pub(super) fn replay_record(
        &self,
        release: &ReleaseRecord,
        policy: &ReleasePolicy,
        h: &History,
        waivers: &[Value],
    ) -> Result<RecordReplay> {
        let inputs = self.gate_inputs(policy, h, waivers)?;
        let recorded: Vec<Option<Status>> = inputs
            .review
            .rulings
            .iter()
            .map(|r| release.status_of(r.id).map(Status::from))
            .collect();
        let replay = support::replay(
            inputs.review.records(),
            &inputs.decisions,
            &inputs.requirements,
            &recorded,
        );
        let unknown: Vec<String> = release
            .dispositions
            .iter()
            .filter(|d| !inputs.review.rulings.iter().any(|r| r.id == d.id))
            .map(|d| d.id.clone())
            .collect();
        let dead = inputs.review.dead(None);
        let rows = inputs
            .review
            .rulings
            .iter()
            .zip(&recorded)
            .zip(&replay.matches)
            .map(|((r, then), ok)| (r.id.to_owned(), *then, *ok))
            .collect();
        let replays = replay.replays && unknown.is_empty();
        let gate = inputs.named(&dead, replay.gate);
        Ok(RecordReplay {
            gate,
            rows,
            unknown,
            replays,
        })
    }

    pub(super) fn coverage(&self, policy: &ReleasePolicy, h: &History) -> Result<Value> {
        let gate = self.evidence_gate(policy, h, &[], None)?;
        let mut scopes = Vec::new();
        for scope in gated(policy) {
            scopes.push(self.scope_coverage(h, &scope, &gate, policy)?);
        }
        Ok(json!({"candidate":h.candidate,"scopes":scopes}))
    }

    /// Classify every observation cited by the current decisions on one scope.
    fn scope_coverage(
        &self,
        h: &History,
        scope: &str,
        gate: &EvidenceGate,
        policy: &ReleasePolicy,
    ) -> Result<Value> {
        let events = &h.records;
        let dead = withdrawn(events, &h.order);
        let mut grounds = Vec::new();
        for ruling in h.current.iter().filter(|r| r.scope == scope) {
            let ruling_id = ruling.id.as_str();
            let cited = events
                .get(ruling_id)
                .and_then(Event::ruling)
                .map(|r| r.support.clone())
                .unwrap_or_default();
            for id in cited {
                let e = events.get(&id).and_then(Event::observation);
                let state = if dead.contains(&id) {
                    "withdrawn"
                } else if ruling.status != records::Standing::Accept {
                    "requires acceptance"
                } else if gate
                    .applicable
                    .contains(&(ruling_id.to_owned(), id.clone()))
                {
                    "applicable"
                } else {
                    "outside requirement"
                };
                let field =
                    |f: fn(&records::Observation) -> &Option<String>| e.and_then(|o| f(o).clone());
                let source = field(|o| &o.source_observation);
                let source_handle = source.as_deref().map(|s| self.display(s));
                grounds.push(json!({"observation":id,"handle":self.display(&id),"ruling":ruling_id,"status":state,
                    "requirement":field(|o| &o.requirement),"lighting":field(|o| &o.lighting),"camera":field(|o| &o.camera),
                    "fit_report":field(|o| &o.fit_report),"load_event":field(|o| &o.load_event),"source":source,"source_handle":source_handle}));
            }
        }
        let covered = gate.covered.get(scope).copied().unwrap_or(false);
        Ok(
            json!({"scope":scope,"requirement":policy.requirements.get(scope),"status":if covered{"covered"}else{"uncovered"},"grounds":grounds}),
        )
    }

    /// Explain one requirement on a candidate: each current decision, the cited
    /// evidence still live, and what withdrawing each live citation would flip.
    /// The gate here is the evidence half of publication: standing decisions
    /// and required inspections, before holds and concessions. At release, an
    /// edition is explained as its release record froze it: under the policy
    /// in force, over the review it saw, with its concessions as waivers.
    pub(super) fn why(&self, subject: &str, requirement: &str, at_release: bool) -> Result<Value> {
        let edition = match self.db.get("editions", subject)? {
            Some(bytes) => Some(self.release_from(subject, &bytes)?),
            None => None,
        };
        let candidate = match &edition {
            Some(release) => release.candidate.as_str(),
            None => subject,
        };
        self.scope(candidate, requirement)?;
        let (policy, h, waivers) = match &edition {
            Some(release) if at_release => self.frozen_review(release)?,
            None if at_release => refuse!(
                "not-released",
                json!({"handle": subject}),
                "--at-release explains an edition, not a candidate"
            ),
            _ => (self.catalog()?.policy, self.history(candidate)?, Vec::new()),
        };
        let events = &h.records;
        let chain = &h.order;
        let review = ReviewChain::new(events, chain)?;
        let now = self.evidence_gate(&policy, &h, &waivers, None)?;
        let dead = review.dead(None);
        let covered = |gate: &EvidenceGate| gate.covered.get(requirement).copied().unwrap_or(false);
        let mut released = Vec::new();
        for name in self.db.keys("editions")? {
            let release = self.release(&name)?;
            if release.candidate == candidate {
                released.push(release);
            }
        }
        let mut rows = Vec::new();
        for (d, (_, status)) in review.rulings.iter().zip(&now.statuses) {
            let Some(status) = status else { continue };
            if events[d.id].scope() != Some(requirement) {
                continue;
            }
            let mut support = Vec::new();
            for c in &d.cited {
                let live = review.live(&dead, c);
                let dependents: Vec<&str> = chain
                    .iter()
                    .zip(review.derived(c))
                    .filter(|(id, hit)| *hit && id.as_str() != *c)
                    .map(|(id, _)| id.as_str())
                    .collect();
                let mut flips = Value::Null;
                if live {
                    flips = self.if_withdrawn(&policy, &h, &waivers, &now, c, &released)?;
                    flips["requirement_covered"] = json!(
                        !flips["uncovered"]
                            .as_array()
                            .is_some_and(|u| u.contains(&json!(requirement)))
                            && covered(&now)
                    );
                }
                let cited = events.get(*c).and_then(Event::observation);
                let fit_report = cited.and_then(|o| o.fit_report.clone());
                let mut failed = Value::Null;
                if let Some(report) = fit_report.as_deref() {
                    let r = self.record("fit-reports", report)?;
                    failed = json!(
                        r["findings"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|f| f["status"] == "fail")
                            .collect::<Vec<_>>()
                    );
                }
                support.push(json!({"observation":c,"handle":self.display(c),"live":live,
                    "applicable":now.applicable.contains(&(d.id.to_owned(), c.to_string())),
                    "note":cited.map(|o| &o.note),"fit_report":fit_report,"failed":failed,
                    "source":cited.and_then(|o| o.source_observation.as_ref()),"dependents":dependents,"if_withdrawn":flips}));
            }
            let ruling = events[d.id].ruling();
            rows.push(json!({"decision":d.id,"handle":self.display(d.id),"status":status_name(*status),"verdict":ruling.map(|r| r.verdict),"author":ruling.map(|r| &r.author),
                "note":ruling.map(|r| &r.note),
                "live_support":d.cited.iter().filter(|c| review.live(&dead, c)).collect::<Vec<_>>(),
                "cited":support}));
        }
        let mut explained = json!({"candidate":candidate,"requirement":requirement,
            "required":gated(&policy).iter().any(|s| s == requirement),
            "covered":covered(&now),"evidence_gate_open":now.open,
            "decisions":rows});
        if let Some(release) = edition.filter(|_| at_release) {
            explained["at_release"] =
                json!({"edition":release.edition,"receipt_id":release.receipt_id});
        }
        Ok(explained)
    }

    /// What withdrawing one live observation would change on a candidate's
    /// review: the decisions that flip, the requirements left uncovered, the
    /// evidence gate, and the released editions whose decisions flip.
    pub(super) fn if_withdrawn(
        &self,
        policy: &ReleasePolicy,
        h: &History,
        waivers: &[Value],
        now: &EvidenceGate,
        observation: &str,
        released: &[ReleaseRecord],
    ) -> Result<Value> {
        let after = self.evidence_gate(policy, h, waivers, Some(observation))?;
        let changed: Vec<_> = now
            .statuses
            .iter()
            .zip(&after.statuses)
            .filter(|(a, b)| a.1 != b.1)
            .map(|((id, a), (_, b))| {
                json!({"decision":id,"handle":self.display(id),"scope":h.scope(id),
                "from":a.map(status_name),"to":b.map(status_name).unwrap_or("withdrawn")})
            })
            .collect();
        let uncovered: Vec<&String> = now
            .covered
            .iter()
            .filter(|(scope, was)| **was && !after.covered.get(*scope).copied().unwrap_or(false))
            .map(|(scope, _)| scope)
            .collect();
        let editions: Vec<_> = released
            .iter()
            .filter(|r| {
                r.dispositions
                    .iter()
                    .any(|x| changed.iter().any(|f| f["decision"] == x.id.as_str()))
            })
            .map(|r| r.edition.clone())
            .collect();
        Ok(json!({"decisions":changed,"uncovered":uncovered,
            "evidence_gate_open":after.open,"editions":editions}))
    }

    pub(super) fn open_ncr(
        &self,
        name: &str,
        report: &str,
        characteristic: &str,
        reason: &str,
    ) -> Result<Value> {
        slug(name)?;
        let r = self.record("fit-reports", report)?;
        ensure!(
            r["findings"].as_array().is_some_and(|fs| fs
                .iter()
                .any(|f| f["characteristic"] == characteristic && f["status"] == "fail")),
            "Expected failed characteristic"
        );
        ensure!(!reason.trim().is_empty(), "Missing nonconformance reason");
        self.save("nonconformances",name,json!({"ncr":name,"candidate":r["candidate"],"report":report,"plan":r["plan"],"characteristic":characteristic,"reason":reason}))
    }

    fn ancestry(&self, subject: &str) -> Result<Vec<String>> {
        let mut path = Vec::new();
        let mut next = Some(subject.to_owned());
        while let Some(id) = next {
            ensure!(!path.contains(&id), "Invalid baseline cycle");
            next = self.candidate(&id)?["work_order"]["baseline"]
                .as_str()
                .map(str::to_owned);
            path.push(id);
        }
        Ok(path)
    }

    pub(super) fn repair(&self, name: &str, report: &str, instruction: &str) -> Result<Value> {
        let d = self.record("nonconformances", name)?;
        let r = self.record("fit-reports", report)?;
        let fixed = r["candidate"].as_str().context("Missing repair subject")?;
        let source = self.record(
            "fit-samples",
            r["sample"].as_str().context("Missing sample")?,
        )?;
        ensure!(
            !instruction.trim().is_empty()
                && source["source"] == fixed
                && d["candidate"] != fixed
                && r["status"] == "pass"
                && r["plan"] == d["plan"],
            "Repair needs instructions and a fresh passing reinspection"
        );
        ensure!(
            self.ancestry(fixed)?.iter().any(|x| d["candidate"] == *x),
            "Repair baseline must trace to the nonconforming candidate"
        );
        self.save(
            "repairs",
            &digest(&encoded(&(name, fixed))?),
            json!({"ncr":name,"candidate":fixed,"report":report,"instruction":instruction}),
        )
    }

    pub(super) fn holds(&self, candidate: &str) -> Result<Vec<Value>> {
        let mut holds = Vec::new();
        let line = self.ancestry(candidate)?;
        for id in line {
            for ncr in self.related("nonconformances", "candidate", &id)? {
                let name = ncr["ncr"].as_str().context("Missing nonconformance name")?;
                // Each new descendant must retain applicable fit evidence or be reinspected.
                if self
                    .db
                    .get("repairs", &digest(&encoded(&(name, candidate))?))?
                    .is_none()
                {
                    holds.push(ncr);
                }
            }
        }
        Ok(holds)
    }
}

#[derive(Debug, Clone, clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Concession {
    /// The open nonconformance, such as tight-arches.
    pub(super) ncr: String,
    /// Who grants it; must be the signer, such as lea.
    author: String,
    /// Why, such as "Static garage preview".
    reason: String,
    /// The held candidate: defaults to the nonconformance's own; name a descendant to cover it.
    #[arg(long)]
    pub(super) candidate: Option<String>,
    /// Content pack, such as preview.
    #[arg(long)]
    pack: String,
    /// Platform, such as desktop.
    #[arg(long)]
    platform: String,
    /// First game build in the range, such as 4.
    #[arg(long)]
    first: u64,
    /// Last game build in the range, inclusive, such as 5.
    #[arg(long)]
    last: u64,
}

impl Session {
    pub(super) fn concession(&self, grant: Concession) -> Result<Value> {
        slug(&grant.pack)?;
        slug(&grant.platform)?;
        ensure!(
            grant.first <= grant.last && !grant.reason.trim().is_empty(),
            "Invalid concession range or reason"
        );
        let ncr = self.record("nonconformances", &grant.ncr)?;
        let candidate = grant.candidate.clone().context("Missing candidate")?;
        ensure!(
            self.holds(&candidate)?.contains(&ncr),
            "Nonconformance {} is not open on {}",
            grant.ncr,
            self.display(&candidate)
        );
        let report = self.record(
            "fit-reports",
            ncr["report"]
                .as_str()
                .context("Missing nonconformance report")?,
        )?;
        let scope = report["scope"]
            .as_str()
            .context("Missing nonconformance scope")?;
        let policy = self.catalog()?.policy;
        let Some(role) = policy.concessions.get(scope) else {
            return Err(crate::refusal::refusal(
                "lacks-authority",
                format!(
                    "No concession authority for {scope}: the policy names no role that may grant one"
                ),
                json!({"scope": scope}),
            ));
        };
        crate::refusal::refuse_unless!(
            policy
                .roles
                .get(&grant.author)
                .is_some_and(|roles| roles.contains(role)),
            "lacks-authority",
            json!({"scope": scope, "author": grant.author, "role": role}),
            "{} lacks concession authority: {scope} needs the {role} role",
            grant.author
        );
        let h = self.history(&candidate)?;
        let ruling = h
            .current
            .iter()
            .find(|r| r.scope == scope && r.status == records::Standing::Reject)
            .context("Concession needs a current rejected ruling")?;
        let cites_report = h.records[&ruling.id].ruling().is_some_and(|d| {
            d.support.iter().any(|id| {
                h.records
                    .get(id)
                    .and_then(Event::observation)
                    .is_some_and(|o| o.fit_report.as_deref() == ncr["report"].as_str())
            })
        });
        ensure!(
            cites_report,
            "Rejected ruling must cite the nonconformance report"
        );
        let mut row = serde_json::to_value(&grant)?;
        row["scope"] = json!(scope);
        row["ruling"] = json!(ruling.id);
        row["policy"] = json!(digest(&encoded(&policy)?));
        self.save("concessions", &digest(&encoded(&row)?), row)
    }

    pub(super) fn effective_concessions(
        &self,
        candidate: &str,
        target: Option<&Value>,
        policy: &ReleasePolicy,
        h: &History,
        holds: &[Value],
    ) -> Result<Vec<Value>> {
        let Some(t) = target else {
            return Ok(Vec::new());
        };
        let build = t["build"].as_u64().context("Missing build")?;
        let policy_id = digest(&encoded(policy)?);
        let mut active = Vec::new();
        for grant in self.related("concessions", "candidate", candidate)? {
            let first = grant["first"].as_u64().context("Missing first build")?;
            let last = grant["last"].as_u64().context("Missing last build")?;
            if support::concession_in_effect(
                grant["policy"] == policy_id,
                grant["pack"] == t["pack"] && grant["platform"] == t["platform"],
                first,
                last,
                build,
            ) && holds.iter().any(|d| d["ncr"] == grant["ncr"])
                && h.current.iter().any(|r| {
                    grant["ruling"] == r.id.as_str() && r.status == records::Standing::Reject
                })
            {
                active.push(grant);
            }
        }
        Ok(active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::{Observation, Ruling as RulingRecord};

    fn observation(scope: &str) -> Event {
        Event::Observation(Box::new(Observation {
            candidate: "k".into(),
            parent: String::new(),
            recorded_unix_ms: 0,
            scope: scope.into(),
            observer: "u".into(),
            depends_on: vec![],
            method: "m".into(),
            engine: None,
            camera: None,
            lighting: None,
            note: String::new(),
            attachment: None,
            label: None,
            requirement: None,
            source_observation: None,
            fit_report: None,
            load_event: None,
            review_ref: None,
        }))
    }

    fn acceptance(scope: &str, support: &[&str]) -> Event {
        Event::Ruling(RulingRecord {
            candidate: "k".into(),
            parent: String::new(),
            recorded_unix_ms: 0,
            scope: scope.into(),
            author: "u".into(),
            verdict: Verdict::Accept,
            note: String::new(),
            support: support.iter().map(|s| s.to_string()).collect(),
            supersedes: None,
            label: None,
        })
    }

    /// `s` is required and has no rule, as `WheelFL.fit` and `car.engine`
    /// are in kit/botty.json. Its only acceptance opens the gate when it
    /// cites an observation of `s`, and never when it cites an observation
    /// of another requirement or a ruling.
    #[test]
    fn a_requirement_without_a_rule_needs_its_own_observation() {
        let dir = tempfile::tempdir().unwrap();
        let session = Session {
            root: dir.path().into(),
            db: Ledger::open(dir.path(), None).unwrap(),
            catalog: OnceCell::new(),
            shown_cache: Default::default(),
            adapter: Default::default(),
        };
        let mut policy = ReleasePolicy::default();
        policy.required.insert("s".into());
        let mut opened = Vec::new();
        for cited in [observation("t"), acceptance("t", &[]), observation("s")] {
            let order = vec!["a".to_owned(), "b".to_owned()];
            let records: Map<Event> = [
                ("a".to_owned(), cited),
                ("b".to_owned(), acceptance("s", &["a"])),
            ]
            .into();
            let history = History {
                candidate: "k".into(),
                bom: Value::Null,
                order,
                records,
                current: vec![],
                blockers: vec![],
            };
            let gate = session.evidence_gate(&policy, &history, &[], None).unwrap();
            opened.push(gate.open);
        }
        assert_eq!(opened, [false, false, true]);
    }
}
