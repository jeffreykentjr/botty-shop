//! Effectivity, saved-car genealogy and evidence-backed impact queries.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, clap::Args)]
pub struct OrderSpec {
    /// Name for the scheduled change, such as winter-nose.
    name: String,
    /// Candidate or edition the builds use before the change, such as rally-v1.
    pub(super) baseline: String,
    /// Candidate or edition the builds use instead, such as rally-v2.
    pub(super) candidate: String,
    /// Who schedules it; must be the signer, such as maker.
    author: String,
    /// Why, such as "Revised grille".
    reason: String,
    /// Content pack, such as winter.
    #[arg(long)]
    pack: String,
    /// Platform, such as console.
    #[arg(long)]
    platform: String,
    /// First game build in the range, such as 1042.
    #[arg(long)]
    first: u64,
    /// Last game build in the range, inclusive, such as 1099.
    #[arg(long)]
    last: u64,
    /// Replace a prior order on the overlapping part of its range.
    #[arg(long)]
    supersedes: Option<String>,
}

impl Session {
    fn all(&self, collection: &str) -> Result<Vec<Value>> {
        self.db
            .keys(collection)?
            .iter()
            .map(|k| self.record(collection, k))
            .collect()
    }

    pub(super) fn schedule(&self, s: OrderSpec) -> Result<Value> {
        for field in [&s.name, &s.pack, &s.platform] {
            slug(field)?;
        }
        ensure!(
            s.first <= s.last && !s.author.trim().is_empty() && !s.reason.trim().is_empty(),
            "Invalid order range, author or reason"
        );
        let from = self.candidate(&s.baseline)?;
        let to = self.candidate(&s.candidate)?;
        ensure!(from["trim"] == to["trim"], "Order must target one trim");
        let mut changes = Map::new();
        let f = from["slots"]
            .as_object()
            .context("Missing baseline parts")?;
        let t = to["slots"].as_object().context("Missing target parts")?;
        for role in f.keys().chain(t.keys()) {
            if from["slots"][role] != to["slots"][role] {
                changes.insert(
                    role.clone(),
                    json!({"from":from["slots"][role],"to":to["slots"][role]}),
                );
            }
        }
        if from["finish"] != to["finish"] {
            changes.insert(
                "finish".into(),
                json!({"from":from["finish"],"to":to["finish"]}),
            );
        }
        ensure!(!changes.is_empty(), "Order makes no selection change");
        if let Some(prior) = &s.supersedes {
            let old = self.record("orders", prior)?;
            ensure!(
                old["pack"] == s.pack
                    && old["platform"] == s.platform
                    && old["trim"] == to["trim"]
                    && old["candidate"] == s.baseline,
                "Corrective order must start from the superseded selection"
            );
            ensure!(
                old["first"].as_u64().unwrap() <= s.last
                    && s.first <= old["last"].as_u64().unwrap(),
                "Superseding order must overlap its predecessor"
            );
            for (role, delta) in old["changes"]
                .as_object()
                .context("Invalid previous changes")?
            {
                changes.entry(role.clone()).or_insert_with(|| delta.clone());
            }
        }
        let mut row = serde_json::to_value(&s)?;
        row["trim"] = to["trim"].clone();
        row["changes"] = json!(changes);
        if let Some(old) = self.db.get("orders", &s.name)? {
            ensure!(
                old == encoded(&row)?,
                "Order already exists with different contents"
            );
            return Ok(row);
        }
        let mut replaced = BTreeSet::new();
        let mut prior = s.supersedes.clone();
        while let Some(id) = prior {
            ensure!(replaced.insert(id.clone()), "Invalid supersession cycle");
            prior = self.record("orders", &id)?["supersedes"]
                .as_str()
                .map(str::to_owned);
        }
        let existing = self.all("orders")?;
        // Applicability changes only at a start or immediately after an inclusive end.
        let mut boundaries = BTreeSet::from([s.first]);
        for old in &existing {
            if old["pack"] != s.pack || old["platform"] != s.platform || old["trim"] != to["trim"] {
                continue;
            }
            let first = old["first"].as_u64().unwrap();
            let after = old["last"].as_u64().unwrap().checked_add(1);
            for build in [Some(first), after].into_iter().flatten() {
                if (s.first..=s.last).contains(&build) {
                    boundaries.insert(build);
                }
            }
        }
        for build in boundaries {
            for old in Self::applicable_orders(
                &existing,
                to["trim"].as_str().unwrap(),
                &s.pack,
                &s.platform,
                build,
            ) {
                if replaced.contains(old["name"].as_str().unwrap()) {
                    continue;
                }
                for (role, change) in &changes {
                    if let Some(other) = old["changes"].get(role) {
                        crate::refusal::refuse_unless!(
                            other["to"] == change["to"],
                            "conflicting-order",
                            json!({"order": old["name"], "role": role, "build": build}),
                            "Conflicting order {} at {role} in build {build}",
                            old["name"].as_str().unwrap_or("")
                        );
                    }
                }
            }
        }
        self.save("orders", &s.name, row)
    }

    pub(super) fn active_orders(
        &self,
        trim: &str,
        pack: &str,
        platform: &str,
        build: u64,
    ) -> Result<Vec<Value>> {
        Ok(Self::applicable_orders(
            &self.all("orders")?,
            trim,
            pack,
            platform,
            build,
        ))
    }

    fn applicable_orders(
        orders: &[Value],
        trim: &str,
        pack: &str,
        platform: &str,
        build: u64,
    ) -> Vec<Value> {
        let matching: Vec<_> = orders
            .iter()
            .filter(|o| {
                o["trim"] == trim
                    && o["pack"] == pack
                    && o["platform"] == platform
                    && o["first"].as_u64().unwrap() <= build
                    && build <= o["last"].as_u64().unwrap()
            })
            .collect();
        let mut replaced = BTreeSet::new();
        for o in &matching {
            let mut prior = o["supersedes"].as_str();
            while let Some(name) = prior {
                if !replaced.insert(name) {
                    break;
                }
                prior = orders
                    .iter()
                    .find(|r| r["name"] == name)
                    .and_then(|r| r["supersedes"].as_str());
            }
        }
        matching
            .into_iter()
            .filter(|o| !replaced.contains(o["name"].as_str().unwrap()))
            .cloned()
            .collect()
    }

    pub(super) fn queue_job(
        &self,
        name: &str,
        candidate: &str,
        pack: &str,
        platform: &str,
        build: u64,
    ) -> Result<Value> {
        for id in [name, pack, platform] {
            slug(id)?;
        }
        let bom = self.candidate(candidate)?;
        let job = json!({"job":name,"candidate":candidate,"trim":bom["trim"],"pack":pack,"platform":platform,"build":build,"sha256":bom["file"]["sha256"]});
        if self.db.get("package-jobs", name)?.is_none() {
            let (_, conflicts) = self.check_orders(&bom, &job)?;
            crate::refusal::refuse_unless!(
                conflicts.is_empty(),
                "effectivity-conflict",
                json!({"conflicts": conflicts}),
                "Queued selection conflicts with effectivity:\n{}",
                describe_conflicts(&conflicts)
            );
        }
        self.save("package-jobs", name, job)
    }

    pub(super) fn check_orders(
        &self,
        bom: &Value,
        target: &Value,
    ) -> Result<(Vec<Value>, Vec<Value>)> {
        let orders = self.active_orders(
            bom["trim"].as_str().context("Missing trim")?,
            target["pack"].as_str().context("Missing pack")?,
            target["platform"].as_str().context("Missing platform")?,
            target["build"].as_u64().context("Missing build")?,
        )?;
        let mut conflicts = Vec::new();
        for order in &orders {
            for (role, change) in order["changes"].as_object().context("Missing changes")? {
                let selected = if role == "finish" {
                    &bom["finish"]
                } else {
                    &bom["slots"][role]
                };
                if *selected != change["to"] {
                    conflicts.push(json!({"order":order["name"],"position":role,"selected":selected,"required":change["to"]}));
                }
            }
        }
        Ok((orders, conflicts))
    }

    pub(super) fn package_queue(&self, order: Option<&str>) -> Result<Vec<Value>> {
        if let Some(name) = order {
            self.record("orders", name)?;
        }
        let mut result = Vec::new();
        for mut job in self.all("package-jobs")? {
            let bom = self.candidate(job["candidate"].as_str().unwrap())?;
            let (active, issues) = self.check_orders(&bom, &job)?;
            if order.is_some_and(|name| !active.iter().any(|o| o["name"] == name)) {
                continue;
            }
            job["status"] = json!(if issues.is_empty() {
                "selection current"
            } else {
                "requires restaging"
            });
            job["conflicts"] = json!(issues);
            result.push(job);
        }
        Ok(result)
    }

    pub(super) fn service(
        &self,
        instance: &str,
        event: &str,
        load: &str,
        previous: Option<&str>,
        reason: &str,
    ) -> Result<Value> {
        slug(instance)?;
        slug(event)?;
        ensure!(!reason.trim().is_empty(), "Service event needs a reason");
        let loaded = self.record("loads", load)?;
        let row = json!({"instance":instance,"event":event,"previous":previous,"load":load,"reason":reason,"edition":loaded["edition"],"installed_sha256":loaded["selected_sha256"],"package":loaded["package_sha256"]});
        if let Some(existing) = self.db.get("service-events", event)? {
            ensure!(existing == encoded(&row)?, "Conflicting service event");
            return Ok(row);
        }
        let history = self.service_history(instance)?;
        let current = history.last().and_then(|r| r["event"].as_str());
        crate::refusal::refuse_unless!(
            current == previous,
            "save-changed",
            json!({"instance": instance, "current": current}),
            "Save changed; supply current event as --previous"
        );
        self.save("service-events", event, row)
    }

    pub(super) fn service_history(&self, instance: &str) -> Result<Vec<Value>> {
        let mut events = self.related("service-events", "instance", instance)?;
        let mut line: Vec<Value> = Vec::new();
        while !events.is_empty() {
            let previous = line.last().and_then(|r| r["event"].as_str());
            let i = events
                .iter()
                .position(|e| e["previous"].as_str() == previous)
                .context("Broken installation history")?;
            line.push(events.swap_remove(i));
        }
        Ok(line)
    }

    fn selections(&self, bom: &Value, part: &str) -> Vec<String> {
        let mut paths = Vec::new();
        if let Some(slots) = bom["slots"].as_object() {
            paths.extend(
                slots
                    .iter()
                    .filter(|(_, s)| s["id"] == part)
                    .map(|(role, _)| role.clone()),
            );
        }
        if let Some(assemblies) = bom["assemblies"].as_object() {
            paths.extend(
                assemblies
                    .iter()
                    .filter(|(_, s)| **s == part)
                    .map(|(role, _)| role.clone()),
            );
        }
        paths
    }

    pub(super) fn impact(&self, part: &str) -> Result<Value> {
        let mut released = Vec::new();
        let mut candidates = Vec::new();
        let mut observed = Vec::new();
        let mut saves = Vec::new();
        let mut bytes = Map::<Vec<(String, Vec<String>)>>::new();
        for name in self.db.keys("editions")? {
            let r = self.release(&name)?;
            let paths = self.selections(&r.bom, part);
            bytes
                .entry(r.sha256.clone())
                .or_default()
                .push((name.clone(), paths.clone()));
            let loads = self.related("loads", "edition", &name)?;
            released.push(json!({"edition":name,"candidate":r.candidate,"design_paths":paths,"installation":if loads.is_empty(){"unknown"}else{"observed"},"loads":loads.iter().map(|l|&l["event"]).collect::<Vec<_>>()}));
        }
        for load in self.all("loads")? {
            let sha = load["selected_sha256"].as_str().context("Invalid load")?;
            let mut possible = bytes.get(sha).cloned().unwrap_or_default();
            if load["edition"].is_string()
                && sha == load["requested_sha256"].as_str().unwrap_or("")
                && load["fallback_reason"] == ""
            {
                possible.retain(|(ed, _)| *ed == load["edition"]);
            }
            let status = if possible.is_empty() {
                "unknown"
            } else if possible.iter().all(|(_, p)| !p.is_empty()) {
                "affected"
            } else if possible.iter().all(|(_, p)| p.is_empty()) {
                "unaffected"
            } else {
                "unknown"
            };
            observed.push(json!({"load":load["event"],"package":load["package_sha256"],"selected_sha256":sha,"possible_editions_and_paths":possible,"status":status}));
        }
        // An edition that does not select the part stays only if one of its
        // loads ran bytes that carry it.
        released.retain(|r| {
            r["design_paths"].as_array().is_some_and(|p| !p.is_empty())
                || r["loads"].as_array().into_iter().flatten().any(|l| {
                    observed
                        .iter()
                        .any(|o| o["load"] == *l && o["status"] == "affected")
                })
        });
        for id in self.db.chronological("candidates")? {
            let paths = self.selections(&self.candidate(&id)?, part);
            if !paths.is_empty() {
                let editions: Vec<String> = released
                    .iter()
                    .filter(|r| r["candidate"] == id.as_str())
                    .filter_map(|r| r["edition"].as_str().map(str::to_owned))
                    .collect();
                candidates.push(
                    json!({"candidate":id,"paths":paths,"names":self.names_of(&id)?,
                    "status":self.status_of(&id, &editions)?}),
                );
            }
        }
        let instances: BTreeSet<_> = self
            .all("service-events")?
            .into_iter()
            .filter_map(|v| v["instance"].as_str().map(str::to_owned))
            .collect();
        for instance in instances {
            let mut line = self.service_history(&instance)?;
            for event in &mut line {
                let obs = observed
                    .iter()
                    .find(|o| o["load"] == event["load"])
                    .context("Unknown service load")?;
                event["status"] = obs["status"].clone();
            }
            saves.push(json!({"instance":instance,"current":line.last(),"history":line}));
        }
        let mut orders = Vec::new();
        for mut order in self.all("orders")? {
            let before =
                self.selections(&self.candidate(order["baseline"].as_str().unwrap())?, part);
            let after =
                self.selections(&self.candidate(order["candidate"].as_str().unwrap())?, part);
            if !before.is_empty() || !after.is_empty() {
                order["baseline_paths"] = json!(before);
                order["candidate_paths"] = json!(after);
                orders.push(order);
            }
        }
        Ok(
            json!({"part":part,"candidates":candidates,"editions":released,"loads":observed,"saves":saves,"orders":orders}),
        )
    }
}

/// One line per conflict: the effectivity record, the occurrence, and the
/// revision it requires against the one the candidate selects.
pub(super) fn describe_conflicts(conflicts: &[Value]) -> String {
    let id = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Object(o) => o
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| v.to_string()),
        _ => v.to_string(),
    };
    conflicts
        .iter()
        .map(|c| {
            format!(
                "  {}: {} requires {}, candidate selects {}",
                c["order"].as_str().unwrap_or("?"),
                c["position"].as_str().unwrap_or("?"),
                id(&c["required"]),
                id(&c["selected"])
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
