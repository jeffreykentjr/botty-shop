use super::*;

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

/// Review records reduced to the support graph the pure rules in `policy` work on.
pub(super) fn support_graph<'a>(
    history: &'a Map<Value>,
    chain: &'a [String],
) -> Vec<policy::Event<&'a str>> {
    chain
        .iter()
        .map(|id| {
            let e = &history[id];
            policy::Event {
                id: id.as_str(),
                retracts: e["withdraws"].as_str().or(e["supersedes"].as_str()),
                source: e["source_observation"].as_str(),
            }
        })
        .collect()
}

/// IDs of withdrawn or superseded records, including observations interpreted
/// from a withdrawn source.
pub(super) fn withdrawn(history: &Map<Value>, chain: &[String]) -> BTreeSet<String> {
    let graph = support_graph(history, chain);
    chain
        .iter()
        .zip(policy::withdrawn(&graph))
        .filter(|(_, dead)| *dead)
        .map(|(id, _)| id.clone())
        .collect()
}

/// Current inspection decisions in chain order, with their cited observations.
pub(super) fn decisions<'a>(
    history: &'a Map<Value>,
    chain: &'a [String],
    cited: &'a [Vec<&'a str>],
) -> Result<Vec<policy::Decision<'a, &'a str>>> {
    chain
        .iter()
        .filter(|id| history[*id]["type"] == "ruling")
        .zip(cited)
        .map(|(id, cited)| {
            let verdict = match history[id]["verdict"].as_str() {
                Some("accept") => policy::Verdict::Accept,
                Some("reject") => policy::Verdict::Reject,
                _ => anyhow::bail!("Invalid verdict on {id}"),
            };
            Ok(policy::Decision {
                id: id.as_str(),
                verdict,
                cited,
            })
        })
        .collect()
}

/// Cited observation IDs for each ruling in chain order.
pub(super) fn citations<'a>(
    history: &'a Map<Value>,
    chain: &[String],
) -> Result<Vec<Vec<&'a str>>> {
    chain
        .iter()
        .filter(|id| history[*id]["type"] == "ruling")
        .map(|id| {
            history[id]["support"]
                .as_array()
                .context("Invalid supports")?
                .iter()
                .map(|s| s.as_str().context("Invalid support"))
                .collect()
        })
        .collect()
}

/// One candidate's release gate as `policy::gate` computed it, with ids and
/// requirement names in place of indices.
pub(super) struct EvidenceGate {
    /// Each decision in chain order; `None` once withdrawn or superseded.
    pub statuses: Vec<(String, Option<policy::Status>)>,
    pub blocking: Vec<String>,
    pub missing: Vec<String>,
    /// Every gated requirement and every requirement a decision answers.
    pub covered: Map<bool>,
    /// Cited (decision, observation) pairs that meet the decision's requirement.
    pub applicable: BTreeSet<(String, String)>,
    pub open: bool,
}

/// Requirements publication gates on: required inspections and every requirement rule.
fn gated(policy: &ReleasePolicy) -> Vec<String> {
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
                "Fit report has a different subject"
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
        let Some(rule) = policy.requirements.get(scope) else {
            return Ok(true);
        };
        ensure!(
            !rule.revision.trim().is_empty(),
            "Requirement needs a revision"
        );
        if let Some(role) = &rule.approver_role
            && !policy.roles.get(author).is_some_and(|r| r.contains(role))
        {
            return Ok(false);
        }
        let events: Map<Value> = serde_json::from_value(h["records"].clone())?;
        let order: Vec<String> = serde_json::from_value(h["order"].clone())?;
        let dead = withdrawn(&events, &order);
        for id in support {
            let Some(e) = events.get(id) else { continue };
            if dead.contains(id)
                || e["requirement"] != rule.revision
                || e["scope"] != scope
                || rule.camera.as_ref().is_some_and(|s| e["camera"] != *s)
                || rule.lighting.as_ref().is_some_and(|s| e["lighting"] != *s)
                || (rule.loaded && e["load_event"].is_null())
            {
                continue;
            }
            let mut source = e;
            let mut applicable = true;
            loop {
                if (rule.independent && source["observer"] == author)
                    || rule
                        .camera
                        .as_ref()
                        .is_some_and(|camera| source["camera"] != *camera)
                    || rule
                        .lighting
                        .as_ref()
                        .is_some_and(|light| source["lighting"] != *light)
                {
                    applicable = false;
                    break;
                }
                match source["source_observation"]
                    .as_str()
                    .and_then(|key| events.get(key))
                {
                    Some(parent) => source = parent,
                    None => break,
                }
            }
            if !applicable {
                continue;
            }
            if let Some(plan) = &rule.fit_plan {
                let Some(report_id) = e["fit_report"].as_str() else {
                    continue;
                };
                let report = self.record("fit-reports", report_id)?;
                if report["plan"] != *plan || report["status"] != "pass" {
                    continue;
                }
            }
            return Ok(true);
        }
        Ok(false)
    }

    /// The release gate for one candidate, computed by `policy::gate` from its
    /// review chain, optionally after a hypothetical withdrawal of one record.
    /// `publish`, `coverage` and `why` all read it.
    pub(super) fn evidence_gate(
        &self,
        policy: &ReleasePolicy,
        h: &Value,
        waivers: &[Value],
        withdraw: Option<&str>,
    ) -> Result<EvidenceGate> {
        let events: Map<Value> = serde_json::from_value(h["records"].clone())?;
        let chain: Vec<String> = serde_json::from_value(h["order"].clone())?;
        let graph = support_graph(&events, &chain);
        let cited = citations(&events, &chain)?;
        let decisions = decisions(&events, &chain, &cited)?;
        let scopes: Vec<&str> = decisions
            .iter()
            .map(|d| events[d.id]["scope"].as_str().unwrap_or(""))
            .collect();
        let mut applicable = Vec::new();
        for (d, scope) in decisions.iter().zip(&scopes) {
            let author = events[d.id]["author"].as_str().unwrap_or("");
            let mut row = Vec::new();
            for c in d.cited {
                row.push(self.covered(policy, scope, author, &[c.to_string()], h)?);
            }
            applicable.push(row);
        }
        let required = gated(policy);
        let dead = match withdraw {
            Some(root) => policy::withdrawn_if(&graph, root),
            None => policy::withdrawn(&graph),
        };
        let gate = policy::gate(
            &graph,
            &dead,
            &decisions,
            required.len(),
            |k, r| scopes[k] == required[r],
            |k, j| applicable[k][j],
            |k| waivers.iter().any(|w| w["ruling"] == decisions[k].id),
            |r| waivers.iter().any(|w| w["scope"] == required[r].as_str()),
        );
        let mut covered = BTreeMap::new();
        for scope in required
            .iter()
            .map(String::as_str)
            .chain(scopes.iter().copied())
        {
            let yes = policy::requirement_covered(
                &graph,
                &dead,
                &decisions,
                &gate.statuses,
                |k| scopes[k] == scope,
                |k, j| applicable[k][j],
            );
            covered.insert(scope.to_owned(), yes);
        }
        let mut usable = BTreeSet::new();
        for (k, d) in decisions.iter().enumerate() {
            for (j, c) in d.cited.iter().enumerate() {
                if applicable[k][j] {
                    usable.insert((d.id.to_owned(), c.to_string()));
                }
            }
        }
        Ok(EvidenceGate {
            open: gate.open(),
            statuses: decisions
                .iter()
                .zip(&gate.statuses)
                .map(|(d, s)| (d.id.to_owned(), *s))
                .collect(),
            blocking: gate
                .blocking
                .iter()
                .map(|k| decisions[*k].id.to_owned())
                .collect(),
            missing: gate.missing.iter().map(|r| required[*r].clone()).collect(),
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
                grounds.push(json!({"observation":id,"ruling":ruling_id,"status":state,"requirement":e["requirement"],"lighting":e["lighting"],"camera":e["camera"],"fit_report":e["fit_report"],"load_event":e["load_event"],"source":e["source_observation"]}));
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
    /// and required inspections, before holds and concessions.
    pub(super) fn why(&self, subject: &str, requirement: &str) -> Result<Value> {
        let edition = match self.db.get("editions", subject)? {
            Some(bytes) => Some(self.frozen(subject, serde_json::from_slice(&bytes)?)?),
            None => None,
        };
        let candidate = match &edition {
            Some(release) => release["candidate"].as_str().context("Missing candidate")?,
            None => subject,
        };
        self.scope(candidate, requirement)?;
        let policy = self.catalog()?.policy;
        let h = self.history(candidate)?;
        let events: Map<Value> = serde_json::from_value(h["records"].clone())?;
        let chain: Vec<String> = serde_json::from_value(h["order"].clone())?;
        let graph = support_graph(&events, &chain);
        let cited = citations(&events, &chain)?;
        let decisions = decisions(&events, &chain, &cited)?;
        let now = self.evidence_gate(&policy, &h, &[], None)?;
        let dead = policy::withdrawn(&graph);
        let covered = |gate: &EvidenceGate| gate.covered.get(requirement).copied().unwrap_or(false);
        let mut released = Vec::new();
        for name in self.db.keys("editions")? {
            let release = self.frozen(&name, self.record("editions", &name)?)?;
            if release["candidate"] == candidate {
                released.push(release);
            }
        }
        let mut rows = Vec::new();
        for (d, (_, status)) in decisions.iter().zip(&now.statuses) {
            let Some(status) = status else { continue };
            if events[d.id]["scope"] != requirement {
                continue;
            }
            let mut support = Vec::new();
            for c in d.cited {
                let live = policy::live(&graph, &dead, *c);
                let dependents: Vec<&str> = chain
                    .iter()
                    .zip(policy::derived(&graph, *c))
                    .filter(|(id, hit)| *hit && id.as_str() != *c)
                    .map(|(id, _)| id.as_str())
                    .collect();
                let mut flips = Value::Null;
                if live {
                    let after = self.evidence_gate(&policy, &h, &[], Some(c))?;
                    let changed: Vec<_> = now
                        .statuses
                        .iter()
                        .zip(&after.statuses)
                        .filter(|(a, b)| a.1 != b.1)
                        .map(|((id, a), (_, b))| json!({"decision":id,"scope":events[id]["scope"],
                            "from":a.map(|s| s.as_str()),"to":b.map(|s| s.as_str()).unwrap_or("withdrawn")}))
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
                    flips = json!({"decisions":changed,"requirement_covered":covered(&after),
                        "evidence_gate_open":after.open,"editions":editions});
                }
                support.push(json!({"observation":c,"live":live,
                    "applicable":now.applicable.contains(&(d.id.to_owned(), c.to_string())),
                    "source":events[*c]["source_observation"],"dependents":dependents,"if_withdrawn":flips}));
            }
            rows.push(json!({"decision":d.id,"status":status.as_str(),"author":events[d.id]["author"],
                "live_support":d.cited.iter().filter(|c| policy::live(&graph, &dead, **c)).collect::<Vec<_>>(),
                "cited":support}));
        }
        Ok(json!({"candidate":candidate,"requirement":requirement,
            "required":gated(&policy).iter().any(|s| s == requirement),
            "covered":covered(&now),"evidence_gate_open":now.open,
            "decisions":rows}))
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
    ncr: String,
    candidate: String,
    author: String,
    reason: String,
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
        ensure!(
            self.holds(&grant.candidate)?.contains(&ncr),
            "Nonconformance is not open on candidate"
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
        let role = policy
            .concessions
            .get(scope)
            .context("No concession authority for scope")?;
        ensure!(
            policy
                .roles
                .get(&grant.author)
                .is_some_and(|roles| roles.contains(role)),
            "Reviewer lacks concession authority"
        );
        let h = self.history(&grant.candidate)?;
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
            if policy::concession_in_effect(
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
