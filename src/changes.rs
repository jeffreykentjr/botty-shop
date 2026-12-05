//! Maker requests and observations from the packaged game.
use super::*;

impl Session {
    pub(super) fn record(&self, collection: &str, key: &str) -> Result<Value> {
        Ok(serde_json::from_slice(&self.db.require(collection, key)?)?)
    }

    /// One review event, parsed into its type.
    pub(super) fn event(&self, key: &str) -> Result<Event> {
        records::parse("events", key, &self.db.require("events", key)?)
    }

    pub(super) fn related(&self, collection: &str, field: &str, value: &str) -> Result<Vec<Value>> {
        let mut rows = Vec::new();
        let keys = match self.db.keys_where(collection, field, value)? {
            Some(keys) => keys,
            None => self.db.keys(collection)?,
        };
        for key in keys {
            let row = self.record(collection, &key)?;
            if row[field] == value {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    pub(super) fn save(&self, collection: &str, key: &str, row: Value) -> Result<Value> {
        self.db.insert(collection, key, &encoded(&row)?)?;
        Ok(row)
    }

    pub(super) fn request(
        &self,
        name: String,
        baseline: String,
        brief: String,
        alternatives: Vec<String>,
    ) -> Result<Value> {
        slug(&name)?;
        self.candidate(&baseline)?;
        ensure!(
            !brief.trim().is_empty() && !alternatives.is_empty(),
            "Supply a brief and alternatives"
        );
        ensure!(
            alternatives.iter().all(|x| !x.trim().is_empty())
                && alternatives.iter().collect::<BTreeSet<_>>().len() == alternatives.len(),
            "Alternatives must be nonempty and unique"
        );
        self.save(
            "requests",
            &name,
            json!({"request":name,"baseline":baseline,"brief":brief,"alternatives":alternatives}),
        )
    }

    pub(super) fn resolve_request(
        &self,
        name: &str,
        alternative: &str,
        author: &str,
        verdict: Verdict,
        scope: &str,
        candidate: Option<String>,
    ) -> Result<Value> {
        let request = self.record("requests", name)?;
        ensure!(
            request["alternatives"]
                .as_array()
                .is_some_and(|xs| xs.contains(&json!(alternative))),
            "Unknown alternative"
        );
        ensure!(
            !author.trim().is_empty() && !scope.trim().is_empty(),
            "Supply author and scope"
        );
        if let Some(id) = &candidate {
            let order = &self.candidate(id)?["work_order"];
            ensure!(
                order["request"] == name,
                "Candidate belongs to another request"
            );
            ensure!(
                order["alternative"].is_null() || order["alternative"] == alternative,
                "Candidate implements alternative {}",
                order["alternative"].as_str().unwrap_or("")
            );
        }
        ensure!(
            !matches!(verdict, Verdict::Accept) || candidate.is_some(),
            "No candidate proposed for {name}:{alternative}; propose one with --request {name} --alternative {alternative}"
        );
        let key = digest(&encoded(&(name, alternative))?);
        self.save("request-decisions",&key,json!({"request":name,"alternative":alternative,"author":author,"verdict":verdict,"scope":scope,"candidate":candidate}))
    }

    /// The request, its decisions, and one row per candidate proposed for
    /// each alternative; an alternative nobody proposed gets an empty row.
    pub(super) fn show_request(&self, name: &str) -> Result<Value> {
        let mut request = self.record("requests", name)?;
        let decisions = self.related("request-decisions", "request", name)?;
        let mut proposals = Vec::new();
        for alternative in request["alternatives"]
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            let alternative = alternative.as_str().unwrap_or("");
            let decision = decisions.iter().find(|d| d["alternative"] == alternative);
            let verdict = decision.map_or(Value::Null, |d| d["verdict"].clone());
            let candidates = self.proposals(name, alternative)?;
            if candidates.is_empty() {
                proposals.push(
                    json!({"alternative":alternative,"candidate":null,"names":[],
                    "intent":null,"sha256":null,"verdict":verdict,"chosen":false}),
                );
            }
            for id in candidates {
                let bom = self.candidate(&id)?;
                let chosen = decision.is_some_and(|d| d["candidate"] == id.as_str());
                proposals.push(
                    json!({"alternative":alternative,"candidate":id,"names":self.names_of(&id)?,
                    "intent":bom["work_order"]["intent"],"sha256":bom["file"]["sha256"],
                    "verdict":verdict,"chosen":chosen}),
                );
            }
        }
        request["decisions"] = json!(decisions);
        request["proposals"] = json!(proposals);
        Ok(request)
    }

    pub(super) fn handoff(&self, scope: &str) -> Result<Value> {
        let mut choices = Vec::new();
        for decision in self.related("request-decisions", "scope", scope)? {
            let request = self.record(
                "requests",
                decision["request"].as_str().context("Missing request")?,
            )?;
            let mut row = json!({"request":request["request"],"brief":request["brief"],"baseline":request["baseline"],"decision":decision});
            if let Some(candidate) = decision["candidate"].as_str() {
                let bom = self.candidate(candidate)?;
                let base =
                    self.candidate(request["baseline"].as_str().context("Missing baseline")?)?;
                let changes = self.execute(Action::Compare {
                    before: request["baseline"].as_str().unwrap().into(),
                    after: candidate.into(),
                })?;
                row["trim"] = bom["trim"].clone();
                row["selected_parts"] = changes["selections"].clone();
                row["changed_inputs"] = changes["changed"].clone();
                if base["finish"] != bom["finish"] {
                    row["finish"] = json!({"from":base["finish"],"to":bom["finish"]});
                }
            }
            choices.push(row);
        }
        Ok(json!({"scope":scope,"choices":choices}))
    }

    pub(super) fn register_load(&self, event: &str, directory: &str) -> Result<Value> {
        slug(event)?;
        let read = |file: &str| -> Result<Vec<u8>> {
            let path = Path::new(directory).join(file);
            Ok(fs::read(
                self.local(path.to_str().context("Expected a UTF-8 path")?)?,
            )?)
        };
        let load_bytes = read("load.json")?;
        let load: Value = serde_json::from_slice(&load_bytes)?;
        // The packager signs load.json after the game run; a load counts
        // only with that signature from a signer pinned as a packager.
        let Ok(signed) = read("load.dsse.json") else {
            return Err(refusal(
                "unsigned-load",
                format!("{directory} has no load.dsse.json; sign load.json as a packager"),
                json!({"directory": directory}),
            ));
        };
        let envelope: Value = serde_json::from_slice(&signed)?;
        let (payload, packager) = provenance::opened(
            &envelope,
            provenance::LOAD_TYPE,
            &self.catalog()?.signers,
            provenance::PACKAGER,
        )?;
        refuse_unless!(
            payload == load_bytes,
            "invalid-signature",
            json!({"directory": directory}),
            "load.json differs from the load its packager signed"
        );
        let manifest: Value = serde_json::from_slice(&read("manifest.json")?)?;
        let recipe = read("recipe.json")?;
        let plan: Value = serde_json::from_slice(&recipe)?;
        let edition = load["edition"].as_str().context("Missing edition")?;
        let candidate = plan["candidate"]
            .as_str()
            .context("Missing recipe candidate")?;
        let staged = plan["subject"] == "staged";
        let expected = if staged {
            self.candidate(candidate)?["file"]["sha256"].clone()
        } else {
            let release = self.release(edition)?;
            ensure!(release.candidate == candidate, "Requested edition differs");
            json!(release.sha256)
        };
        let selected = load["selected_resource"]
            .as_str()
            .context("Missing selection")?;
        ensure!(
            matches!(selected, "requested.car" | "fallback.car"),
            "Unknown resource"
        );
        let package = digest(&read("track.pck")?);
        ensure!(
            manifest["sha256"] == package && load["package_sha256"] == package,
            "Package digest differs"
        );
        ensure!(
            digest(&recipe) == load["recipe_sha256"]
                && manifest["entries"]["recipe.json"] == load["recipe_sha256"],
            "Recipe digest differs"
        );
        ensure!(
            plan["edition"] == edition
                && load["candidate"] == candidate
                && load["requested_sha256"] == expected
                && plan["glb_sha256"] == expected,
            "Requested edition differs"
        );
        identifier(
            load["selected_sha256"]
                .as_str()
                .context("Missing selected digest")?,
        )?;
        ensure!(
            manifest["entries"][selected] == load["selected_sha256"],
            "Loaded resource differs from inventory"
        );
        let fallback = selected == "fallback.car";
        ensure!(
            load["fallback_reason"]
                .as_str()
                .is_some_and(|reason| reason.is_empty() != fallback),
            "Invalid fallback reason"
        );
        let mut row = load;
        if staged {
            row["trial_label"] = row["edition"].take();
            row["subject"] = json!("staged");
        }
        row["event"] = json!(event);
        row["packager"] = json!(packager);
        row["envelope"] = envelope;
        self.save("loads", event, row)
    }
}
