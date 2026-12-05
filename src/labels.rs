//! Maker labels for candidates and review records. A label is bound once, when its
//! record is created with `--name`. Every argument that takes a candidate also takes
//! an edition name or a candidate label, and every argument that takes a fit report,
//! observation or ruling also takes a label of that kind. References are rewritten to
//! digests before a command runs, so stored records only ever hold digests.
use super::*;

impl Session {
    /// Bind `name` to a record created by this command.
    pub(super) fn label(&self, name: Option<&str>, kind: &str, id: &str) -> Result<()> {
        let Some(name) = name else { return Ok(()) };
        slug(name)?;
        ensure!(
            identifier(name).is_err(),
            "Labels must be distinct from digests"
        );
        if kind == "candidate" && self.db.get("editions", name)?.is_some() {
            ensure!(
                self.subject(name)? == id,
                "Label {name} is an edition of another candidate"
            );
        }
        let record = encoded(&json!({"kind":kind,"id":id}))?;
        match self.db.get("labels", name)? {
            Some(existing) => ensure!(
                existing == record,
                "Label {name} already names another record"
            ),
            None => self.db.insert("labels", name, &record)?,
        }
        Ok(())
    }

    /// The record a label names, if `reference` is a label.
    fn labelled(&self, reference: &str) -> Result<Option<(String, String)>> {
        let Some(bytes) = self.db.get("labels", reference)? else {
            return Ok(None);
        };
        let row: Value = serde_json::from_slice(&bytes)?;
        let field = |key: &str| {
            row[key]
                .as_str()
                .map(str::to_owned)
                .context("Invalid label")
        };
        Ok(Some((field("kind")?, field("id")?)))
    }

    /// A digest, or the record a label of one of `kinds` names.
    fn reference(&self, kinds: &[&str], reference: &str) -> Result<String> {
        if identifier(reference).is_ok() {
            return Ok(reference.to_owned());
        }
        let wanted = kinds
            .iter()
            .map(|k| noun(k))
            .collect::<Vec<_>>()
            .join(" or ");
        match self.labelled(reference)? {
            Some((kind, id)) if kinds.contains(&kind.as_str()) => Ok(id),
            Some((kind, _)) => {
                anyhow::bail!("Label {reference} names {}, not {wanted}", noun(&kind))
            }
            None => {
                self.bound_later(reference)?;
                anyhow::bail!("No digest or label {reference} for {wanted}")
            }
        }
    }

    /// Under a read horizon, refuse a name the ledger binds only after it.
    fn bound_later(&self, reference: &str) -> Result<()> {
        let Some(seq) = self.db.horizon() else {
            return Ok(());
        };
        self.db.set_horizon(None);
        let later = ["editions", "labels"].map(|c| self.db.get(c, reference).map(|r| r.is_some()));
        self.db.set_horizon(Some(seq));
        let [edition, label] = later;
        ensure!(
            !edition?,
            "Edition {reference} was not published as of tx:{seq}"
        );
        ensure!(!label?, "Label {reference} was not bound as of tx:{seq}");
        Ok(())
    }

    /// A candidate digest, edition name or candidate label, as a candidate digest.
    pub(super) fn subject(&self, reference: &str) -> Result<String> {
        if identifier(reference).is_err()
            && let Some(bytes) = self.db.get("editions", reference)?
        {
            let release = self.frozen(reference, serde_json::from_slice(&bytes)?)?;
            return Ok(release["candidate"]
                .as_str()
                .context("Missing candidate")?
                .to_owned());
        }
        self.reference(&["candidate"], reference)
    }

    /// The fit sample behind `--reuse`: a sample digest, or a fit report digest or label.
    fn sample(&self, reference: &str) -> Result<String> {
        if identifier(reference).is_ok() && self.db.get("fit-samples", reference)?.is_some() {
            return Ok(reference.to_owned());
        }
        let report = self.record("fit-reports", &self.reference(&["fit-report"], reference)?)?;
        Ok(report["sample"]
            .as_str()
            .context("Missing sample")?
            .to_owned())
    }

    fn subjects(&self, references: Vec<String>, kinds: &[&str]) -> Result<Vec<String>> {
        references
            .iter()
            .map(|r| self.reference(kinds, r))
            .collect()
    }

    fn optional(&self, reference: Option<String>, kinds: &[&str]) -> Result<Option<String>> {
        reference.map(|r| self.reference(kinds, &r)).transpose()
    }

    /// An edition name as given, or the candidate a digest or label names.
    /// `history` and `why` report on an edition through its release record.
    fn shown(&self, reference: String) -> Result<String> {
        if identifier(&reference).is_ok() || self.db.get("editions", &reference)?.is_some() {
            Ok(reference)
        } else {
            self.reference(&["candidate"], &reference)
        }
    }

    /// Rewrite every reference in a request to the digest it names.
    pub(super) fn resolve(&self, action: Action) -> Result<Action> {
        use Action::*;
        const REPORT: &[&str] = &["fit-report"];
        const OBSERVATION: &[&str] = &["observation"];
        const RULING: &[&str] = &["ruling"];
        Ok(match action {
            Concession(mut grant) => {
                grant.candidate = self.subject(&grant.candidate)?;
                Concession(grant)
            }
            Check(mut s) => {
                ensure!(s.name.is_none(), "Only propose stores a candidate to label");
                s.baseline = s.baseline.map(|b| self.subject(&b)).transpose()?;
                Check(s)
            }
            Propose(mut s) => {
                s.baseline = s.baseline.map(|b| self.subject(&b)).transpose()?;
                Propose(s)
            }
            Stage { candidate, output } => Stage {
                candidate: self.subject(&candidate)?,
                output,
            },
            Compare { before, after } => Compare {
                before: self.subject(&before)?,
                after: self.subject(&after)?,
            },
            Evidence(mut o) => {
                o.candidate = self.subject(&o.candidate)?;
                o.context.source_observation =
                    self.optional(o.context.source_observation, OBSERVATION)?;
                o.context.fit_report = self.optional(o.context.fit_report, REPORT)?;
                Evidence(o)
            }
            Coverage { candidate, as_of } => Coverage {
                candidate: self.subject(&candidate)?,
                as_of,
            },
            Decide(mut d) => {
                d.candidate = self.subject(&d.candidate)?;
                d.support = self.subjects(d.support, OBSERVATION)?;
                d.supersedes = self.optional(d.supersedes, RULING)?;
                Decide(d)
            }
            Withdraw {
                candidate,
                record,
                author,
                reason,
            } => Withdraw {
                candidate: self.subject(&candidate)?,
                record: self.reference(&["observation", "ruling"], &record)?,
                author,
                reason,
            },
            History { candidate, as_of } => History {
                candidate: self.shown(candidate)?,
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
                candidate: self.subject(&candidate)?,
                requirement,
            },
            Publish(mut r) => {
                r.candidate = self.subject(&r.candidate)?;
                Publish(r)
            }
            InspectFit {
                candidate,
                plan,
                reuse,
                name,
            } => InspectFit {
                candidate: self.subject(&candidate)?,
                plan,
                reuse: reuse.map(|r| self.sample(&r)).transpose()?,
                name,
            },
            FirstArticle { mut article } => {
                article.report = self.reference(REPORT, &article.report)?;
                article.review = self.reference(RULING, &article.review)?;
                FirstArticle { article }
            }
            Substitutes { candidate, role } => Substitutes {
                candidate: self.subject(&candidate)?,
                role,
            },
            OpenNcr {
                name,
                report,
                characteristic,
                reason,
            } => OpenNcr {
                name,
                report: self.reference(REPORT, &report)?,
                characteristic,
                reason,
            },
            Reinspect {
                ncr,
                report,
                instruction,
            } => Reinspect {
                ncr,
                report: self.reference(REPORT, &report)?,
                instruction,
            },
            Holds { candidate, as_of } => Holds {
                candidate: self.subject(&candidate)?,
                as_of,
            },
            Schedule { mut order } => {
                order.baseline = self.subject(&order.baseline)?;
                order.candidate = self.subject(&order.candidate)?;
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
                candidate: self.subject(&candidate)?,
                pack,
                platform,
                build,
            },
            TraceForward { observation } => TraceForward {
                observation: self.reference(OBSERVATION, &observation)?,
            },
            Request {
                name,
                baseline,
                brief,
                alternatives,
            } => Request {
                name,
                baseline: self.subject(&baseline)?,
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
            } => ResolveRequest {
                request,
                alternative,
                author,
                verdict,
                scope,
                candidate: candidate.map(|c| self.subject(&c)).transpose()?,
            },
            other => other,
        })
    }
}

fn noun(kind: &str) -> String {
    match kind {
        "observation" => "an observation".into(),
        "fit-report" => "a fit report".into(),
        other => format!("a {other}"),
    }
}
