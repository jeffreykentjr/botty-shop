//! Supplier first-use qualification applies to an inspected fitment on a specific chassis.
use super::*;

#[derive(Debug, Serialize, Deserialize, JsonSchema, clap::Args)]
pub struct ArticleSpec {
    /// Name for the approval, such as rear-turbine.
    name: String,
    /// The trial candidate, such as rim-trial.
    pub(super) candidate: String,
    /// Position the supplier part fills, such as WheelRL__Rim.
    pub(super) role: String,
    /// Who approves it; must be the signer, such as maker.
    author: String,
    /// The fit report; defaults to the trial's one passing report for the position.
    #[arg(long)]
    pub(super) report: Option<String>,
    /// The engine acceptance; defaults to the decision standing on car.engine.
    #[arg(long)]
    pub(super) review: Option<String>,
}

impl Session {
    pub(super) fn first_article(&self, a: ArticleSpec) -> Result<Value> {
        slug(&a.name)?;
        ensure!(!a.author.trim().is_empty(), "Name the approving maker");
        let report_id = a.report.clone().context("Missing fit report")?;
        let review = a.review.clone().context("Missing engine review")?;
        let report = self.record("fit-reports", &report_id)?;
        let candidate = report["candidate"]
            .as_str()
            .context("Missing inspected car")?;
        ensure!(
            candidate == a.candidate,
            "Fit report {} measured {}, not {}",
            &report_id[..7],
            self.display(candidate),
            self.display(&a.candidate)
        );
        let trial = self.candidate(candidate)?;
        let baseline = trial["work_order"]["baseline"]
            .as_str()
            .context("Trial needs a baseline")?;
        let original = self.candidate(baseline)?;
        let new = &trial["slots"][&a.role];
        let old = &original["slots"][&a.role];
        ensure!(
            !new.is_null()
                && !old.is_null()
                && new["id"] != old["id"]
                && new["part"]["kind"] == old["part"]["kind"],
            "Expected a substitute at the named position"
        );
        ensure!(
            report["status"] == "pass"
                && report["scope"].as_str().and_then(|s| s.split('.').next())
                    == Some(a.role.as_str()),
            "Expected a passing plan for the selected position"
        );
        let mut roles = BTreeSet::new();
        for finding in report["findings"]
            .as_array()
            .context("Missing measurements")?
        {
            for role in finding["roles"].as_array().unwrap() {
                roles.insert(role.as_str().unwrap());
            }
        }
        ensure!(
            roles.contains(a.role.as_str()),
            "Plan did not measure this occurrence"
        );
        let h = self.history(candidate)?;
        ensure!(
            h.scope(&review) == Some("car.engine") && self.article_review_live(&h, &review)?,
            "Expected a live grounded engine acceptance"
        );
        roles.insert("Body");
        let interfaces:Map<_>=roles.iter().filter(|role| **role!=a.role).map(|role|(role.to_string(),
            json!({"part":trial["slots"][role]["id"],"mount":trial["file"]["signatures"][format!("mount:{role}")]}))).collect();
        self.save("first-articles",&a.name,json!({"name":a.name,"role":a.role,"candidate":candidate,"report":report_id,"plan":report["plan"],"review":review,"author":a.author,
            "trim":trial["trim"],"replaces":old["id"],"substitute":new["id"],"interfaces":interfaces,
            "baseline_mount":original["file"]["signatures"][format!("mount:{}",a.role)],
            "selection":new,"trial_mount":trial["file"]["signatures"][format!("mount:{}",a.role)]}))
    }

    fn article_review_live(&self, h: &History, review: &str) -> Result<bool> {
        if !h
            .current
            .iter()
            .any(|r| r.id == review && r.status == records::Standing::Accept)
        {
            return Ok(false);
        }
        let Some(record) = h.records.get(review).and_then(Event::ruling) else {
            return Ok(false);
        };
        let dead = quality::withdrawn(&h.records, &h.order);
        let inspected: Vec<String> = record
            .support
            .iter()
            .filter(|id| {
                let e = h.records.get(*id).and_then(Event::observation);
                !dead.contains(*id)
                    && e.is_some_and(|o| {
                        o.attachment.is_some() && o.engine.as_deref().is_some_and(|s| !s.is_empty())
                    })
            })
            .cloned()
            .collect();
        Ok(!inspected.is_empty()
            && self.covered(
                &self.catalog()?.policy,
                "car.engine",
                &record.author,
                &inspected,
                h,
            )?)
    }

    pub(super) fn substitutes(&self, candidate: &str, role: &str) -> Result<Value> {
        let car = self.candidate(candidate)?;
        ensure!(!car["slots"][role].is_null(), "Unknown position");
        let mut approved = Vec::new();
        for article in self.related("first-articles", "role", role)? {
            if article["trim"] != car["trim"]
                || article["replaces"] != car["slots"][role]["id"]
                || article["baseline_mount"] != car["file"]["signatures"][format!("mount:{role}")]
            {
                continue;
            }
            let interfaces = article["interfaces"].as_object().unwrap();
            if !interfaces.iter().all(|(r, v)| {
                v["part"] == car["slots"][r]["id"]
                    && v["mount"] == car["file"]["signatures"][format!("mount:{r}")]
            }) {
                continue;
            }
            let h = self.history(article["candidate"].as_str().unwrap())?;
            if self.article_review_live(&h, article["review"].as_str().unwrap())?
                && h.blockers.is_empty()
                && self
                    .holds(article["candidate"].as_str().unwrap())?
                    .is_empty()
            {
                approved.push(article);
            }
        }
        Ok(json!({"candidate":candidate,"role":role,"approved":approved}))
    }

    pub(super) fn successor(&self, old: &str, new: &str, reason: &str) -> Result<Value> {
        ensure!(
            old != new && !reason.trim().is_empty(),
            "Supply different revisions and a reason"
        );
        let catalog = self.catalog()?;
        if let (Some(a), Some(b)) = (old.strip_prefix("finish:"), new.strip_prefix("finish:")) {
            let mut found = Vec::new();
            for name in [a, b] {
                ensure!(name.contains('@'), "Finish needs a revision");
                self.bind_definition(
                    "finish-revisions",
                    name,
                    catalog.finishes.get(name).context("Unknown finish")?,
                    true,
                    &mut found,
                )?;
            }
            PreflightReport::check(found)?;
        } else {
            let a = catalog.parts.get(old).context("Unknown previous part")?;
            let b = catalog.parts.get(new).context("Unknown successor")?;
            ensure!(
                a.kind == b.kind
                    && self.db.get("parts", old)?.is_some()
                    && self.db.get("parts", new)?.is_some(),
                "Both revisions must have a fitted binding of the same kind"
            );
        }
        let mut seen = BTreeSet::from([old.to_owned()]);
        let mut current = new.to_owned();
        loop {
            crate::refusal::refuse_unless!(
                seen.insert(current.clone()),
                "cyclic-supersession",
                json!({"previous": old, "successor": new}),
                "Cyclic supersession: {new} already leads back to {old}"
            );
            let Some(bytes) = self.db.get("successors", &current)? else {
                break;
            };
            let record: Value = serde_json::from_slice(&bytes)?;
            current = record["successor"]
                .as_str()
                .context("Invalid successor")?
                .to_owned();
        }
        self.save(
            "successors",
            old,
            json!({"previous":old,"successor":new,"reason":reason}),
        )
    }
}
