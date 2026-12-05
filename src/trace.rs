//! Export one candidate's review chain for one requirement as a Dive trace
//! over the variables of `models/Release.tla`, so `dive validate-trace` can
//! check that what the service recorded is a behavior of the model.
use super::*;
use botty_release::model::{Disposition, Frozen, Grounds};
use botty_release::review::Review;
use botty_release::support::{self, Citation, Decision, Verdict as Recorded};

impl Session {
    /// Each record that changes the model state becomes one step, labeled
    /// with the action it performs: the proposal is `Propose`, an observation
    /// of the requirement `Inspect`, a ruling on it `Decide`, a withdrawal of
    /// a ruling `Reopen` and a withdrawal of an observation `Withdraw`.
    /// Records that leave the state unchanged, such as those on other
    /// requirements, add no step. The candidate's first edition adds a
    /// `Publish` step after the last record it froze, with the decision and
    /// policy its release record stores; the model has one edition. A
    /// requirement the release policy does not gate starts with `Policy`,
    /// since the model starts with the inspection required. The model state
    /// after every record comes from the verified `Review::state`. The model
    /// withdraws one ground per step, so a withdrawal that also reaches an
    /// observation interpreted from the one it names takes one step per ground.
    pub(super) fn trace(&self, subject: &str, requirement: &str) -> Result<Value> {
        let candidate = match self.db.get("editions", subject)? {
            Some(bytes) => self.frozen(subject, serde_json::from_slice(&bytes)?)?["candidate"]
                .as_str()
                .context("Missing candidate")?
                .to_owned(),
            None => subject.to_owned(),
        };
        let candidate = candidate.as_str();
        self.scope(candidate, requirement)?;
        let (order, events) = self.events(candidate)?;
        let mut first: Option<(usize, Value)> = None;
        for name in self.db.keys("editions")? {
            let release = self.frozen(&name, self.record("editions", &name)?)?;
            if release["candidate"] != candidate {
                continue;
            }
            let then: Vec<String> = serde_json::from_value(release["review_order"].clone())?;
            ensure!(
                order.starts_with(&then),
                "Review chain diverges from its released baseline"
            );
            if first.as_ref().is_none_or(|(seen, _)| then.len() < *seen) {
                first = Some((then.len(), release));
            }
        }
        let policy: ReleasePolicy = match &first {
            Some((_, release)) => serde_json::from_value(release["policy"].clone())?,
            None => self.catalog()?.policy,
        };
        let required = quality::gated(&policy).iter().any(|s| s == requirement);
        let review = quality::ReviewChain::new(&events, &order)?;
        let records = review.records();
        let mut state = Review::new();
        let mut last = state.state();
        let mut rows = vec![botty_release::trace::row(&last, None)];
        let mut step = |state: &Review, action: &str, rows: &mut Vec<String>| {
            let now = state.state();
            if now == last {
                return;
            }
            let both = |g: Grounds| g.a && g.b;
            let neither = |g: Grounds| !g.a && !g.b;
            if action == "Withdraw" && neither(last.withdrawn) && both(now.withdrawn) {
                let mut between = last;
                between.withdrawn.a = true;
                rows.push(botty_release::trace::row(&between, Some(action)));
            }
            rows.push(botty_release::trace::row(&now, Some(action)));
            last = now;
        };
        if !required {
            state.required = false;
            step(&state, "Policy", &mut rows);
        }
        for (i, id) in order.iter().enumerate() {
            let e = &events[id];
            state.chain.push(records[i]);
            let ours = e["scope"] == requirement;
            let action = match e["type"].as_str() {
                Some("proposal") => {
                    state.proposed = true;
                    "Propose"
                }
                Some("observation") if ours => {
                    if state.ground_a.is_none() {
                        state.ground_a = Some(i);
                    } else if state.ground_b.is_none() {
                        state.ground_b = Some(i);
                    } else {
                        anyhow::bail!(
                            "{requirement} has more than two observations; the model has two"
                        )
                    }
                    "Inspect"
                }
                Some("ruling") if ours => {
                    let ruling = review
                        .rulings
                        .iter()
                        .find(|r| r.position == i)
                        .context("Missing ruling")?;
                    state.decisions.push(Decision {
                        record: i,
                        scope: 0,
                        verdict: ruling.verdict,
                        cited: ruling
                            .cited
                            .iter()
                            .map(|c| Citation {
                                record: review.citation(c),
                                applicable: true,
                            })
                            .collect(),
                        waived: false,
                    });
                    "Decide"
                }
                Some("withdrawal") => match e["withdraws"].as_str().map(|w| &events[w]["type"]) {
                    Some(kind) if kind == "ruling" => "Reopen",
                    _ => "Withdraw",
                },
                _ => "",
            };
            step(&state, action, &mut rows);
            if let Some((seen, release)) = &first
                && *seen == i + 1
            {
                state.frozen = frozen(release, requirement, required, &review, &records[..=i])?;
                step(&state, "Publish", &mut rows);
            }
        }
        let document = botty_release::trace::document(&rows);
        Ok(serde_json::from_str(&document)?)
    }
}

/// What the release record froze for the requirement: the policy, the
/// verdict of the decision it disposed of, whether that decision cited
/// evidence, and whether any cited evidence was live in the frozen chain.
fn frozen(
    release: &Value,
    requirement: &str,
    required: bool,
    review: &quality::ReviewChain,
    seen: &[support::Record],
) -> Result<Frozen> {
    let disposition = release["dispositions"]
        .as_array()
        .context("Missing dispositions")?
        .iter()
        .find(|d| d["scope"] == requirement);
    let Some(disposition) = disposition else {
        return Ok(Frozen {
            policy: required,
            decision: Disposition::Open,
            claimed: false,
            evidence: false,
        });
    };
    let ruling = review
        .rulings
        .iter()
        .find(|r| disposition["id"] == r.id)
        .context("Disposition names no ruling")?;
    let dead = support::withdrawn(seen, None);
    Ok(Frozen {
        policy: required,
        decision: match ruling.verdict {
            Recorded::Accept => Disposition::Accept,
            Recorded::Reject => Disposition::Reject,
        },
        claimed: !ruling.cited.is_empty(),
        evidence: ruling
            .cited
            .iter()
            .any(|c| support::is_live(&dead, review.citation(c))),
    })
}
