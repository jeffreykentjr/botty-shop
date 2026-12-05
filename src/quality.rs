use super::*;
use botty_release::resolve::{self, Entry};
use botty_release::support::{self, Citation, Record, Requirement as Gated, Status};

#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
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
    /// Revision of the requirement this method exercises.
    #[arg(long)]
    pub requirement: Option<String>,
    /// Existing observation this interpretation relies on.
    #[arg(long)]
    pub source_observation: Option<String>,
    /// Retained inspection report.
    #[arg(long)]
    pub fit_report: Option<String>,
    /// Observed load event.
    #[arg(long)]
    pub load_event: Option<String>,
    /// Stable reference in the artist's review tool.
    #[arg(long)]
    pub review_ref: Option<String>,
}

/// Review records with their references still given as ids: the record a
/// withdrawal names or a ruling supersedes, and the observation a record was
/// interpreted from.
pub(super) fn entries<'a>(history: &'a Map<Value>, chain: &'a [String]) -> Vec<Entry<&'a str>> {
    chain
        .iter()
        .map(|id| {
            let e = &history[id];
            Entry {
                id: id.as_str(),
                retracts: e["withdraws"].as_str().or(e["supersedes"].as_str()),
                source: e["source_observation"].as_str(),
            }
        })
        .collect()
}

/// IDs of withdrawn or superseded records, including observations interpreted
/// from a withdrawn source, as the verified closure computes them.
pub(super) fn withdrawn(history: &Map<Value>, chain: &[String]) -> BTreeSet<String> {
    let dead = support::withdrawn(&resolve::chain(&entries(history, chain)), None);
    chain
        .iter()
        .zip(dead)
        .filter(|(_, dead)| *dead)
        .map(|(id, _)| id.clone())
        .collect()
}

/// IDs of `root` and every observation interpreted from it, in chain order.
pub(super) fn derived(history: &Map<Value>, chain: &[String], root: &str) -> BTreeSet<String> {
    let entries = entries(history, chain);
    let hit = match resolve::position(&entries, &root) {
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
    entries: Vec<Entry<&'a str>>,
    records: Vec<Record>,
    /// Every ruling in chain order.
    pub rulings: Vec<Ruling<'a>>,
}

impl<'a> ReviewChain<'a> {
    pub(super) fn new(history: &'a Map<Value>, chain: &'a [String]) -> Result<Self> {
        let entries = entries(history, chain);
        let records = resolve::chain(&entries);
        let mut rulings = Vec::new();
        for (position, id) in chain.iter().enumerate() {
            let e = &history[id];
            if e["type"] != "ruling" {
                continue;
            }
            let verdict = match e["verdict"].as_str() {
                Some("accept") => support::Verdict::Accept,
                Some("reject") => support::Verdict::Reject,
                _ => anyhow::bail!("Invalid verdict on {id}"),
            };
            let cited = e["support"]
                .as_array()
                .context("Invalid supports")?
                .iter()
                .map(|s| s.as_str().context("Invalid support"))
                .collect::<Result<_>>()?;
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
        resolve::citation(&self.entries, &id)
    }

    /// Withdrawn flags in chain order, after a hypothetical withdrawal of
    /// `root` if one is given.
    pub(super) fn dead(&self, root: Option<&str>) -> Vec<bool> {
        let root = root.and_then(|r| resolve::position(&self.entries, &r));
        support::withdrawn(&self.records, root)
    }

    /// Whether the record `id` is in the chain and not withdrawn.
    pub(super) fn live(&self, dead: &[bool], id: &str) -> bool {
        support::is_live(dead, self.citation(id))
    }

    /// Records derived from `root`, in chain order.
    pub(super) fn derived(&self, root: &str) -> Vec<bool> {
        match resolve::position(&self.entries, &root) {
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
                all.get(id).is_some_and(|x| x["type"] == "observation")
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
        h: &Value,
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
        h: &Value,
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
        let events: Map<Value> = serde_json::from_value(h["records"].clone())?;
        let order: Vec<String> = serde_json::from_value(h["order"].clone())?;
        let dead = withdrawn(&events, &order);
        let text = |v: &Value| v.as_str().unwrap_or("none").to_owned();
        let mut cited = Vec::new();
        for id in support {
            let Some(e) = events.get(id) else { continue };
            let mut why = Vec::new();
            if dead.contains(id) {
                why.push("withdrawn".to_owned());
            }
            if e["scope"] != scope {
                why.push(format!("observes {}", text(&e["scope"])));
            }
            if e["requirement"] != rule.revision {
                why.push(format!(
                    "requirement {}, needs {}",
                    text(&e["requirement"]),
                    rule.revision
                ));
            }
            if rule.loaded && e["load_event"].is_null() {
                why.push("not an observation of a packaged load".to_owned());
            }
            let mut source = e;
            loop {
                let derived = !std::ptr::eq(source, e);
                let from = if derived { " in its source" } else { "" };
                if rule.independent && source["observer"] == author {
                    why.push(format!(
                        "observed{from} by {author}, who may not approve it"
                    ));
                }
                if let Some(camera) = &rule.camera
                    && source["camera"] != *camera
                {
                    why.push(format!(
                        "camera {}{from}, needs {camera}",
                        text(&source["camera"])
                    ));
                }
                if let Some(light) = &rule.lighting
                    && source["lighting"] != *light
                {
                    why.push(format!(
                        "lighting {}{from}, needs {light}",
                        text(&source["lighting"])
                    ));
                }
                match source["source_observation"]
                    .as_str()
                    .and_then(|key| events.get(key))
                {
                    Some(parent) => source = parent,
                    None => break,
                }
            }
            if let Some(plan) = &rule.fit_plan {
                match e["fit_report"].as_str() {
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

    /// The release gate for one candidate, computed by the verified
    /// `botty_release::support::gate` from its review chain, optionally after
    /// a hypothetical withdrawal of one record. `publish`, `coverage` and
    /// `why` all read it.
    pub(super) fn evidence_gate(
        &self,
        policy: &ReleasePolicy,
        h: &Value,
        waivers: &[Value],
        withdraw: Option<&str>,
    ) -> Result<EvidenceGate> {
        let events: Map<Value> = serde_json::from_value(h["records"].clone())?;
        let chain: Vec<String> = serde_json::from_value(h["order"].clone())?;
        let review = ReviewChain::new(&events, &chain)?;
        let rulings = &review.rulings;
        let scopes: Vec<&str> = rulings
            .iter()
            .map(|r| events[r.id]["scope"].as_str().unwrap_or(""))
            .collect();
        let mut applicable = Vec::new();
        for (r, scope) in rulings.iter().zip(&scopes) {
            let author = events[r.id]["author"].as_str().unwrap_or("");
            let mut row = Vec::new();
            for c in &r.cited {
                row.push(self.covered(policy, scope, author, &[c.to_string()], h)?);
            }
            applicable.push(row);
        }
        let required = gated(policy);
        // Requirements are numbered with the gated ones first, then any other
        // scope a ruling answers.
        let mut names: Vec<&str> = required.iter().map(String::as_str).collect();
        for scope in &scopes {
            if !names.contains(scope) {
                names.push(scope);
            }
        }
        let number = |scope: &str| {
            names
                .iter()
                .position(|n| *n == scope)
                .unwrap_or(names.len())
        };
        let decisions = review.decisions(
            |k| number(scopes[k]),
            |k, j| applicable[k][j],
            |k| waivers.iter().any(|w| w["ruling"] == rulings[k].id),
        );
        let requirements: Vec<Gated> = required
            .iter()
            .enumerate()
            .map(|(scope, name)| Gated {
                scope,
                waived: waivers.iter().any(|w| w["scope"] == name.as_str()),
            })
            .collect();
        let dead = review.dead(withdraw);
        let gate = support::gate(&dead, &decisions, &requirements);
        let covered = names
            .iter()
            .enumerate()
            .map(|(scope, name)| (name.to_string(), support::covered(&dead, &decisions, scope)))
            .collect();
        let mut usable = BTreeSet::new();
        for (k, r) in rulings.iter().enumerate() {
            for (j, c) in r.cited.iter().enumerate() {
                if applicable[k][j] {
                    usable.insert((r.id.to_owned(), c.to_string()));
                }
            }
        }
        Ok(EvidenceGate {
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
            missing: required
                .iter()
                .zip(&gate.missing)
                .filter(|(_, missing)| **missing)
                .map(|(name, _)| name.clone())
                .collect(),
            covered,
            applicable: usable,
        })
    }

    pub(super) fn coverage(&self, policy: &ReleasePolicy, h: &Value) -> Result<Value> {
        let gate = self.evidence_gate(policy, h, &[], None)?;
        let mut scopes = Vec::new();
        for scope in gated(policy) {
            scopes.push(self.scope_coverage(h, &scope, &gate, policy)?);
        }
        Ok(json!({"candidate":h["candidate"],"scopes":scopes}))
    }

    /// Classify every observation cited by the current decisions on one scope.
    fn scope_coverage(
        &self,
        h: &Value,
        scope: &str,
        gate: &EvidenceGate,
        policy: &ReleasePolicy,
    ) -> Result<Value> {
        let events: Map<Value> = serde_json::from_value(h["records"].clone())?;
        let order: Vec<String> = serde_json::from_value(h["order"].clone())?;
        let dead = withdrawn(&events, &order);
        let mut grounds = Vec::new();
        for ruling in h["current"]
            .as_array()
            .context("Missing rulings")?
            .iter()
            .filter(|r| r["scope"] == scope)
        {
            let ruling_id = ruling["id"].as_str().context("Missing ruling")?;
            let cited: Vec<String> = serde_json::from_value(events[ruling_id]["support"].clone())?;
            for id in cited {
                let e = &events[&id];
                let state = if dead.contains(&id) {
                    "withdrawn"
                } else if ruling["status"] != "accept" {
                    "requires acceptance"
                } else if gate
                    .applicable
                    .contains(&(ruling_id.to_owned(), id.clone()))
                {
                    "applicable"
                } else {
                    "outside requirement"
                };
                let source_handle = e["source_observation"].as_str().map(|s| self.display(s));
                grounds.push(json!({"observation":id,"handle":self.display(&id),"ruling":ruling_id,"status":state,"requirement":e["requirement"],"lighting":e["lighting"],"camera":e["camera"],"fit_report":e["fit_report"],"load_event":e["load_event"],"source":e["source_observation"],"source_handle":source_handle}));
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
            Some(bytes) => Some(self.frozen(subject, serde_json::from_slice(&bytes)?)?),
            None => None,
        };
        let candidate = match &edition {
            Some(release) => release["candidate"].as_str().context("Missing candidate")?,
            None => subject,
        };
        self.scope(candidate, requirement)?;
        let (policy, h, waivers) = match &edition {
            Some(release) if at_release => self.frozen_review(release)?,
            None if at_release => {
                anyhow::bail!("--at-release explains an edition, not a candidate")
            }
            _ => (self.catalog()?.policy, self.history(candidate)?, Vec::new()),
        };
        let events: Map<Value> = serde_json::from_value(h["records"].clone())?;
        let chain: Vec<String> = serde_json::from_value(h["order"].clone())?;
        let review = ReviewChain::new(&events, &chain)?;
        let now = self.evidence_gate(&policy, &h, &waivers, None)?;
        let dead = review.dead(None);
        let covered = |gate: &EvidenceGate| gate.covered.get(requirement).copied().unwrap_or(false);
        let mut released = Vec::new();
        for name in self.db.keys("editions")? {
            let release = self.frozen(&name, self.record("editions", &name)?)?;
            if release["candidate"] == candidate {
                released.push(release);
            }
        }
        let mut rows = Vec::new();
        for (d, (_, status)) in review.rulings.iter().zip(&now.statuses) {
            let Some(status) = status else { continue };
            if events[d.id]["scope"] != requirement {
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
                let mut failed = Value::Null;
                if let Some(report) = events[*c]["fit_report"].as_str() {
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
                    "note":events[*c]["note"],"fit_report":events[*c]["fit_report"],"failed":failed,
                    "source":events[*c]["source_observation"],"dependents":dependents,"if_withdrawn":flips}));
            }
            rows.push(json!({"decision":d.id,"handle":self.display(d.id),"status":status_name(*status),"verdict":events[d.id]["verdict"],"author":events[d.id]["author"],
                "note":events[d.id]["note"],
                "live_support":d.cited.iter().filter(|c| review.live(&dead, c)).collect::<Vec<_>>(),
                "cited":support}));
        }
        let mut explained = json!({"candidate":candidate,"requirement":requirement,
            "required":gated(&policy).iter().any(|s| s == requirement),
            "covered":covered(&now),"evidence_gate_open":now.open,
            "decisions":rows});
        if let Some(release) = edition.filter(|_| at_release) {
            explained["at_release"] =
                json!({"edition":release["edition"],"receipt_id":release["receipt_id"]});
        }
        Ok(explained)
    }

    /// What withdrawing one live observation would change on a candidate's
    /// review: the decisions that flip, the requirements left uncovered, the
    /// evidence gate, and the released editions whose decisions flip.
    pub(super) fn if_withdrawn(
        &self,
        policy: &ReleasePolicy,
        h: &Value,
        waivers: &[Value],
        now: &EvidenceGate,
        observation: &str,
        released: &[Value],
    ) -> Result<Value> {
        let events: Map<Value> = serde_json::from_value(h["records"].clone())?;
        let after = self.evidence_gate(policy, h, waivers, Some(observation))?;
        let changed: Vec<_> = now
            .statuses
            .iter()
            .zip(&after.statuses)
            .filter(|(a, b)| a.1 != b.1)
            .map(|((id, a), (_, b))| {
                json!({"decision":id,"handle":self.display(id),"scope":events[id]["scope"],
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
                r["dispositions"].as_array().is_some_and(|ds| {
                    ds.iter()
                        .any(|x| changed.iter().any(|f| f["decision"] == x["id"]))
                })
            })
            .map(|r| r["edition"].clone())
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
    pub(super) ncr: String,
    author: String,
    reason: String,
    /// The held candidate: defaults to the nonconformance's own; name a descendant to cover it.
    #[arg(long)]
    pub(super) candidate: Option<String>,
    #[arg(long)]
    pack: String,
    #[arg(long)]
    platform: String,
    #[arg(long)]
    first: u64,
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
        let ruling = h["current"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["scope"] == scope && r["status"] == "reject")
            .context("Concession needs a current rejected ruling")?;
        let decision = &h["records"][ruling["id"].as_str().unwrap()];
        ensure!(
            decision["support"].as_array().is_some_and(|refs| refs
                .iter()
                .any(|id| h["records"][id.as_str().unwrap()]["fit_report"] == ncr["report"])),
            "Rejected ruling must cite the nonconformance report"
        );
        let mut row = serde_json::to_value(&grant)?;
        row["scope"] = json!(scope);
        row["ruling"] = ruling["id"].clone();
        row["policy"] = json!(digest(&encoded(&policy)?));
        self.save("concessions", &digest(&encoded(&row)?), row)
    }

    pub(super) fn effective_concessions(
        &self,
        candidate: &str,
        target: Option<&Value>,
        policy: &ReleasePolicy,
        h: &Value,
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
                && h["current"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["id"] == grant["ruling"] && r["status"] == "reject")
            {
                active.push(grant);
            }
        }
        Ok(active)
    }
}
