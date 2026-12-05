//! Trace the grounds frozen at publication and the release bytes loaded in a save.
use super::*;

impl Session {
    pub(super) fn trace_forward(&self, ground: &str) -> Result<Value> {
        let source = self.record("events", ground)?;
        ensure!(source["type"] == "observation", "Expected an observation");
        let subject = source["candidate"].as_str().context("Missing candidate")?;
        let (chain, events) = self.events(subject)?;
        let dead = quality::withdrawn(&events, &chain);
        let derived = quality::derived(&events, &chain, ground);
        let current = self.history(subject)?;
        let mut editions = Vec::new();
        let mut by_hash = Map::<Vec<(String, bool)>>::new();
        for name in self.db.keys("editions")? {
            let release = self.frozen(&name, self.record("editions", &name)?)?;
            let mut cited = Vec::new();
            if release["candidate"] == subject {
                for ruling in release["dispositions"]
                    .as_array()
                    .context("Missing decisions")?
                {
                    let key = ruling["id"].as_str().context("Missing ruling")?;
                    let support = events[key]["support"]
                        .as_array()
                        .context("Missing support")?;
                    if support
                        .iter()
                        .any(|s| s.as_str().is_some_and(|g| derived.contains(g)))
                    {
                        let now = current["current"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|c| c["id"] == key);
                        cited.push(json!({"decision":key,"handle":self.display(key),"at_release":ruling,"current":now,"cited":support,
                            "live":support.iter().filter(|s|!dead.contains(s.as_str().unwrap_or(""))).collect::<Vec<_>>()}));
                    }
                }
            }
            let used = !cited.is_empty();
            by_hash
                .entry(release["sha256"].as_str().unwrap().into())
                .or_default()
                .push((name.clone(), used));
            let seen = self.related("loads", "edition", &name)?;
            editions.push(json!({"edition":name,"ground_cited":used,"decisions":cited,
                "installation": if seen.is_empty(){"unknown"}else{"observed"} }));
        }
        let mut installations = Vec::new();
        for id in self.db.keys("loads")? {
            let load = self.record("loads", &id)?;
            let mut possible = by_hash
                .get(load["selected_sha256"].as_str().unwrap())
                .cloned()
                .unwrap_or_default();
            if load["edition"].is_string()
                && load["requested_sha256"] == load["selected_sha256"]
                && load["fallback_reason"] == ""
            {
                possible.retain(|(name, _)| load["edition"] == *name);
            }
            let status = if possible.is_empty() {
                "unknown"
            } else if possible.iter().all(|(_, uses)| *uses) {
                "affected"
            } else if possible.iter().all(|(_, uses)| !*uses) {
                "unaffected"
            } else {
                "unknown"
            };
            installations.push(json!({"load":id,"selected_sha256":load["selected_sha256"],"possible_editions":possible,
                "status":status,"service_events":self.related("service-events","load",&id)?}));
        }
        let mut flips = Value::Null;
        if !dead.contains(ground) {
            let policy = self.catalog()?.policy;
            let now = self.evidence_gate(&policy, &current, &[], None)?;
            let mut released = Vec::new();
            for name in self.db.keys("editions")? {
                let release = self.frozen(&name, self.record("editions", &name)?)?;
                if release["candidate"] == subject {
                    released.push(release);
                }
            }
            flips = self.if_withdrawn(&policy, &current, &[], &now, ground, &released)?;
        }
        Ok(
            json!({"observation":ground,"handle":self.display(ground),"candidate":subject,"scope":source["scope"],
            "note":source["note"],"withdrawn":dead.contains(ground),"dependent_observations":derived,
            "if_withdrawn":flips,"editions":editions,"installations":installations}),
        )
    }

    pub(super) fn trace_back(&self, instance: &str) -> Result<Value> {
        let mut history = self.service_history(instance)?;
        for event in &mut history {
            let load = self.record("loads", event["load"].as_str().context("Missing load")?)?;
            let mut origins = Vec::new();
            for name in self.db.keys("editions")? {
                let release = self.frozen(&name, self.record("editions", &name)?)?;
                if release["sha256"] != load["selected_sha256"] {
                    continue;
                }
                if load["edition"].is_string()
                    && load["requested_sha256"] == load["selected_sha256"]
                    && load["fallback_reason"] == ""
                    && load["edition"] != name
                {
                    continue;
                }
                let h = self.history(release["candidate"].as_str().unwrap())?;
                origins.push(json!({"edition":name,"receipt":release["receipt_id"],"candidate":release["candidate"],
                    "at_release":release["dispositions"],"current":h["current"],"grounds":h["records"]}));
            }
            event["observed_load"] = load;
            event["possible_releases"] = json!(origins);
        }
        Ok(json!({"instance":instance,"history":history}))
    }
}
