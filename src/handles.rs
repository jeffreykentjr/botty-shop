//! Handles: what a maker types to name a candidate, a review record or a fit
//! report. Every handle is rewritten to the full digest it names before a
//! command runs, so stored records only ever hold digests and content
//! addressing is unchanged.
//!
//! - A candidate is named by an edition, a name given with `propose --name`,
//!   a hex prefix of at least six characters, its digest, or
//!   `REQUEST:ALTERNATIVE`, the one candidate proposed for that alternative.
//! - A review record is named by `CANDIDATE/LABEL` (a label given with
//!   `evidence --label` or `decide --label`), `CANDIDATE/N` (its position in
//!   the chain), `CANDIDATE:SCOPE` (the decision standing on that scope), a
//!   prefix or its digest. Inside a command that already names the candidate,
//!   a bare label or position resolves in that candidate's chain.
//! - A fit report is named by a prefix, its digest, or a candidate handle,
//!   which names that candidate's one report that fits the command.
use super::*;
use crate::refusal::{refusal, refuse_unless};
use std::cell::RefCell;

/// A name or label: a slug with at least one character outside `0-9a-f`, so it
/// can never be read as a hex prefix or a chain position.
pub(super) fn distinct(s: &str) -> bool {
    slug_ok(s) && !hex(s)
}

fn hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// Collections a hex prefix can name, with the kind each is reported as.
pub(super) const CANDIDATES: (&str, &str) = ("candidates", "candidate");
pub(super) const RECORDS: (&str, &str) = ("events", "record");
pub(super) const REPORTS: (&str, &str) = ("fit-reports", "report");
const SAMPLES: (&str, &str) = ("fit-samples", "sample");

fn short(id: &str) -> String {
    id.chars().take(7).collect()
}

/// Which of a candidate's fit reports a command can use.
pub(super) enum ReportUse<'a> {
    /// `evidence --fit-report`: a report on the observation's scope.
    Evidence { scope: &'a str },
    /// `open-ncr`: a report that fails the named characteristic.
    Ncr { characteristic: &'a str },
    /// `reinspect`: a report that passes the NCR's plan.
    Reinspect { plan: &'a str },
    /// `first-article`: a report that passes a plan for the position.
    Article { role: &'a str },
}

impl ReportUse<'_> {
    fn fits(&self, report: &Value) -> bool {
        let fails = |c: &str| {
            report["findings"].as_array().is_some_and(|fs| {
                fs.iter()
                    .any(|f| f["characteristic"] == c && f["status"] == "fail")
            })
        };
        match self {
            Self::Evidence { scope } => report["scope"] == *scope,
            Self::Ncr { characteristic } => fails(characteristic),
            Self::Reinspect { plan } => report["plan"] == *plan && report["status"] == "pass",
            Self::Article { role } => {
                report["status"] == "pass"
                    && report["scope"].as_str().and_then(|s| s.split('.').next()) == Some(role)
            }
        }
    }

    fn describe(&self) -> String {
        match self {
            Self::Evidence { scope } => format!("on {scope}"),
            Self::Ncr { characteristic } => format!("that fails {characteristic}"),
            Self::Reinspect { .. } => "that passes the nonconformance's plan".into(),
            Self::Article { role } => format!("that passes a plan for {role}"),
        }
    }
}

/// Display handles found so far in one request.
#[derive(Default)]
pub(super) struct Shown {
    /// Each candidate's preferred handle: its first edition, else its first name.
    preferred: Option<Map<String>>,
    /// Each review event's handle and position in its chain.
    events: Map<(String, usize)>,
}

pub(super) type ShownCell = RefCell<Shown>;

impl Shown {
    /// Drop preferred candidate handles after a name or edition is bound.
    pub(super) fn forget_candidates(&mut self) {
        self.preferred = None;
        self.events.clear();
    }
}

impl Session {
    /// Bind `name` to a candidate this command stored. A name binds once, may
    /// match an edition only of the same candidate, and a candidate can carry
    /// several names.
    pub(super) fn bind_name(&self, name: Option<&str>, candidate: &str) -> Result<()> {
        let Some(name) = name else { return Ok(()) };
        refuse_unless!(
            distinct(name),
            "invalid-name",
            json!({"name": name}),
            "Invalid name {name:?}: use letters, digits, - and _, with at least one character outside 0-9a-f"
        );
        if let Some(bytes) = self.db.get("editions", name)? {
            let release: Value = serde_json::from_slice(&bytes)?;
            refuse_unless!(
                release["candidate"] == candidate,
                "name-taken",
                json!({"name": name}),
                "{name} is an edition of another candidate"
            );
        }
        let record = encoded(&json!({ "candidate": candidate }))?;
        match self.db.get("names", name)? {
            Some(existing) => refuse_unless!(
                existing == record,
                "name-taken",
                json!({"name": name}),
                "Name {name} already names another candidate"
            ),
            None => {
                self.db.insert("names", name, &record)?;
                self.shown_cache.borrow_mut().forget_candidates();
            }
        }
        Ok(())
    }

    /// A candidate's names in the order they were bound.
    pub(super) fn names_of(&self, candidate: &str) -> Result<Vec<String>> {
        Ok(self
            .all_names()?
            .into_iter()
            .filter(|(_, c)| c == candidate)
            .map(|(n, _)| n)
            .collect())
    }

    /// Every name and the candidate it names, in the order they were bound.
    pub(super) fn all_names(&self) -> Result<Vec<(String, String)>> {
        let mut rows = Vec::new();
        for name in self.db.chronological("names")? {
            let row = self.record("names", &name)?;
            let candidate = row["candidate"].as_str().context("Invalid name")?;
            rows.push((name, candidate.to_owned()));
        }
        Ok(rows)
    }

    /// A candidate handle as the candidate's digest.
    pub(super) fn candidate_handle(&self, handle: &str) -> Result<String> {
        if let Some(bytes) = self.db.get("editions", handle)? {
            return Ok(self.release_from(handle, &bytes)?.candidate);
        }
        if let Some(bytes) = self.db.get("names", handle)? {
            let row: Value = serde_json::from_slice(&bytes)?;
            return Ok(row["candidate"]
                .as_str()
                .context("Invalid name")?
                .to_owned());
        }
        if hex(handle) {
            refuse_unless!(
                handle.len() >= 6,
                "unknown-handle",
                json!({"handle": handle, "kind": "candidate"}),
                "Use at least six hex characters of a candidate digest, not {handle}"
            );
            let found = self.db.keys_with_prefix("candidates", handle)?;
            match found.len() {
                1 => return Ok(found[0].clone()),
                0 => {}
                _ => {
                    let mut matches = Vec::new();
                    let mut lines = Vec::new();
                    for id in &found {
                        let bom = self.candidate(id)?;
                        let names = self.names_of(id)?;
                        lines.push(format!(
                            "  {}  {}  trim {}  {}",
                            short(id),
                            names.join(", "),
                            bom["trim"].as_str().unwrap_or(""),
                            bom["work_order"]["intent"].as_str().unwrap_or("")
                        ));
                        matches.push(json!({"candidate": id, "names": names, "trim": bom["trim"],
                            "intent": bom["work_order"]["intent"]}));
                    }
                    return Err(refusal(
                        "ambiguous-handle",
                        format!(
                            "{handle} matches {} candidates:\n{}",
                            found.len(),
                            lines.join("\n")
                        ),
                        json!({"handle": handle, "matches": matches}),
                    ));
                }
            }
        }
        if let Some((request, alternative)) = handle.split_once(':') {
            return self.alternative_handle(handle, request, alternative);
        }
        self.bound_later(handle)?;
        let mut known: Vec<String> = self.db.keys("editions")?;
        known.extend(self.all_names()?.into_iter().map(|(n, _)| n));
        Err(unknown(
            handle,
            "candidate",
            &format!("Unknown candidate {handle}"),
            &known,
        ))
    }

    /// `REQUEST:ALTERNATIVE` as the one candidate proposed for that alternative.
    fn alternative_handle(&self, handle: &str, request: &str, alternative: &str) -> Result<String> {
        let Some(bytes) = self.db.get("requests", request)? else {
            let known = self.db.keys("requests")?;
            return Err(unknown(
                handle,
                "candidate",
                &format!("No request {request}"),
                &known,
            ));
        };
        let row: Value = serde_json::from_slice(&bytes)?;
        let offered: Vec<String> = row["alternatives"]
            .as_array()
            .map(|xs| {
                xs.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if !offered.iter().any(|x| x == alternative) {
            return Err(unknown(
                handle,
                "candidate",
                &format!("{request} offers no alternative {alternative}"),
                &offered,
            ));
        }
        self.proposal(request, alternative, "name one by its name or digest")?.ok_or_else(|| {
            refusal(
                "unknown-handle",
                format!(
                    "No candidate proposed for {handle}; propose one with --request {request} --alternative {alternative}"
                ),
                json!({"handle": handle, "kind": "candidate", "suggestions": []}),
            )
        })
    }

    /// Under a read horizon, refuse a name the ledger binds only after it.
    fn bound_later(&self, handle: &str) -> Result<()> {
        let Some(seq) = self.db.horizon() else {
            return Ok(());
        };
        self.db.set_horizon(None);
        let later = ["editions", "names"].map(|c| self.db.get(c, handle).map(|r| r.is_some()));
        self.db.set_horizon(Some(seq));
        let [edition, name] = later;
        let detail = json!({"handle": handle, "as_of": format!("tx:{seq}")});
        refuse_unless!(
            !edition?,
            "unknown-handle",
            detail.clone(),
            "Edition {handle} was not published as of tx:{seq}"
        );
        refuse_unless!(
            !name?,
            "unknown-handle",
            detail,
            "Name {handle} was not bound as of tx:{seq}"
        );
        Ok(())
    }

    /// An edition name as given, or the digest a candidate handle names.
    /// Commands that report on an edition through its release record keep it.
    pub(super) fn shown(&self, handle: String) -> Result<String> {
        if self.db.get("editions", &handle)?.is_some() {
            Ok(handle)
        } else {
            self.candidate_handle(&handle)
        }
    }

    /// The decision standing on `scope` for a candidate, if any.
    pub(super) fn standing(&self, candidate: &str, scope: &str) -> Result<Option<String>> {
        let h = self.history(candidate)?;
        Ok(h.current
            .iter()
            .rfind(|d| d.scope == scope)
            .map(|d| d.id.clone()))
    }

    /// A review record handle as the record's digest. `within` is the
    /// candidate the command already names, where a bare label or position
    /// resolves.
    pub(super) fn record_handle(&self, handle: &str, within: Option<&str>) -> Result<String> {
        // A label or position never holds `:`, so `REQUEST:ALTERNATIVE/LABEL`
        // splits at the slash; `CANDIDATE:SCOPE` takes the last colon, so the
        // candidate may itself be `REQUEST:ALTERNATIVE`.
        if let Some((candidate, local)) = handle.rsplit_once('/')
            && candidate.contains(':')
            && slug_ok(local)
        {
            let candidate = self.candidate_handle(candidate)?;
            return self.in_chain(&candidate, local, handle);
        }
        if let Some((candidate, scope)) = handle.rsplit_once(':') {
            let candidate = self.candidate_handle(candidate)?;
            return self.standing(&candidate, scope)?.ok_or_else(|| {
                refusal(
                    "unknown-handle",
                    format!(
                        "No decision stands on {scope} for {}",
                        self.display(&candidate)
                    ),
                    json!({"handle": handle, "kind": "record"}),
                )
            });
        }
        if let Some((candidate, local)) = handle.split_once('/') {
            let candidate = self.candidate_handle(candidate)?;
            return self.in_chain(&candidate, local, handle);
        }
        let local = match within {
            Some(candidate) => match self.in_chain(candidate, handle, handle) {
                Ok(id) => return Ok(id),
                Err(e) if !(hex(handle) && handle.len() >= 6) => return Err(e),
                Err(e) => Some(e),
            },
            None => None,
        };
        if hex(handle) && handle.len() >= 6 {
            let found = self.db.keys_with_prefix("events", handle)?;
            match found.len() {
                1 => return Ok(found[0].clone()),
                0 => {}
                n => {
                    let shown: Vec<String> = found.iter().map(|id| self.display(id)).collect();
                    return Err(refusal(
                        "ambiguous-handle",
                        format!("{handle} matches {n} review records: {}", shown.join(", ")),
                        json!({"handle": handle, "matches": found.iter().zip(&shown)
                            .map(|(id, h)| json!({"id": id, "handle": h})).collect::<Vec<_>>()}),
                    ));
                }
            }
        }
        if let Some(e) = local {
            return Err(e);
        }
        Err(refusal(
            "unknown-handle",
            format!(
                "No review record {handle}; name it as CANDIDATE/LABEL, CANDIDATE/N or CANDIDATE:SCOPE"
            ),
            json!({"handle": handle, "kind": "record", "suggestions": []}),
        ))
    }

    /// A label, a chain position or a prefix within one candidate's chain.
    fn in_chain(&self, candidate: &str, local: &str, handle: &str) -> Result<String> {
        let (chain, events) = self.events(candidate)?;
        let digits = !local.is_empty() && local.bytes().all(|c| c.is_ascii_digit());
        let position = local
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=chain.len()).contains(n));
        // Six or more digits that are not a position read as a digest prefix.
        if digits && (local.len() < 6 || position.is_some()) {
            let n: usize = local.parse().unwrap_or(0);
            refuse_unless!(
                (1..=chain.len()).contains(&n),
                "unknown-handle",
                json!({"handle": handle, "kind": "record"}),
                "{} has {} review records, not {n}",
                self.display(candidate),
                chain.len()
            );
            return Ok(chain[n - 1].clone());
        }
        if let Some(id) = chain.iter().find(|id| events[*id].label() == Some(local)) {
            return Ok(id.clone());
        }
        if hex(local) && local.len() >= 6 {
            let found: Vec<&String> = chain.iter().filter(|id| id.starts_with(local)).collect();
            match found.len() {
                1 => return Ok(found[0].clone()),
                0 => {}
                n => {
                    let shown: Vec<String> = found.iter().map(|id| self.display(id)).collect();
                    return Err(refusal(
                        "ambiguous-handle",
                        format!("{handle} matches {n} review records: {}", shown.join(", ")),
                        json!({"handle": handle, "matches": found.iter().zip(&shown)
                            .map(|(id, h)| json!({"id": id, "handle": h})).collect::<Vec<_>>()}),
                    ));
                }
            }
        }
        let labels: Vec<String> = chain
            .iter()
            .filter_map(|id| events[id].label().map(str::to_owned))
            .collect();
        Err(unknown(
            handle,
            "record",
            &format!("{} has no record {local}", self.display(candidate)),
            &labels,
        ))
    }

    /// `--supersedes`: `current` names the decision standing on the scope now.
    fn superseded(&self, handle: &str, candidate: &str, scope: &str) -> Result<String> {
        if handle == "current" {
            return self.standing(candidate, scope)?.ok_or_else(|| {
                refusal(
                    "stale-supersedes",
                    format!("No decision stands on {scope} to supersede"),
                    json!({"scope": scope}),
                )
            });
        }
        self.record_handle(handle, Some(candidate))
    }

    /// A fit report handle as the report's digest.
    pub(super) fn report_handle(&self, handle: &str, purpose: ReportUse) -> Result<String> {
        if let Some((kind, id)) = self.one_prefix(handle, &[REPORTS, CANDIDATES])?
            && kind == REPORTS.1
        {
            return Ok(id);
        }
        let candidate = self.candidate_handle(handle)?;
        let mut fitting = Vec::new();
        for row in self.reports_of(&candidate)? {
            if purpose.fits(&row.1) {
                fitting.push(row);
            }
        }
        match fitting.len() {
            1 => Ok(fitting.remove(0).0),
            0 => Err(refusal(
                "unknown-handle",
                format!(
                    "{} has no fit report {}",
                    self.display(&candidate),
                    purpose.describe()
                ),
                json!({"handle": handle, "kind": "fit-report"}),
            )),
            n => {
                let listed: Vec<String> = fitting
                    .iter()
                    .map(|(id, r)| {
                        format!(
                            "{} ({}, {})",
                            short(id),
                            r["revision"].as_str().unwrap_or(""),
                            r["status"].as_str().unwrap_or("")
                        )
                    })
                    .collect();
                Err(refusal(
                    "ambiguous-handle",
                    format!(
                        "{} has {n} fit reports {}: {}",
                        self.display(&candidate),
                        purpose.describe(),
                        listed.join(", ")
                    ),
                    json!({"handle": handle, "matches": fitting.iter()
                        .map(|(id, r)| json!({"id": id, "revision": r["revision"], "status": r["status"]}))
                        .collect::<Vec<_>>()}),
                ))
            }
        }
    }

    /// The one record of the given kinds a hex prefix of six or more
    /// characters names. A prefix that names records of two kinds, or two
    /// records of one kind, is ambiguous.
    pub(super) fn one_prefix(
        &self,
        handle: &str,
        kinds: &[(&str, &'static str)],
    ) -> Result<Option<(&'static str, String)>> {
        if !(hex(handle) && handle.len() >= 6) {
            return Ok(None);
        }
        let mut found = Vec::new();
        for (collection, kind) in kinds {
            for id in self.db.keys_with_prefix(collection, handle)? {
                found.push((*kind, id));
            }
        }
        match found.len() {
            0 | 1 => Ok(found.pop()),
            n => {
                let listed: Vec<String> = found
                    .iter()
                    .map(|(kind, id)| format!("{kind} {}", self.display(id)))
                    .collect();
                Err(refusal(
                    "ambiguous-handle",
                    format!("{handle} matches {n} records: {}", listed.join(", ")),
                    json!({"handle": handle, "matches": found.iter()
                        .map(|(kind, id)| json!({"kind": kind, "id": id, "handle": self.display(id)}))
                        .collect::<Vec<_>>()}),
                ))
            }
        }
    }

    /// A candidate's fit reports in the order they were stored.
    pub(super) fn reports_of(&self, candidate: &str) -> Result<Vec<(String, Value)>> {
        let mut rows = Vec::new();
        for id in self.db.chronological("fit-reports")? {
            let report = self.record("fit-reports", &id)?;
            if report["candidate"] == candidate {
                rows.push((id, report));
            }
        }
        Ok(rows)
    }

    /// The fit sample behind `--reuse`: a sample digest, a fit report, or a
    /// candidate whose reports measured one sample.
    fn sample_handle(&self, handle: &str) -> Result<String> {
        if identifier(handle).is_ok() && self.db.get("fit-samples", handle)?.is_some() {
            return Ok(handle.to_owned());
        }
        let sample_of = |report: &Value| -> Result<String> {
            Ok(report["sample"]
                .as_str()
                .context("Missing sample")?
                .to_owned())
        };
        match self.one_prefix(handle, &[SAMPLES, REPORTS, CANDIDATES])? {
            Some((kind, id)) if kind == SAMPLES.1 => return Ok(id),
            Some((kind, id)) if kind == REPORTS.1 => {
                return sample_of(&self.record("fit-reports", &id)?);
            }
            _ => {}
        }
        let candidate = self.candidate_handle(handle)?;
        let mut samples = BTreeSet::new();
        let mut own = BTreeSet::new();
        for (_, report) in self.reports_of(&candidate)? {
            let sample = sample_of(&report)?;
            if self.record("fit-samples", &sample)?["source"] == candidate {
                own.insert(sample.clone());
            }
            samples.insert(sample);
        }
        let pick = if samples.len() == 1 { samples } else { own };
        match pick.len() {
            1 => Ok(pick.into_iter().next().unwrap_or_default()),
            0 => Err(refusal(
                "unknown-handle",
                format!("{} has no measured fit sample", self.display(&candidate)),
                json!({"handle": handle, "kind": "fit-sample"}),
            )),
            n => Err(refusal(
                "ambiguous-handle",
                format!(
                    "{} has {n} fit samples; name a report",
                    self.display(&candidate)
                ),
                json!({"handle": handle, "matches": pick}),
            )),
        }
    }

    /// The edition `publish` binds when none is given: the name the
    /// candidate was given by, or its one name.
    fn default_edition(&self, handle: &str, candidate: &str) -> Result<String> {
        if self.db.get("editions", handle)?.is_some() || self.db.get("names", handle)?.is_some() {
            return Ok(handle.to_owned());
        }
        let names = self.names_of(candidate)?;
        match names.as_slice() {
            [one] => Ok(one.clone()),
            [] => refuse!(
                "unnamed-edition",
                json!({"candidate": candidate, "names": []}),
                "Name the edition: {} has no name",
                short(candidate)
            ),
            many => refuse!(
                "unnamed-edition",
                json!({"candidate": candidate, "names": many}),
                "Name the edition: {} has several names ({})",
                short(candidate),
                many.join(", ")
            ),
        }
    }

    /// Rewrite every handle in a request to the digest it names.
    pub(super) fn canonicalize(&self, action: Action) -> Result<Action> {
        use Action::*;
        Ok(match action {
            Concession(mut grant) => {
                let candidate = match grant.candidate.take() {
                    Some(h) => self.candidate_handle(&h)?,
                    None => self.record("nonconformances", &grant.ncr)?["candidate"]
                        .as_str()
                        .context("Missing nonconformance candidate")?
                        .to_owned(),
                };
                grant.candidate = Some(candidate);
                Concession(grant)
            }
            Check(mut s) => {
                refuse_unless!(
                    s.name.is_none(),
                    "nothing-to-name",
                    json!({"name": s.name}),
                    "check stores no candidate to name; use propose"
                );
                s.baseline = s.baseline.map(|b| self.candidate_handle(&b)).transpose()?;
                Check(s)
            }
            Propose(mut s) => {
                s.baseline = s.baseline.map(|b| self.candidate_handle(&b)).transpose()?;
                Propose(s)
            }
            Stage { candidate, to } => Stage {
                candidate: self.shown(candidate)?,
                to,
            },
            Compare { before, after } => Compare {
                before: self.candidate_handle(&before)?,
                after: self.candidate_handle(&after)?,
            },
            Evidence(mut o) => {
                o.candidate = self.candidate_handle(&o.candidate)?;
                let within = Some(o.candidate.as_str());
                o.context.source_observation = o
                    .context
                    .source_observation
                    .map(|h| self.record_handle(&h, within))
                    .transpose()?;
                o.context.fit_report = o
                    .context
                    .fit_report
                    .map(|h| self.report_handle(&h, ReportUse::Evidence { scope: &o.scope }))
                    .transpose()?;
                Evidence(o)
            }
            Coverage { candidate, as_of } => Coverage {
                candidate: self.candidate_handle(&candidate)?,
                as_of,
            },
            Decide(mut d) => {
                d.candidate = self.candidate_handle(&d.candidate)?;
                let within = Some(d.candidate.as_str());
                d.support = d
                    .support
                    .iter()
                    .map(|h| self.record_handle(h, within))
                    .collect::<Result<_>>()?;
                d.supersedes = d
                    .supersedes
                    .map(|h| self.superseded(&h, &d.candidate, &d.scope))
                    .transpose()?;
                Decide(d)
            }
            Withdraw {
                record,
                author,
                reason,
            } => Withdraw {
                record: self.record_handle(&record, None)?,
                author,
                reason,
            },
            History {
                candidate,
                at_release,
                as_of,
            } => History {
                candidate: self.shown(candidate)?,
                at_release,
                as_of,
            },
            Why {
                candidate,
                requirement,
                at_release,
                as_of,
            } => Why {
                candidate: self.shown(candidate)?,
                requirement,
                at_release,
                as_of,
            },
            Trace {
                candidate,
                requirement,
            } => Trace {
                candidate: self.shown(candidate)?,
                requirement,
            },
            Publish(mut r) => {
                let handle = r.candidate.clone();
                r.candidate = self.candidate_handle(&handle)?;
                if r.edition.is_none() {
                    r.edition = Some(self.default_edition(&handle, &r.candidate)?);
                }
                Publish(r)
            }
            InspectFit {
                candidate,
                plan,
                reuse,
            } => InspectFit {
                candidate: self.candidate_handle(&candidate)?,
                plan,
                reuse: reuse.map(|r| self.sample_handle(&r)).transpose()?,
            },
            FirstArticle { mut article } => {
                article.candidate = self.candidate_handle(&article.candidate)?;
                let report = article
                    .report
                    .clone()
                    .unwrap_or_else(|| article.candidate.clone());
                article.report = Some(self.report_handle(
                    &report,
                    ReportUse::Article {
                        role: &article.role,
                    },
                )?);
                let review = article
                    .review
                    .clone()
                    .unwrap_or_else(|| format!("{}:car.engine", article.candidate));
                article.review = Some(self.record_handle(&review, Some(&article.candidate))?);
                FirstArticle { article }
            }
            Substitutes { candidate, role } => Substitutes {
                candidate: self.candidate_handle(&candidate)?,
                role,
            },
            OpenNcr {
                name,
                report,
                characteristic,
                reason,
            } => OpenNcr {
                report: self.report_handle(
                    &report,
                    ReportUse::Ncr {
                        characteristic: &characteristic,
                    },
                )?,
                name,
                characteristic,
                reason,
            },
            Reinspect {
                ncr,
                report,
                instruction,
            } => {
                let plan = self.record("nonconformances", &ncr)?["plan"]
                    .as_str()
                    .context("Missing nonconformance plan")?
                    .to_owned();
                Reinspect {
                    report: self.report_handle(&report, ReportUse::Reinspect { plan: &plan })?,
                    ncr,
                    instruction,
                }
            }
            Holds { candidate, as_of } => Holds {
                candidate: self.candidate_handle(&candidate)?,
                as_of,
            },
            Schedule { mut order } => {
                order.baseline = self.candidate_handle(&order.baseline)?;
                order.candidate = self.candidate_handle(&order.candidate)?;
                Schedule { order }
            }
            QueuePackage {
                name,
                candidate,
                pack,
                platform,
                build,
            } => QueuePackage {
                name,
                candidate: self.candidate_handle(&candidate)?,
                pack,
                platform,
                build,
            },
            TraceForward { observation } => TraceForward {
                observation: self.record_handle(&observation, None)?,
            },
            Request {
                name,
                baseline,
                brief,
                alternatives,
            } => Request {
                name,
                baseline: self.candidate_handle(&baseline)?,
                brief,
                alternatives,
            },
            ResolveRequest {
                request,
                alternative,
                author,
                verdict,
                scope,
                candidate,
            } => {
                let candidate = match candidate {
                    Some(h) => Some(self.candidate_handle(&h)?),
                    None if matches!(verdict, Verdict::Accept) => {
                        self.proposal(&request, &alternative, "name one with --candidate")?
                    }
                    None => None,
                };
                ResolveRequest {
                    request,
                    alternative,
                    author,
                    verdict,
                    scope,
                    candidate,
                }
            }
            Loads { edition } => Loads {
                edition: self.shown(edition)?,
            },
            List {
                kind,
                candidate,
                edition,
                part,
                scope,
                trim,
            } => List {
                kind,
                candidate: candidate.map(|c| self.candidate_handle(&c)).transpose()?,
                edition,
                part,
                scope,
                trim,
            },
            other => other,
        })
    }

    /// The handle a person reads for a digest: a candidate's first edition or
    /// name, a review record's `CANDIDATE/LABEL` or `CANDIDATE/N`, otherwise
    /// the first seven characters.
    pub(super) fn display(&self, id: &str) -> String {
        if identifier(id).is_err() {
            return id.to_owned();
        }
        if let Some(handle) = self.display_candidate(id) {
            return handle;
        }
        if let Some((handle, _)) = self.display_event(id) {
            return handle;
        }
        short(id)
    }

    /// A candidate's preferred handle, or `None` if `id` is not a candidate.
    pub(super) fn display_candidate(&self, id: &str) -> Option<String> {
        if self.shown_cache.borrow().preferred.is_none() {
            let preferred = self.preferred().unwrap_or_default();
            self.shown_cache.borrow_mut().preferred = Some(preferred);
        }
        if let Some(handle) = self
            .shown_cache
            .borrow()
            .preferred
            .as_ref()
            .and_then(|p| p.get(id))
        {
            return Some(handle.clone());
        }
        matches!(self.db.get("candidates", id), Ok(Some(_))).then(|| short(id))
    }

    /// Each candidate's first edition, else its first name.
    fn preferred(&self) -> Result<Map<String>> {
        let mut preferred = Map::new();
        for edition in self.db.chronological("editions")? {
            let bytes = self.db.require("editions", &edition)?;
            let release: ReleaseRecord = records::parse("editions", &edition, &bytes)?;
            preferred.entry(release.candidate).or_insert(edition);
        }
        for (name, candidate) in self.all_names()? {
            preferred.entry(candidate).or_insert(name);
        }
        Ok(preferred)
    }

    /// A review event's handle and position in its chain.
    pub(super) fn display_event(&self, id: &str) -> Option<(String, usize)> {
        if let Some(found) = self.shown_cache.borrow().events.get(id) {
            return Some(found.clone());
        }
        let event = self.db.current("events", id).ok()??;
        let event: Event = records::parse("events", id, &event).ok()?;
        let candidate = event.candidate().to_owned();
        let (chain, events) = self.events(&candidate).ok()?;
        let owner = self.display_candidate(&candidate)?;
        let mut cache = self.shown_cache.borrow_mut();
        for (i, key) in chain.iter().enumerate() {
            let local = match events[key].label() {
                Some(label) => label.to_owned(),
                None => (i + 1).to_string(),
            };
            cache
                .events
                .insert(key.clone(), (format!("{owner}/{local}"), i + 1));
        }
        cache.events.get(id).cloned()
    }

    /// Every candidate proposed for one alternative of a request, in the
    /// order they were stored.
    pub(super) fn proposals(&self, request: &str, alternative: &str) -> Result<Vec<String>> {
        let mut found = Vec::new();
        for id in self.db.chronological("candidates")? {
            let order = &self.candidate(&id)?["work_order"];
            if order["request"] == request && order["alternative"] == alternative {
                found.push(id);
            }
        }
        Ok(found)
    }

    /// The one candidate proposed for an alternative, which `resolve-request`
    /// accepts when no `--candidate` is given. Several proposals are refused
    /// so the maker picks one.
    fn proposal(&self, request: &str, alternative: &str, hint: &str) -> Result<Option<String>> {
        let mut found = self.proposals(request, alternative)?;
        if found.len() <= 1 {
            return Ok(found.pop());
        }
        let mut lines = Vec::new();
        let mut matches = Vec::new();
        for id in &found {
            let bom = self.candidate(id)?;
            let names = self.names_of(id)?;
            let intent = &bom["work_order"]["intent"];
            lines.push(format!(
                "  {}  {}  {}",
                short(id),
                if names.is_empty() {
                    "-".into()
                } else {
                    names.join(", ")
                },
                intent.as_str().unwrap_or("")
            ));
            matches.push(json!({"candidate": id, "names": names, "intent": intent}));
        }
        Err(refusal(
            "ambiguous-handle",
            format!(
                "{request} has {} candidates for {alternative}; {hint}:\n{}",
                found.len(),
                lines.join("\n")
            ),
            json!({"handle": format!("{request}:{alternative}"), "matches": matches}),
        ))
    }
}

/// An unknown handle, with close names as suggestions.
fn unknown(handle: &str, kind: &str, message: &str, known: &[String]) -> anyhow::Error {
    let local = handle.rsplit(['/', ':']).next().unwrap_or(handle);
    let mut close: Vec<(usize, &String)> = known
        .iter()
        .map(|k| (distance(local, k), k))
        .filter(|(d, k)| *d <= (k.len() / 3).max(2))
        .collect();
    close.sort();
    close.dedup_by(|a, b| a.1 == b.1);
    let suggestions: Vec<&String> = close.iter().take(3).map(|(_, k)| *k).collect();
    let hint = match suggestions.as_slice() {
        [] => String::new(),
        some => format!(
            "; did you mean {}?",
            some.iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(" or ")
        ),
    };
    refusal(
        "unknown-handle",
        format!("{message}{hint}"),
        json!({"handle": handle, "kind": kind, "suggestions": suggestions}),
    )
}

/// Levenshtein distance between two short names.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (row[j] + 1)
                .min(row[j + 1] + 1)
                .min(previous + usize::from(ca != *cb));
            previous = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_labels_cannot_read_as_prefixes() {
        for ok in ["stock", "tall-tire", "rally-v2", "drive-1", "fit", "A1B2C3"] {
            assert!(distinct(ok), "{ok}");
        }
        for bad in ["", "beef", "123", "c0ffee", "a b", "x/y", "x:y"] {
            assert!(!distinct(bad), "{bad}");
        }
    }

    #[test]
    fn suggestions_are_close_names() {
        assert_eq!(distance("tall-tyre", "tall-tire"), 1);
        assert_eq!(distance("", "abc"), 3);
        let known = ["tall-tire".to_owned(), "stock".to_owned()];
        let e = unknown(
            "tall-tyre",
            "candidate",
            "Unknown candidate tall-tyre",
            &known,
        );
        let r = e.downcast_ref::<crate::refusal::Refusal>().unwrap();
        assert_eq!(r.code, "unknown-handle");
        assert_eq!(r.detail["suggestions"], json!(["tall-tire"]));
    }
}
