//! `list` and `show`: what the ledger holds, in rows a person can scan and a
//! summary of any one thing a handle names.
use super::*;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Candidates,
    Editions,
    Reports,
    Ncrs,
    Requests,
}

/// Row filters for `list`. Each applies only where it means something.
pub(super) struct Filter {
    pub candidate: Option<String>,
    pub edition: Option<String>,
    pub part: Option<String>,
    pub scope: Option<String>,
    pub trim: Option<String>,
}

/// Whether a BOM selects a part revision anywhere.
fn selects(bom: &Value, part: &str) -> bool {
    let slot = bom["slots"]
        .as_object()
        .is_some_and(|slots| slots.values().any(|s| s["id"] == part));
    let assembly = bom["assemblies"]
        .as_object()
        .is_some_and(|nested| nested.values().any(|id| *id == part));
    slot || assembly
}

impl Session {
    pub(super) fn list(&self, kind: Kind, f: &Filter) -> Result<Value> {
        let allowed: &[&str] = match kind {
            Kind::Candidates | Kind::Editions => &["candidate", "edition", "part", "trim"],
            Kind::Reports => &["candidate", "scope", "trim"],
            Kind::Ncrs | Kind::Requests => &["candidate"],
        };
        for (flag, given) in [
            ("candidate", f.candidate.is_some()),
            ("edition", f.edition.is_some()),
            ("part", f.part.is_some()),
            ("scope", f.scope.is_some()),
            ("trim", f.trim.is_some()),
        ] {
            ensure!(
                !given || allowed.contains(&flag),
                "list {} does not filter by --{flag}",
                serde_json::to_value(kind)?.as_str().unwrap_or("")
            );
        }
        let rows = match kind {
            Kind::Candidates => self.candidate_rows(f)?,
            Kind::Editions => self.edition_rows(f)?,
            Kind::Reports => self.report_rows(f)?,
            Kind::Ncrs => self.ncr_rows(f)?,
            Kind::Requests => self.request_rows(f)?,
        };
        Ok(json!(rows))
    }

    /// Editions that release a candidate, in publication order.
    fn editions_of(&self, candidate: &str) -> Result<Vec<String>> {
        let mut found = Vec::new();
        for edition in self.db.chronological("editions")? {
            if self.record("editions", &edition)?["candidate"] == candidate {
                found.push(edition);
            }
        }
        Ok(found)
    }

    /// A candidate's status, in this order of precedence: released, held by
    /// an open nonconformance, rejected, needs-review, ready to publish, open.
    pub(super) fn status_of(&self, candidate: &str, editions: &[String]) -> Result<&'static str> {
        if !editions.is_empty() {
            return Ok("released");
        }
        if !self.holds(candidate)?.is_empty() {
            return Ok("held");
        }
        let h = self.history(candidate)?;
        let statuses: Vec<&str> = h["current"]
            .as_array()
            .context("Missing decisions")?
            .iter()
            .filter_map(|d| d["status"].as_str())
            .collect();
        if statuses.contains(&"reject") {
            return Ok("rejected");
        }
        if statuses.contains(&"needs-review") {
            return Ok("needs-review");
        }
        let gate = self.evidence_gate(&self.catalog()?.policy, &h, &[], None)?;
        Ok(if gate.open { "ready" } else { "open" })
    }

    fn candidate_rows(&self, f: &Filter) -> Result<Vec<Value>> {
        let mut rows = Vec::new();
        for id in self.db.chronological("candidates")? {
            if f.candidate.as_ref().is_some_and(|c| *c != id) {
                continue;
            }
            let bom = self.candidate(&id)?;
            if f.trim.as_ref().is_some_and(|t| bom["trim"] != t.as_str())
                || f.part.as_ref().is_some_and(|p| !selects(&bom, p))
            {
                continue;
            }
            let editions = self.editions_of(&id)?;
            if f.edition.as_ref().is_some_and(|e| !editions.contains(e)) {
                continue;
            }
            let order = &bom["work_order"];
            rows.push(
                json!({"candidate":id,"handle":self.display(&id),"names":self.names_of(&id)?,
                "editions":editions,"status":self.status_of(&id, &editions)?,"trim":bom["trim"],
                "intent":order["intent"],"baseline":order["baseline"],"request":order["request"],
                "alternative":order["alternative"],"sha256":bom["file"]["sha256"]}),
            );
        }
        Ok(rows)
    }

    /// Whether any decision on an edition's candidate differs from the
    /// dispositions its release record froze.
    fn changed_since(&self, release: &Value) -> Result<bool> {
        let candidate = release["candidate"].as_str().context("Missing candidate")?;
        let now = self.history(candidate)?;
        Ok(release["dispositions"] != now["current"])
    }

    fn edition_rows(&self, f: &Filter) -> Result<Vec<Value>> {
        let mut rows = Vec::new();
        for edition in self.db.chronological("editions")? {
            if f.edition.as_ref().is_some_and(|e| *e != edition) {
                continue;
            }
            let release = self.frozen(&edition, self.record("editions", &edition)?)?;
            if f.candidate
                .as_ref()
                .is_some_and(|c| release["candidate"] != c.as_str())
                || f.trim
                    .as_ref()
                    .is_some_and(|t| release["bom"]["trim"] != t.as_str())
                || f.part
                    .as_ref()
                    .is_some_and(|p| !selects(&release["bom"], p))
            {
                continue;
            }
            rows.push(json!({"edition":edition,"candidate":release["candidate"],"trim":release["bom"]["trim"],
                "sha256":release["sha256"],"receipt_id":release["receipt_id"],"glb":release["glb"],
                "target":release["target"],"published_unix_ms":release["published_unix_ms"],
                "changed_since_release":self.changed_since(&release)?}));
        }
        Ok(rows)
    }

    fn report_rows(&self, f: &Filter) -> Result<Vec<Value>> {
        let mut rows = Vec::new();
        for id in self.db.chronological("fit-reports")? {
            let r = self.record("fit-reports", &id)?;
            let candidate = r["candidate"].as_str().unwrap_or("");
            if f.candidate.as_ref().is_some_and(|c| c != candidate)
                || f.scope.as_ref().is_some_and(|s| r["scope"] != s.as_str())
                || f.trim.as_ref().is_some_and(|t| {
                    self.candidate(candidate)
                        .map(|b| b["trim"] != t.as_str())
                        .unwrap_or(true)
                })
            {
                continue;
            }
            let failed: Vec<&Value> = r["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|x| x["status"] == "fail")
                .map(|x| &x["characteristic"])
                .collect();
            rows.push(json!({"report":id,"candidate":candidate,"names":self.names_of(candidate)?,"scope":r["scope"],"revision":r["revision"],
                "plan":r["plan"],"sample":r["sample"],"status":r["status"],"failed":failed}));
        }
        Ok(rows)
    }

    fn ncr_rows(&self, f: &Filter) -> Result<Vec<Value>> {
        let mut rows = Vec::new();
        for name in self.db.chronological("nonconformances")? {
            let ncr = self.record("nonconformances", &name)?;
            if f.candidate
                .as_ref()
                .is_some_and(|c| ncr["candidate"] != c.as_str())
            {
                continue;
            }
            let repairs: Vec<Value> = self
                .related("repairs", "ncr", &name)?
                .into_iter()
                .map(|r| r["candidate"].clone())
                .collect();
            let status = if repairs.is_empty() {
                "open"
            } else {
                "repaired"
            };
            rows.push(json!({"ncr":name,"candidate":ncr["candidate"],"characteristic":ncr["characteristic"],
                "reason":ncr["reason"],"report":ncr["report"],"status":status,"repairs":repairs}));
        }
        Ok(rows)
    }

    fn request_rows(&self, f: &Filter) -> Result<Vec<Value>> {
        let mut rows = Vec::new();
        for name in self.db.chronological("requests")? {
            let request = self.show_request(&name)?;
            let mentions = |c: &str| {
                request["baseline"] == c
                    || request["proposals"]
                        .as_array()
                        .is_some_and(|ps| ps.iter().any(|p| p["candidate"] == c))
            };
            if f.candidate.as_ref().is_some_and(|c| !mentions(c)) {
                continue;
            }
            let decided = request["decisions"].as_array().map_or(0, Vec::len);
            rows.push(
                json!({"request":name,"baseline":request["baseline"],"brief":request["brief"],
                "alternatives":request["alternatives"],"decided":decided}),
            );
        }
        Ok(rows)
    }

    /// Summarize whatever a handle names: an edition, a candidate, a review
    /// record or a fit report.
    pub(super) fn show(&self, handle: &str) -> Result<Value> {
        if self.db.get("editions", handle)?.is_some() {
            return self.show_edition(handle);
        }
        if handle.contains('/') || handle.contains(':') {
            let id = self.record_handle(handle, None)?;
            return self.show_record(&id);
        }
        if self.db.get("names", handle)?.is_some() {
            return self.show_candidate(&self.candidate_handle(handle)?);
        }
        use handles::{CANDIDATES, RECORDS, REPORTS};
        match self.one_prefix(handle, &[CANDIDATES, RECORDS, REPORTS])? {
            Some((kind, id)) if kind == RECORDS.1 => return self.show_record(&id),
            Some((kind, id)) if kind == REPORTS.1 => return self.show_report(&id),
            Some((_, id)) => return self.show_candidate(&id),
            None => {}
        }
        self.show_candidate(&self.candidate_handle(handle)?)
    }

    /// Decisions side by side: as an edition's release record froze them and
    /// as they stand now.
    fn decision_pairs(&self, release: &Value, now: &Value) -> Vec<Value> {
        let mut scopes: Vec<String> = Vec::new();
        for list in [&release["dispositions"], &now["current"]] {
            for d in list.as_array().into_iter().flatten() {
                if let Some(scope) = d["scope"].as_str()
                    && !scopes.iter().any(|s| s == scope)
                {
                    scopes.push(scope.to_owned());
                }
            }
        }
        let find = |list: &Value, scope: &str| {
            list.as_array()
                .and_then(|ds| ds.iter().rfind(|d| d["scope"] == scope).cloned())
                .unwrap_or(Value::Null)
        };
        let records = &now["records"];
        let order: Vec<String> = serde_json::from_value(now["order"].clone()).unwrap_or_default();
        let events: Map<Value> = serde_json::from_value(records.clone()).unwrap_or_default();
        let dead = quality::withdrawn(&events, &order);
        scopes
            .iter()
            .map(|scope| {
                let then = find(&release["dispositions"], scope);
                let current = find(&now["current"], scope);
                let decision = current["id"].as_str().or(then["id"].as_str());
                // The decision's cited observations that are still live.
                let grounds: Vec<String> = decision
                    .and_then(|id| records[id]["support"].as_array())
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|o| !dead.contains(*o))
                    .map(|o| self.display(o))
                    .collect();
                json!({"scope":scope,"at_release":then["status"],"now":current["status"],
                    "decision":decision,"handle":decision.map(|id| self.display(id)),"grounds":grounds})
            })
            .collect()
    }

    fn show_edition(&self, edition: &str) -> Result<Value> {
        let release = self.frozen(edition, self.record("editions", edition)?)?;
        let candidate = release["candidate"].as_str().context("Missing candidate")?;
        let now = self.history(candidate)?;
        let mut parts = Vec::new();
        for (position, slot) in release["bom"]["slots"].as_object().into_iter().flatten() {
            let source = &slot["part"]["source"];
            parts.push(
                json!({"position":position,"part":slot["id"],"file":source["file"],
                "node":source["node"],"mount_m":slot["mount_m"]}),
            );
        }
        for (position, assembly) in release["bom"]["assemblies"]
            .as_object()
            .into_iter()
            .flatten()
        {
            parts.push(
                json!({"position":position,"part":assembly,"file":null,"node":null,"mount_m":null}),
            );
        }
        let published = release["published_unix_ms"]
            .as_i64()
            .map(replay::format_instant);
        Ok(
            json!({"kind":"edition","edition":edition,"candidate":candidate,"trim":release["bom"]["trim"],
            "glb":release["glb"],"sha256":release["sha256"],"receipt_id":release["receipt_id"],
            "published_at":published,"parts":parts,
            "work_order":release["bom"]["work_order"],"target":release["target"],
            "decisions":self.decision_pairs(&release, &now),
            "orders":release["orders"],"concessions":release["concessions"],"release":release}),
        )
    }

    fn show_candidate(&self, id: &str) -> Result<Value> {
        let bom = self.candidate(id)?;
        let editions = self.editions_of(id)?;
        let h = self.history(id)?;
        let gate = self.evidence_gate(&self.catalog()?.policy, &h, &[], None)?;
        let decisions: Vec<Value> = h["current"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|d| {
                let did = d["id"].as_str().unwrap_or("");
                json!({"scope":d["scope"],"status":d["status"],"decision":did,"handle":self.display(did),
                    "note":h["records"][did]["note"]})
            })
            .collect();
        let holds: Vec<Value> = self
            .holds(id)?
            .into_iter()
            .map(|n| json!({"ncr":n["ncr"],"characteristic":n["characteristic"],"reason":n["reason"]}))
            .collect();
        Ok(
            json!({"kind":"candidate","candidate":id,"names":self.names_of(id)?,"editions":editions,
            "status":self.status_of(id, &editions)?,"trim":bom["trim"],"sha256":bom["file"]["sha256"],
            "work_order":bom["work_order"],"decisions":decisions,"missing":gate.missing,"holds":holds,
            "records":h["order"].as_array().map_or(0, Vec::len)}),
        )
    }

    fn show_record(&self, id: &str) -> Result<Value> {
        let record = self.record("events", id)?;
        let candidate = record["candidate"].as_str().context("Missing candidate")?;
        let h = self.history(candidate)?;
        let rows = self.chain_rows(&h)?;
        let row = rows
            .as_array()
            .and_then(|rs| rs.iter().find(|r| r["id"] == id).cloned())
            .context("Record is not in its candidate's review")?;
        let shown = |key: &str| -> Value {
            match &record[key] {
                Value::String(s) => json!(self.display(s)),
                Value::Array(xs) => json!(
                    xs.iter()
                        .filter_map(Value::as_str)
                        .map(|s| self.display(s))
                        .collect::<Vec<_>>()
                ),
                _ => Value::Null,
            }
        };
        let parent = record["parent"]
            .as_str()
            .filter(|p| !p.is_empty())
            .map(|p| self.display(p));
        Ok(
            json!({"kind":"record","id":id,"handle":row["handle"],"n":row["n"],"candidate":candidate,
            "type":record["type"],"scope":row["scope"],"verdict":record["verdict"],"by":row["by"],
            "label":record["label"],"state":row["state"],"note":record["note"],"parent":parent,
            "method":record["method"],"attachment":record["attachment"]["file"],
            "support":shown("support"),"supersedes":shown("supersedes"),"withdraws":shown("withdraws"),
            "source_observation":shown("source_observation"),"fit_report":record["fit_report"],
            "record":record}),
        )
    }

    fn show_report(&self, id: &str) -> Result<Value> {
        Ok(json!({"kind":"report","id":id,"report":self.record("fit-reports", id)?}))
    }
}
