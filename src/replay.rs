//! Replay a release from its record, read the ledger as it stood after an
//! earlier transaction, and list and audit the transaction log.
use super::*;

impl Session {
    /// The transaction an `--as-of` or `--since` reference names: an
    /// edition's publication, `tx:N`, or the newest transaction recorded at
    /// or before a UTC date or time. A date alone means midnight at its start.
    ///
    /// A ledger kept before the log has those records in one `import`
    /// transaction, which cannot say what stood at any earlier moment. A
    /// reference that lands on it is refused, except `tx:N` for `log`, where
    /// it only says where to start listing.
    pub(super) fn horizon(&self, reference: &str, reading: bool) -> Result<i64> {
        let imported = self.db.imported()?;
        let refused = |import: Option<i64>| {
            refusal::refusal(
                "predates-log",
                match import {
                    Some(n) => format!(
                        "{reference} predates the transaction log: tx:{n} logged every earlier record at once"
                    ),
                    None => format!("{reference} predates the transaction log"),
                },
                json!({"reference": reference, "import": import.map(|n| format!("tx:{n}"))}),
            )
        };
        let predates = |seq: i64| -> Result<i64> {
            match imported {
                Some(import) if seq <= import => Err(refused(Some(import))),
                _ => Ok(seq),
            }
        };
        if let Some(number) = reference.strip_prefix("tx:") {
            let seq: i64 = number
                .parse()
                .with_context(|| format!("Invalid transaction {reference}"))?;
            let (tip, _) = self.db.tip()?;
            ensure!(
                (0..=tip).contains(&seq),
                "No transaction {seq}; the newest is tx:{tip}"
            );
            return if reading { predates(seq) } else { Ok(seq) };
        }
        if self.db.get("editions", reference)?.is_some() {
            let seq = self
                .db
                .written("editions", reference)?
                .ok_or_else(|| refused(None))?;
            return predates(seq);
        }
        let instant = instant(reference).with_context(|| {
            format!("Expected an edition, tx:N or a UTC date or time, not {reference}")
        })?;
        predates(self.db.at_or_before(instant)?)
    }

    /// The policy, review and concessions a release record froze: the
    /// candidate's review chain cut to the record's review order.
    pub(super) fn frozen_review(
        &self,
        release: &Value,
    ) -> Result<(ReleasePolicy, Value, Vec<Value>)> {
        let policy =
            serde_json::from_value(release["policy"].clone()).context("Invalid release policy")?;
        let candidate = release["candidate"].as_str().context("Missing candidate")?;
        let order: Vec<String> = serde_json::from_value(release["review_order"].clone())
            .context("Missing frozen review order")?;
        let bom = self.candidate(candidate)?;
        let (chain, mut events) = self.events(candidate)?;
        ensure!(
            chain.starts_with(&order),
            "Review chain diverges from its released baseline"
        );
        events.retain(|id, _| order.contains(id));
        let h = self.review(candidate, bom, &order, &events)?;
        let waivers = match &release["concessions"] {
            Value::Null => Vec::new(),
            granted => serde_json::from_value(granted.clone())?,
        };
        Ok((policy, h, waivers))
    }

    /// Recompute the log's hash chain, check every signature against the
    /// signers in force at its transaction and every record against the
    /// digest its transaction logged. Given an edition, also replay its
    /// release from its record, check its attestation and, with `rebuild`,
    /// recompose its GLB. Any problem fails the command with the report.
    pub(super) fn verify(
        &self,
        edition: Option<&str>,
        trust: Option<&str>,
        rebuild: bool,
        composer: Option<&str>,
        attestation: Option<&str>,
    ) -> Result<Value> {
        ensure!(
            edition.is_some() || !(rebuild || composer.is_some() || attestation.is_some()),
            "--rebuild, --composer and --attestation check one edition; name it"
        );
        ensure!(
            rebuild || composer.is_none(),
            "--composer chooses the composer for --rebuild"
        );
        let check = self.ledger_check(trust)?;
        let audit = &check.audit;
        let mut problems = check.problems.clone();
        let signers = check.signed_by.clone();
        let rows = |rows: &[(String, String)]| -> Vec<Value> {
            rows.iter()
                .map(|(collection, key)| json!({"collection":collection,"key":key}))
                .collect()
        };
        let mut report = json!({"ledger":{"transactions":audit.transactions,"head":audit.head,
            "records":audit.records,"chain":audit.broken.as_deref().unwrap_or("intact"),
            "unstamped":rows(&audit.unstamped),"altered":rows(&audit.altered),"missing":rows(&audit.missing),
            "signed_by":signers}});
        if let Some(name) = edition {
            self.db.set_auditing(true);
            let replayed = self.replay(name, &mut problems);
            self.db.set_auditing(false);
            report["release"] = replayed?;
            self.db.set_auditing(true);
            let attested = self.check_attestation(name, attestation, &mut problems);
            self.db.set_auditing(false);
            report["attestation"] = attested?;
            if rebuild {
                report["rebuild"] = self.rebuild(name, composer, &mut problems)?;
            }
        }
        report["verified"] = json!(problems.is_empty());
        report["problems"] = json!(problems);
        if report["verified"] == true {
            Ok(report)
        } else {
            Err(VerificationFailed(report).into())
        }
    }

    /// Admit each transaction's signer under the signers in force before it,
    /// as `commit` does at write time, and check what it wrote: a record's
    /// author or observer is its signer, and an acceptance needs the
    /// requirement's approver role. Returns how many transactions each
    /// signer signed.
    pub(super) fn check_signers(
        &self,
        trust: Option<&str>,
        problems: &mut Vec<String>,
        bad: &mut BTreeSet<i64>,
    ) -> Result<Value> {
        let log = self.db.transactions(0)?;
        let catalogs: Vec<Option<Value>> = log
            .iter()
            .map(|t| match &t.body.catalog {
                Some(sha) => Ok(self
                    .db
                    .current("catalogs", sha)?
                    .map(|b| serde_json::from_slice(&b))
                    .transpose()?),
                None => Ok(None),
            })
            .collect::<Result<_>>()?;
        if let (Some(trusted), Some(first)) = (trust, log.first())
            && first.body.public_key.as_deref() != Some(trusted)
        {
            problems.push(format!(
                "Transaction 1 is signed by {} with key {}; --trust names {trusted}",
                first.body.signer.as_deref().unwrap_or("nobody"),
                first.body.public_key.as_deref().unwrap_or("none")
            ));
        }
        let mut counts = Map::<u64>::new();
        let mut prior: Option<&Value> = None;
        for (i, t) in log.iter().enumerate() {
            let seq = t.body.seq;
            let before = problems.len();
            self.check_transaction(t, &catalogs, i, &mut prior, &mut counts, problems)?;
            if problems.len() > before {
                bad.insert(seq);
            }
        }
        Ok(json!(counts))
    }

    /// Admit one transaction's signer and check the records it wrote: a
    /// record's author or observer is its signer, an acceptance needs the
    /// requirement's approver role, a load carries a packager's signature
    /// and an attestation a release manager's.
    fn check_transaction<'a>(
        &self,
        t: &ledger::Logged,
        catalogs: &'a [Option<Value>],
        i: usize,
        prior: &mut Option<&'a Value>,
        counts: &mut Map<u64>,
        problems: &mut Vec<String>,
    ) -> Result<()> {
        let seq = t.body.seq;
        let next = catalogs[i].as_ref();
        let before = *prior;
        *prior = next.or(before);
        // An import is logged before the catalog its transaction records,
        // so it is admitted under the next catalog.
        let next_or_later = next.or_else(|| catalogs[i..].iter().flatten().next());
        let (Some(name), Some(key)) = (&t.body.signer, &t.body.public_key) else {
            return Ok(());
        };
        *counts.entry(name.clone()).or_default() += 1;
        let signer = match signing::admit(before, next_or_later, name, key) {
            Ok(signer) => signer,
            Err(e) => {
                problems.push(format!("Transaction {seq} ({}): {e}", t.body.action));
                return Ok(());
            }
        };
        let in_force = next.or(before);
        let policy = in_force.map(|c| &c["policy"]);
        let signers = in_force
            .map(signing::pinned)
            .transpose()
            .ok()
            .flatten()
            .unwrap_or_default();
        // An import logs records written before the log existed; their
        // authors did not sign them.
        let imported = t.body.action == "import";
        for w in t.body.writes.iter().filter(|_| !imported) {
            if matches!(w.collection.as_str(), "heads" | "catalogs") {
                continue;
            }
            let Some(record) = self
                .db
                .current(&w.collection, &w.key)
                .ok()
                .flatten()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            else {
                continue;
            };
            let mut problem = |what: String| {
                problems.push(format!("Transaction {seq} ({}): {what}", t.body.action));
            };
            for field in ["author", "observer"] {
                if let Some(by) = record[field].as_str()
                    && by != name
                {
                    problem(format!("{name} signed a record by {by}"));
                }
            }
            if record["type"] == "ruling"
                && record["verdict"] == "accept"
                && let Some(scope) = record["scope"].as_str()
                && let Some(role) =
                    policy.and_then(|p| p["requirements"][scope]["approver_role"].as_str())
                && !signer.roles.contains(role)
            {
                problem(format!("{name} accepted {scope} without the {role} role"));
            }
            match w.collection.as_str() {
                "loads" => {
                    if let Err(e) = provenance::check_load(&record, &signers) {
                        problem(e.to_string());
                    }
                }
                "attestations" => {
                    if let Err(e) = provenance::opened(
                        &record,
                        provenance::IN_TOTO,
                        &signers,
                        signing::RELEASE_MANAGER,
                    ) {
                        problem(format!("attestation {}: {e}", w.key));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Replay one release from its record: the BOM and GLB digests, the
    /// review prefix it froze, and the gate on that prefix under its own
    /// policy and concessions, which must open with every decision as
    /// recorded. A record that names its place in the log is also held to the
    /// ledger as it stood then: the transaction before publication must have
    /// the recorded hash, and the holds, concessions and effectivity records
    /// in force must be the ones the record shows.
    pub(super) fn replay(&self, name: &str, problems: &mut Vec<String>) -> Result<Value> {
        let bytes = self
            .db
            .get("editions", name)?
            .with_context(|| format!("Unknown edition {name}"))?;
        let release = self.frozen(name, serde_json::from_slice(&bytes)?)?;
        let candidate = release["candidate"]
            .as_str()
            .context("Missing candidate")?
            .to_owned();
        let mut report =
            json!({"edition":name,"receipt_id":release["receipt_id"],"candidate":candidate});
        noted(problems, self.release_bytes(&release));
        let Some((policy, h, waivers)) = noted(problems, self.frozen_review(&release)) else {
            return Ok(report);
        };
        report["review_records"] = json!(h["order"].as_array().map_or(0, Vec::len));
        if let Some(gate) = noted(problems, self.evidence_gate(&policy, &h, &waivers, None)) {
            if !gate.open {
                problems.push(format!(
                    "The gate does not open on the frozen review: blocking {:?}, missing {:?}",
                    gate.blocking, gate.missing
                ));
            }
            let recorded: Vec<(String, String)> = release["dispositions"]
                .as_array()
                .context("Missing dispositions")?
                .iter()
                .map(|d| {
                    (
                        d["id"].as_str().unwrap_or("").to_owned(),
                        d["status"].as_str().unwrap_or("").to_owned(),
                    )
                })
                .collect();
            let replayed: Vec<(String, String)> = gate
                .statuses
                .iter()
                .filter_map(|(id, status)| {
                    status.map(|s| (id.clone(), quality::status_name(s).to_owned()))
                })
                .collect();
            let mut decisions: Vec<&String> = recorded.iter().map(|(id, _)| id).collect();
            decisions.extend(
                replayed
                    .iter()
                    .map(|(id, _)| id)
                    .filter(|id| !recorded.iter().any(|(r, _)| r == *id)),
            );
            let status = |list: &[(String, String)], id: &str| {
                list.iter().find(|(d, _)| d == id).map(|(_, s)| s.clone())
            };
            let mut rows = Vec::new();
            for id in decisions {
                let (then, now) = (status(&recorded, id), status(&replayed, id));
                if then != now {
                    problems.push(format!(
                        "Decision {id} was {} at release and replays as {}",
                        then.as_deref().unwrap_or("absent"),
                        now.as_deref().unwrap_or("absent")
                    ));
                }
                rows.push(json!({"decision":id,"scope":h["records"][id]["scope"],"at_release":then,"replayed":now}));
            }
            report["evidence_gate_open"] = json!(gate.open);
            report["dispositions"] = json!(rows);
        }
        let Some(seq) = release["ledger_seq"].as_i64() else {
            // Records published before the log keep only the checks above.
            report["ledger_root"] = Value::Null;
            return Ok(report);
        };
        let root = release["ledger_root"].as_str().unwrap_or_default();
        let logged = match seq {
            0 => Some(String::new()),
            _ => self
                .db
                .transactions(seq - 1)?
                .into_iter()
                .find(|t| t.body.seq == seq)
                .map(|t| t.hash),
        };
        if logged.as_deref() != Some(root) {
            problems.push(format!("The ledger root differs from the hash of tx:{seq}"));
        }
        let published = self.db.written("editions", name)?;
        if published != Some(seq + 1) {
            problems.push(format!(
                "Edition {name} was not written by tx:{}, the transaction after its ledger root",
                seq + 1
            ));
        }
        report["ledger_root"] = json!({"seq":seq,"hash":root,"published_tx":published});
        self.db.set_horizon(Some(seq));
        let held = self.at_publication(&release, &policy, &h, &waivers);
        self.db.set_horizon(None);
        if let Some((holds, found)) = noted(problems, held) {
            problems.extend(found);
            report["holds"] = json!(holds.iter().map(|d| &d["ncr"]).collect::<Vec<_>>());
        }
        Ok(report)
    }

    /// The candidate record is the BOM the release froze, and the stored GLB
    /// and any export are the released bytes.
    fn release_bytes(&self, release: &Value) -> Result<()> {
        let candidate = release["candidate"].as_str().context("Missing candidate")?;
        ensure!(
            self.candidate(candidate)? == release["bom"],
            "The release BOM differs from candidate {candidate}"
        );
        let sha = release["sha256"].as_str().context("Missing digest")?;
        let stored = fs::read(self.store().join("objects").join(sha)).ok();
        ensure!(
            stored.is_some_and(|bytes| digest(&bytes) == sha),
            "The stored GLB {sha} is missing or altered"
        );
        let export = release["glb"].as_str().context("Missing export path")?;
        let path = self.root.join(export);
        ensure!(
            !path.exists() || digest(&fs::read(&path)?) == sha,
            "{export} differs from the released GLB"
        );
        Ok(())
    }

    /// Holds, concessions and effectivity records at the read horizon,
    /// against what the release record froze.
    fn at_publication(
        &self,
        release: &Value,
        policy: &ReleasePolicy,
        h: &Value,
        waivers: &[Value],
    ) -> Result<(Vec<Value>, Vec<String>)> {
        let candidate = release["candidate"].as_str().context("Missing candidate")?;
        let target = release.get("target");
        let mut problems = Vec::new();
        if let Some(t) = target {
            let (orders, conflicts) = self.check_orders(&release["bom"], t)?;
            if !conflicts.is_empty() {
                problems.push(format!(
                    "Effectivity required a different selection at publication:\n{}",
                    delivery::describe_conflicts(&conflicts)
                ));
            }
            if json!(orders) != *release.get("orders").unwrap_or(&json!([])) {
                problems.push(
                    "The effectivity records in force at publication differ from the record".into(),
                );
            }
        }
        let holds = self.holds(candidate)?;
        if self.effective_concessions(candidate, target, policy, h, &holds)? != waivers {
            problems.push("The concessions in force at publication differ from the record".into());
        }
        let open: Vec<&str> = holds
            .iter()
            .filter(|d| !waivers.iter().any(|w| w["ncr"] == d["ncr"]))
            .map(|d| d["ncr"].as_str().unwrap_or("?"))
            .collect();
        if !open.is_empty() {
            problems.push(format!(
                "Open nonconformances at publication: {}",
                open.join(", ")
            ));
        }
        Ok((holds, problems))
    }

    /// Logged transactions after `since`, oldest first.
    pub(super) fn log(&self, since: Option<&str>) -> Result<Value> {
        let after = since
            .map(|r| self.horizon(r, false))
            .transpose()?
            .unwrap_or(0);
        let mut rows = Vec::new();
        for t in self.db.transactions(after)? {
            let b = t.body;
            let mut writes = Vec::new();
            for w in &b.writes {
                // A record changed outside the log is described by its code,
                // so the log stays readable for finding the change.
                let (kind, handle, summary) =
                    self.describe(&w.collection, &w.key).unwrap_or_else(|e| {
                        let code = refusal::error_object(&e)["code"].clone();
                        let key: String = w.key.chars().take(7).collect();
                        let said = format!(
                            "{} {key} ({})",
                            w.collection,
                            code.as_str().unwrap_or("error")
                        );
                        (json!("unreadable"), json!(key), json!(said))
                    });
                writes.push(json!({"collection":w.collection,"key":w.key,"kind":kind,
                    "handle":handle,"summary":summary}));
            }
            rows.push(
                json!({"tx":b.seq,"recorded_at":format_instant(b.recorded_unix_ms),
                "recorded_unix_ms":b.recorded_unix_ms,"action":b.action,"channel":b.channel,
                "catalog":b.catalog,"hash":t.hash,"signer":b.signer,"public_key":b.public_key,
                "signature":t.signature,"writes":writes}),
            );
        }
        Ok(json!(rows))
    }
}

impl Session {
    /// One logged write as its kind, the handle a maker types for it and a
    /// short phrase. Heads, part interfaces, receipts, fit samples and build records only
    /// accompany another record and have no kind.
    fn describe(&self, collection: &str, key: &str) -> Result<(Value, Value, Value)> {
        let named = |kind: &str, handle: String, summary: String| {
            Ok((json!(kind), json!(handle), json!(summary)))
        };
        let short = |id: &str| id.chars().take(7).collect::<String>();
        match collection {
            "heads" | "part-interfaces" | "releases" | "fit-samples" | "builds" => {
                Ok((Value::Null, Value::Null, Value::Null))
            }
            "candidates" => {
                let handle = self.display(key);
                let names = self.names_of(key)?;
                let summary = match names.first() {
                    Some(name) if *name != handle => format!("candidate {name} ({handle})"),
                    _ => format!("candidate {handle}"),
                };
                named("candidate", handle, summary)
            }
            "events" => {
                let e = self.record("events", key)?;
                let handle = self.display(key);
                let kind = e["type"].as_str().unwrap_or("record").to_owned();
                let summary = match kind.as_str() {
                    "observation" => format!(
                        "observation {handle} on {}",
                        e["scope"].as_str().unwrap_or("")
                    ),
                    "ruling" => format!(
                        "ruling {handle} {} on {}",
                        e["verdict"].as_str().unwrap_or(""),
                        e["scope"].as_str().unwrap_or("")
                    ),
                    "withdrawal" => format!(
                        "withdrawal {handle} of {}",
                        self.display(e["withdraws"].as_str().unwrap_or(""))
                    ),
                    other => format!("{other} {handle}"),
                };
                named(&kind, handle, summary)
            }
            "editions" => {
                let release = self.record("editions", key)?;
                let candidate = release["candidate"].as_str().unwrap_or("");
                let summary = match self.names_of(candidate)?.first() {
                    Some(name) if name != key => format!("edition {key} of {name}"),
                    _ => format!("edition {key}"),
                };
                named("edition", key.to_owned(), summary)
            }
            "fit-reports" => {
                let r = self.record("fit-reports", key)?;
                named(
                    "fit-report",
                    short(key),
                    format!(
                        "fit report {} on {}, {}",
                        short(key),
                        self.display(r["candidate"].as_str().unwrap_or("")),
                        r["status"].as_str().unwrap_or("")
                    ),
                )
            }
            "parts" => named("part", key.to_owned(), format!("part {key}")),
            "attestations" => named(
                "attestation",
                key.to_owned(),
                format!("attestation of {key}"),
            ),
            "names" => named("name", key.to_owned(), format!("name {key}")),
            "catalogs" => named("catalog", short(key), format!("catalog {}", short(key))),
            "fit-plans" => {
                let plan = self.record("fit-plans", key)?;
                let revision = plan["revision"].as_str().or(plan["plan"].as_str());
                let handle = revision.map_or_else(|| short(key), str::to_owned);
                named("fit-plan", handle.clone(), format!("fit plan {handle}"))
            }
            other => {
                let noun = other.strip_suffix('s').unwrap_or(other).replace('-', " ");
                let handle = if identifier(key).is_ok() {
                    short(key)
                } else {
                    key.to_owned()
                };
                named(
                    &noun.replace(' ', "-"),
                    handle.clone(),
                    format!("{noun} {handle}"),
                )
            }
        }
    }
}

/// Keep a failed check as a problem and carry on.
fn noted<T>(problems: &mut Vec<String>, result: Result<T>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(e) => {
            problems.push(format!("{e:#}"));
            None
        }
    }
}

/// Milliseconds since the Unix epoch for a UTC date (`2026-12-05`, at
/// midnight) or time (`2026-12-05T14:30`, `…T14:30:05` or `…T14:30:05.250`),
/// with or without a trailing `Z`.
fn instant(text: &str) -> Option<i64> {
    let number = |part: &str, width: usize| -> Option<i64> {
        (part.len() == width && part.bytes().all(|c| c.is_ascii_digit()))
            .then(|| part.parse().ok())
            .flatten()
    };
    let text = text.strip_suffix('Z').unwrap_or(text);
    let (date, time) = text.split_once('T').unwrap_or((text, ""));
    let mut ymd = date.split('-');
    let year = number(ymd.next()?, 4)?;
    let month = number(ymd.next()?, 2)?;
    let day = number(ymd.next()?, 2)?;
    let days = days_from_civil(year, month, day);
    if ymd.next().is_some()
        || !(1..=12).contains(&month)
        || civil_from_days(days) != (year, month, day)
    {
        return None;
    }
    let mut ms = 0;
    if !time.is_empty() {
        let (clock, fraction) = time.split_once('.').unwrap_or((time, ""));
        let mut hms = clock.split(':');
        let hour = number(hms.next()?, 2)?;
        let minute = number(hms.next()?, 2)?;
        let second = match hms.next() {
            Some(s) => number(s, 2)?,
            None if fraction.is_empty() => 0,
            None => return None,
        };
        let milli = match fraction.len() {
            0 => 0,
            1..=3 => number(fraction, fraction.len())? * 10_i64.pow(3 - fraction.len() as u32),
            _ => return None,
        };
        if hms.next().is_some() || hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        ms = ((hour * 60 + minute) * 60 + second) * 1000 + milli;
    }
    Some(days * 86_400_000 + ms)
}

/// A time as `2026-12-05T14:30:05.250Z`.
pub(super) fn format_instant(unix_ms: i64) -> String {
    let (year, month, day) = civil_from_days(unix_ms.div_euclid(86_400_000));
    let ms = unix_ms.rem_euclid(86_400_000);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// Days since 1970-01-01 in the proleptic Gregorian calendar, after Howard
/// Hinnant's `days_from_civil`.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date a day count names, after Howard Hinnant's `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_times_name_utc_instants() {
        assert_eq!(instant("1970-01-01"), Some(0));
        assert_eq!(instant("2026-12-05"), Some(1_796_428_800_000));
        assert_eq!(instant("2026-12-05T14:30Z"), Some(1_796_481_000_000));
        assert_eq!(instant("2026-12-05T14:30:05.25"), Some(1_796_481_005_250));
        assert_eq!(instant("2024-02-29T23:59:59.999Z"), Some(1_709_251_199_999));
        for bad in [
            "2026-02-30",
            "2026-13-01",
            "26-12-05",
            "2026-12-05T24:00",
            "2026-12-05T14:30.5",
            "rally-v2",
            "tx:3",
        ] {
            assert_eq!(instant(bad), None, "{bad}");
        }
        for ms in [0, 1_796_481_005_250, 1_709_251_199_999] {
            assert_eq!(instant(&format_instant(ms)), Some(ms));
        }
        assert_eq!(
            format_instant(1_796_481_005_250),
            "2026-12-05T14:30:05.250Z"
        );
    }
}
