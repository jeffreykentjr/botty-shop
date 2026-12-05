//! Per-command human views. Each reads only the command's JSON, so the
//! default output and `--json` always carry the same facts.
use crate::view::{Cells, pairs, table};
use serde_json::Value;

/// A string field, or empty.
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// A list of values as display cells.
fn list(c: &Cells, v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|x| c.cell(x))
        .collect()
}

/// `n thing` or `n things`.
fn count(n: usize, thing: &str) -> String {
    if n == 1 {
        format!("1 {thing}")
    } else {
        format!("{n} {thing}s")
    }
}

/// Rows of cells from an array, one closure per column.
fn rows(v: &Value, columns: &[&dyn Fn(&Value) -> String]) -> Vec<Vec<String>> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|row| columns.iter().map(|f| f(row)).collect())
        .collect()
}

/// A table, or `empty` when there are no rows.
fn table_or(headers: &[&str], body: Vec<Vec<String>>, empty: &str) -> String {
    if body.is_empty() {
        empty.to_owned()
    } else {
        table(headers, &body)
    }
}

/// A change order: its intent, then baseline, preserved positions, request
/// and alternative.
fn change(c: &Cells, order: &Value) -> Option<String> {
    let mut facts = Vec::new();
    if !order["baseline"].is_null() {
        facts.push(format!("baseline {}", c.cell(&order["baseline"])));
    }
    if order["preserve"].as_array().is_some_and(|p| !p.is_empty()) {
        facts.push(format!(
            "preserves {}",
            list(c, &order["preserve"]).join(", ")
        ));
    }
    if !order["request"].is_null() {
        let mut request = format!("request {}", s(&order["request"]));
        if !order["alternative"].is_null() {
            request.push_str(&format!(", alternative {}", s(&order["alternative"])));
        }
        facts.push(request);
    }
    let intent = s(&order["intent"]);
    match (intent.is_empty(), facts.is_empty()) {
        (true, true) => None,
        (false, true) => Some(intent.to_owned()),
        (true, false) => Some(facts.join("; ")),
        (false, false) => Some(format!("{intent}\n{}", facts.join("; "))),
    }
}

/// A build target: `pack platform build N`.
fn target(t: &Value) -> String {
    if t.is_null() {
        return "-".into();
    }
    format!(
        "{} {} build {}",
        s(&t["pack"]),
        s(&t["platform"]),
        t["build"]
    )
}

/// What withdrawing an observation would change, as one line: each decision
/// that flips (`decision` for `own`), requirements left uncovered, the gate
/// and the editions it flags. `requirement` is said either way.
fn effects(c: &Cells, flips: &Value, own: Option<&Value>, requirement: Option<&str>) -> String {
    let mut effects = Vec::new();
    for f in flips["decisions"].as_array().into_iter().flatten() {
        let who = if own.is_some_and(|d| f["decision"] == *d) {
            "decision".to_owned()
        } else {
            c.cell(&f["handle"])
        };
        effects.push(format!("{who} → {}", s(&f["to"])));
    }
    if effects.is_empty() {
        effects.push("no decision changes".into());
    }
    let mut uncovered = list(c, &flips["uncovered"]);
    if let Some(r) = requirement {
        uncovered.retain(|u| u != r);
        effects.push(format!(
            "{r} {}",
            if flips["requirement_covered"] == true {
                "stays covered"
            } else {
                "uncovered"
            }
        ));
    }
    for u in uncovered {
        effects.push(format!("{u} uncovered"));
    }
    effects.push(format!(
        "gate {}",
        if flips["evidence_gate_open"] == true {
            "open"
        } else {
            "closed"
        }
    ));
    let editions = list(c, &flips["editions"]);
    if !editions.is_empty() {
        effects.push(format!("flags {}", editions.join(", ")));
    }
    format!("if withdrawn: {}", effects.join(", "))
}

/// Failed findings as an indented table.
fn failures(c: &Cells, findings: &Value, indent: &str) -> String {
    let body = rows(
        findings,
        &[
            &|f| c.cell(&f["characteristic"]),
            &|f| c.cell(&f["value"]),
            &|f| c.cell(&f["min"]),
            &|f| c.cell(&f["max"]),
        ],
    );
    table(&["FAILED", "VALUE", "MIN", "MAX"], &body)
        .lines()
        .map(|l| format!("{indent}{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Grounds as `a ← source, b (status)`, with the status said once when all agree.
fn grounds(c: &Cells, grounds: &Value) -> String {
    let all: Vec<&Value> = grounds.as_array().into_iter().flatten().collect();
    if all.is_empty() {
        return "-".into();
    }
    let name = |g: &Value| {
        let mut text = c.cell(&g["handle"]);
        if !g["source_handle"].is_null() {
            text.push_str(&format!(" ← {}", c.cell(&g["source_handle"])));
        }
        text
    };
    let first = s(&all[0]["status"]);
    if all.iter().all(|g| s(&g["status"]) == first) {
        let names: Vec<String> = all.iter().map(|g| name(g)).collect();
        format!("{} ({first})", names.join(", "))
    } else {
        all.iter()
            .map(|g| format!("{} ({})", name(g), s(&g["status"])))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// A fit report header and its findings.
fn report(c: &Cells, id: &Value, r: &Value, reused: bool) -> String {
    let mut head = format!(
        "{}  plan {} ({})  sample {}{}  {}",
        c.cell(&r["candidate"]),
        s(&r["revision"]),
        c.short(&r["plan"]),
        c.short(&r["sample"]),
        if reused { " (reused)" } else { "" },
        s(&r["status"])
    );
    if !id.is_null() {
        head.push_str(&format!("\nreport {}", c.short(id)));
    }
    let body = rows(
        &r["findings"],
        &[
            &|f| c.cell(&f["status"]),
            &|f| c.cell(&f["characteristic"]),
            &|f| c.cell(&f["value"]),
            &|f| c.cell(&f["min"]),
            &|f| c.cell(&f["max"]),
        ],
    );
    format!(
        "{head}\n{}",
        table_or(
            &["STATUS", "CHARACTERISTIC", "VALUE", "MIN", "MAX"],
            body,
            "no findings match"
        )
    )
}

fn propose(c: &Cells, v: &Value, stored: bool) -> String {
    let bom = &v["bom"];
    let head = if stored {
        format!(
            "stored {} (trim {})",
            c.cell(&v["candidate"]),
            s(&bom["trim"])
        )
    } else {
        format!("checked trim {}; not stored", s(&bom["trim"]))
    };
    let mut facts = vec![("candidate", c.short(&v["candidate"]))];
    if let Some(order) = change(c, &bom["work_order"]) {
        facts.push(("change", order));
    }
    let file = &bom["file"];
    facts.push((
        "sha256",
        format!("{} ({} bytes)", c.short(&file["sha256"]), file["bytes"]),
    ));
    let check = &file["validation"];
    if !check.is_null() {
        facts.push((
            "validation",
            format!(
                "{} errors, {} warnings ({} {})",
                check["errors"],
                check["warnings"],
                s(&check["tool"]),
                s(&check["version"])
            ),
        ));
    }
    let was = |role: &str| -> String {
        v["changes"]
            .as_array()
            .and_then(|cs| cs.iter().find(|x| x["role"] == role))
            .map(|x| c.cell(&x["before"]))
            .unwrap_or_default()
    };
    let mut body = Vec::new();
    for (role, slot) in bom["slots"].as_object().into_iter().flatten() {
        let mut row = vec![role.clone(), c.cell(&slot["id"])];
        if v.get("changes").is_some() {
            row.push(was(role));
        }
        body.push(row);
    }
    let headers: &[&str] = if v.get("changes").is_some() {
        &["POSITION", "PART", "WAS"]
    } else {
        &["POSITION", "PART"]
    };
    format!("{head}\n{}\n{}", pairs(&facts), table(headers, &body))
}

fn record_line(c: &Cells, v: &Value) -> String {
    let r = &v["record"];
    let at = format!("recorded {} (#{})", c.cell(&v["handle"]), v["n"]);
    match s(&r["type"]) {
        "observation" => {
            let mut line = format!(
                "{at}: {} observation by {}",
                s(&r["scope"]),
                s(&r["observer"])
            );
            if !r["fit_report"].is_null() {
                line.push_str(&format!(", fit report {}", c.short(&r["fit_report"])));
            }
            if !r["source_observation"].is_null() {
                line.push_str(&format!(", from {}", c.cell(&r["source_observation"])));
            }
            line
        }
        "ruling" => {
            let mut line = format!(
                "{at}: {} {} by {}",
                s(&r["verdict"]),
                s(&r["scope"]),
                s(&r["author"])
            );
            let support = list(c, &r["support"]);
            if !support.is_empty() {
                line.push_str(&format!(", citing {}", support.join(", ")));
            }
            if !r["supersedes"].is_null() {
                line.push_str(&format!(", replacing {}", c.cell(&r["supersedes"])));
            }
            line
        }
        _ => at,
    }
}

fn withdraw(c: &Cells, v: &Value) -> String {
    let r = &v["record"];
    let mut lines = vec![format!(
        "recorded {} (#{}): withdraws {}",
        c.cell(&v["handle"]),
        v["n"],
        c.cell(&r["withdraws"])
    )];
    let effects = &v["effects"];
    let decisions = effects["decisions"].as_array().cloned().unwrap_or_default();
    if decisions.is_empty() {
        lines.push("no decision changed".into());
    }
    for d in &decisions {
        lines.push(format!(
            "{} on {}  {} → {}",
            c.cell(&d["handle"]),
            s(&d["scope"]),
            s(&d["from"]),
            s(&d["to"])
        ));
    }
    let editions = list(c, &effects["editions"]);
    if !editions.is_empty() {
        lines.push(format!("flags {}", editions.join(", ")));
    }
    lines.join("\n")
}

fn compare(c: &Cells, v: &Value) -> String {
    let changed = list(c, &v["changed"]);
    let mut out = vec![pairs(&[(
        "changed inputs",
        if changed.is_empty() {
            "none".into()
        } else {
            changed.join(", ")
        },
    )])];
    out.push(table_or(
        &["POSITION", "BEFORE", "AFTER"],
        rows(
            &v["selections"],
            &[&|r| c.cell(&r["role"]), &|r| c.cell(&r["before"]), &|r| {
                c.cell(&r["after"])
            }],
        ),
        "no position changed",
    ));
    out.push(table_or(
        &["OBSERVATION", "SCOPE", "DEPENDS ON", "INPUTS MATCH"],
        rows(
            &v["observations"],
            &[
                &|o| {
                    let mut h = c.cell(&o["handle"]);
                    if o["withdrawn"] == true {
                        h.push_str(" (withdrawn)");
                    }
                    h
                },
                &|o| c.cell(&o["scope"]),
                &|o| c.cell(&o["depends_on"]),
                &|o| c.cell(&o["asset_inputs_match"]),
            ],
        ),
        "no observations",
    ));
    out.join("\n")
}

fn history(c: &Cells, v: &Value) -> String {
    let blank = |x: &Value| {
        if x.is_null() {
            String::new()
        } else {
            c.cell(x)
        }
    };
    let body = rows(
        &v["chain"],
        &[
            &|r| r["n"].to_string(),
            &|r| c.cell(&r["handle"]),
            &|r| blank(&r["type"]),
            &|r| blank(&r["scope"]),
            &|r| blank(&r["verdict"]),
            &|r| blank(&r["by"]),
            &|r| match s(&r["type"]) {
                "withdrawal" => format!("withdraws {}", c.cell(&r["refers"])),
                _ if !r["refers"].is_null() => {
                    format!("{}, replaces {}", blank(&r["state"]), c.cell(&r["refers"]))
                }
                _ => blank(&r["state"]),
            },
        ],
    );
    let mut out = Vec::new();
    let release = &v["at_release"];
    if !release.is_null() {
        let frozen = release["review_order"].as_array().map_or(0, Vec::len);
        out.push(format!(
            "{} released records 1-{frozen} (receipt {})",
            s(&release["edition"]),
            c.short(&release["receipt_id"])
        ));
    }
    out.push(table(
        &["#", "RECORD", "TYPE", "SCOPE", "VERDICT", "BY", "STATE"],
        &body,
    ));
    out.join("\n")
}

fn coverage(c: &Cells, v: &Value) -> String {
    table_or(
        &["REQUIREMENT", "STATUS", "GROUNDS"],
        rows(
            &v["scopes"],
            &[&|r| c.cell(&r["scope"]), &|r| c.cell(&r["status"]), &|r| {
                grounds(c, &r["grounds"])
            }],
        ),
        "no requirements match",
    )
}

fn why(c: &Cells, v: &Value) -> String {
    let requirement = s(&v["requirement"]);
    let mut head = format!(
        "{requirement} on {}: {}, {}, evidence gate {}",
        c.cell(&v["candidate"]),
        if v["required"] == true {
            "required"
        } else {
            "not required"
        },
        if v["covered"] == true {
            "covered"
        } else {
            "uncovered"
        },
        if v["evidence_gate_open"] == true {
            "open"
        } else {
            "closed"
        }
    );
    if !v["at_release"].is_null() {
        head.push_str(&format!(
            "; as released (receipt {})",
            c.short(&v["at_release"]["receipt_id"])
        ));
    }
    let mut lines = vec![head];
    let decisions = v["decisions"].as_array().cloned().unwrap_or_default();
    if decisions.is_empty() {
        lines.push(format!("no decision stands on {requirement}"));
    }
    for d in &decisions {
        let cited = d["cited"].as_array().cloned().unwrap_or_default();
        let live = d["live_support"].as_array().map_or(0, Vec::len);
        let verdict = s(&d["verdict"]);
        let status = s(&d["status"]);
        let decided = if verdict.is_empty() || verdict == status {
            format!("{status} by {}", s(&d["author"]))
        } else {
            format!("{verdict} by {}, now {status}", s(&d["author"]))
        };
        lines.push(format!(
            "{}  {decided}; {live} of {} live",
            c.cell(&d["handle"]),
            count(cited.len(), "cited observation")
        ));
        if !d["note"].is_null() {
            lines.push(format!("  note: {}", s(&d["note"])));
        }
        for o in &cited {
            let mut facts = vec![
                if o["live"] == true {
                    "live"
                } else {
                    "withdrawn"
                }
                .to_owned(),
                if o["applicable"] == true {
                    "applicable"
                } else {
                    "outside the requirement"
                }
                .to_owned(),
            ];
            let dependents = list(c, &o["dependents"]);
            facts.push(if dependents.is_empty() {
                "no dependents".into()
            } else {
                format!("dependents {}", dependents.join(", "))
            });
            if !o["source"].is_null() {
                facts.push(format!("from {}", c.cell(&o["source"])));
            }
            lines.push(format!("  {}  {}", c.cell(&o["handle"]), facts.join(", ")));
            if !o["note"].is_null() {
                lines.push(format!("    note: {}", s(&o["note"])));
            }
            if o["failed"].as_array().is_some_and(|f| !f.is_empty()) {
                lines.push(format!("    fit report {}", c.short(&o["fit_report"])));
                lines.push(failures(c, &o["failed"], "      "));
            }
            if !o["if_withdrawn"].is_null() {
                lines.push(format!(
                    "    {}",
                    effects(
                        c,
                        &o["if_withdrawn"],
                        Some(&d["decision"]),
                        Some(requirement)
                    )
                ));
            }
        }
    }
    lines.join("\n")
}

fn publish(c: &Cells, v: &Value) -> String {
    let mut facts = vec![
        ("edition", s(&v["edition"]).to_owned()),
        (
            "candidate",
            format!(
                "{}, trim {}",
                c.short(&v["candidate"]),
                s(&v["bom"]["trim"])
            ),
        ),
        ("glb", c.cell(&v["glb"])),
        ("sha256", c.short(&v["sha256"])),
        (
            "receipt",
            format!(
                "{} after ledger tx {}",
                c.short(&v["receipt_id"]),
                v["ledger_seq"]
            ),
        ),
    ];
    if !v["target"].is_null() {
        facts.push(("target", target(&v["target"])));
    }
    if v["orders"].is_array() {
        let names: Vec<String> = v["orders"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|o| c.cell(&o["name"]))
            .collect();
        facts.push(("orders", names.join(", ")));
    }
    let mut out = vec![pairs(&facts)];
    out.push(table_or(
        &["DECISION", "SCOPE", "STATUS"],
        rows(
            &v["dispositions"],
            &[&|d| c.cell(&d["id"]), &|d| c.cell(&d["scope"]), &|d| {
                c.cell(&d["status"])
            }],
        ),
        "no decisions",
    ));
    if v["concessions"].is_array() {
        out.push(table(
            &["CONCESSION", "SCOPE", "BUILDS", "BY", "REASON"],
            &rows(
                &v["concessions"],
                &[
                    &|w| c.cell(&w["ncr"]),
                    &|w| c.cell(&w["scope"]),
                    &|w| {
                        format!(
                            "{} {} {}-{}",
                            s(&w["pack"]),
                            s(&w["platform"]),
                            w["first"],
                            w["last"]
                        )
                    },
                    &|w| c.cell(&w["author"]),
                    &|w| c.cell(&w["reason"]),
                ],
            ),
        ));
    }
    out.join("\n")
}

fn show(c: &Cells, v: &Value) -> String {
    match s(&v["kind"]) {
        "edition" => {
            let mut facts = vec![
                (
                    s(&v["edition"]),
                    format!(
                        "candidate {} (trim {})",
                        c.short(&v["candidate"]),
                        s(&v["trim"])
                    ),
                ),
                (
                    "glb",
                    format!("{}  sha256 {}", s(&v["glb"]), c.short(&v["sha256"])),
                ),
                ("receipt", c.short(&v["receipt_id"])),
                ("published", c.cell(&v["published_at"])),
            ];
            if let Some(order) = change(c, &v["work_order"]) {
                facts.push(("change", order));
            }
            if !v["target"].is_null() {
                facts.push(("target", target(&v["target"])));
            }
            if v["orders"].is_array() {
                let names: Vec<String> = v["orders"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|o| c.cell(&o["name"]))
                    .collect();
                facts.push(("orders", names.join(", ")));
            }
            if v["concessions"].is_array() {
                let names: Vec<String> = v["concessions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|w| format!("{} on {}", s(&w["ncr"]), s(&w["scope"])))
                    .collect();
                facts.push(("concessions", names.join(", ")));
            }
            let parts = table_or(
                &["POSITION", "PART", "SOURCE"],
                rows(
                    &v["parts"],
                    &[&|p| c.cell(&p["position"]), &|p| c.cell(&p["part"]), &|p| {
                        let mut source = c.cell(&p["file"]);
                        if !p["node"].is_null() {
                            source.push_str(&format!(" node {}", s(&p["node"])));
                        }
                        source
                    }],
                ),
                "no parts",
            );
            let body = rows(
                &v["decisions"],
                &[
                    &|d| c.cell(&d["scope"]),
                    &|d| c.cell(&d["at_release"]),
                    &|d| c.cell(&d["now"]),
                    &|d| c.cell(&d["handle"]),
                    &|d| c.cell(&d["grounds"]),
                ],
            );
            format!(
                "{}\n{parts}\n{}",
                pairs(&facts),
                table_or(
                    &["REQUIREMENT", "AT RELEASE", "NOW", "DECISION", "GROUNDS"],
                    body,
                    "no decisions"
                )
            )
        }
        "candidate" => {
            let names = list(c, &v["names"]);
            let editions = list(c, &v["editions"]);
            let mut facts = vec![(
                "candidate",
                format!(
                    "{} (trim {}), {}",
                    c.short(&v["candidate"]),
                    s(&v["trim"]),
                    s(&v["status"])
                ),
            )];
            if !names.is_empty() {
                facts.push(("names", names.join(", ")));
            }
            if !editions.is_empty() {
                facts.push(("editions", editions.join(", ")));
            }
            facts.push(("sha256", c.short(&v["sha256"])));
            if let Some(order) = change(c, &v["work_order"]) {
                facts.push(("change", order));
            }
            let missing = list(c, &v["missing"]);
            facts.push((
                "missing",
                if missing.is_empty() {
                    "none".into()
                } else {
                    missing.join(", ")
                },
            ));
            let mut out = vec![pairs(&facts)];
            out.push(table_or(
                &["REQUIREMENT", "STATUS", "DECISION", "NOTE"],
                rows(
                    &v["decisions"],
                    &[
                        &|d| c.cell(&d["scope"]),
                        &|d| c.cell(&d["status"]),
                        &|d| c.cell(&d["handle"]),
                        &|d| c.cell(&d["note"]),
                    ],
                ),
                "no decisions",
            ));
            if v["holds"].as_array().is_some_and(|h| !h.is_empty()) {
                out.push(table(
                    &["HOLD", "CHARACTERISTIC", "REASON"],
                    &rows(
                        &v["holds"],
                        &[
                            &|h| c.cell(&h["ncr"]),
                            &|h| c.cell(&h["characteristic"]),
                            &|h| c.cell(&h["reason"]),
                        ],
                    ),
                ));
            }
            out.join("\n")
        }
        "record" => {
            let kind = s(&v["type"]);
            let mut facts = vec![(
                s(&v["handle"]),
                format!(
                    "{kind} #{} on {}{}",
                    v["n"],
                    c.cell(&v["candidate"]),
                    if v["state"].is_null() {
                        String::new()
                    } else {
                        format!(", {}", s(&v["state"]))
                    }
                ),
            )];
            if !v["scope"].is_null() {
                facts.push(("scope", c.cell(&v["scope"])));
            }
            if !v["verdict"].is_null() {
                facts.push((
                    "verdict",
                    format!("{} by {}", s(&v["verdict"]), s(&v["by"])),
                ));
            } else if !v["by"].is_null() {
                facts.push(("by", c.cell(&v["by"])));
            }
            if !v["note"].is_null() {
                facts.push(("note", c.cell(&v["note"])));
            }
            if !v["method"].is_null() {
                facts.push(("method", c.cell(&v["method"])));
            }
            if !v["attachment"].is_null() {
                facts.push(("attachment", c.cell(&v["attachment"])));
            }
            if !v["parent"].is_null() {
                facts.push(("parent", c.cell(&v["parent"])));
            }
            for key in ["support", "supersedes", "withdraws", "source_observation"] {
                if !v[key].is_null() && v[key] != Value::Array(Vec::new()) {
                    facts.push((key, c.cell(&v[key])));
                }
            }
            if !v["fit_report"].is_null() {
                facts.push(("fit report", c.short(&v["fit_report"])));
            }
            facts.push(("id", c.short(&v["id"])));
            pairs(&facts)
        }
        "report" => report(c, &v["id"], &v["report"], false),
        _ => serde_json::to_string_pretty(v).unwrap_or_default(),
    }
}

fn listing(c: &Cells, v: &Value) -> String {
    let Some(first) = v.as_array().and_then(|rows| rows.first()) else {
        return "none".into();
    };
    if first.get("edition").is_some() && first.get("receipt_id").is_some() {
        return table(
            &[
                "EDITION",
                "CANDIDATE",
                "TRIM",
                "SHA256",
                "TARGET",
                "CHANGED SINCE RELEASE",
            ],
            &rows(
                v,
                &[
                    &|r| c.cell(&r["edition"]),
                    &|r| c.short(&r["candidate"]),
                    &|r| c.cell(&r["trim"]),
                    &|r| c.short(&r["sha256"]),
                    &|r| target(&r["target"]),
                    &|r| c.cell(&r["changed_since_release"]),
                ],
            ),
        );
    }
    if first.get("report").is_some() {
        return table(
            &[
                "REPORT",
                "CANDIDATE",
                "SCOPE",
                "PLAN",
                "SAMPLE",
                "STATUS",
                "FAILED",
            ],
            &rows(
                v,
                &[
                    &|r| c.short(&r["report"]),
                    &|r| match r["names"].as_array().and_then(|n| n.first()) {
                        Some(name) => c.cell(name),
                        None => c.cell(&r["candidate"]),
                    },
                    &|r| c.cell(&r["scope"]),
                    &|r| c.cell(&r["revision"]),
                    &|r| c.short(&r["sample"]),
                    &|r| c.cell(&r["status"]),
                    &|r| c.cell(&r["failed"]),
                ],
            ),
        );
    }
    if first.get("ncr").is_some() {
        return table(
            &["NCR", "CANDIDATE", "CHARACTERISTIC", "STATUS", "REASON"],
            &rows(
                v,
                &[
                    &|r| c.cell(&r["ncr"]),
                    &|r| c.cell(&r["candidate"]),
                    &|r| c.cell(&r["characteristic"]),
                    &|r| c.cell(&r["status"]),
                    &|r| c.cell(&r["reason"]),
                ],
            ),
        );
    }
    if first.get("request").is_some() && first.get("brief").is_some() {
        return table(
            &["REQUEST", "BASELINE", "ALTERNATIVES", "DECIDED", "BRIEF"],
            &rows(
                v,
                &[
                    &|r| c.cell(&r["request"]),
                    &|r| c.cell(&r["baseline"]),
                    &|r| c.cell(&r["alternatives"]),
                    &|r| c.cell(&r["decided"]),
                    &|r| c.cell(&r["brief"]),
                ],
            ),
        );
    }
    table(
        &["CANDIDATE", "NAMES", "TRIM", "STATUS", "EDITIONS", "INTENT"],
        &rows(
            v,
            &[
                &|r| c.short(&r["candidate"]),
                &|r| c.cell(&r["names"]),
                &|r| c.cell(&r["trim"]),
                &|r| c.cell(&r["status"]),
                &|r| c.cell(&r["editions"]),
                &|r| c.cell(&r["intent"]),
            ],
        ),
    )
}

fn policy(c: &Cells, v: &Value) -> String {
    let mut facts = vec![
        ("required", c.cell(&v["required"])),
        (
            "rule",
            "publish needs a live accept decision on each requirement, citing a live observation that meets it".into(),
        ),
    ];
    let map = |o: &Value| -> String {
        o.as_object()
            .into_iter()
            .flatten()
            .map(|(k, x)| format!("{k}: {}", c.cell(x)))
            .collect::<Vec<_>>()
            .join("; ")
    };
    if v["roles"].is_object() {
        facts.push(("roles", map(&v["roles"])));
    }
    if v["concessions"].is_object() {
        facts.push(("concessions", map(&v["concessions"])));
    }
    if let Some(requirements) = v["requirements"].as_object() {
        let lines: Vec<String> = requirements
            .iter()
            .map(|(scope, r)| {
                let conditions: Vec<String> = r
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(_, x)| !x.is_null() && **x != Value::Bool(false))
                    .map(|(k, x)| format!("{k} {}", c.cell(x)))
                    .collect();
                format!("{scope}: {}", conditions.join(", "))
            })
            .collect();
        facts.push(("requirements", lines.join("\n")));
    }
    pairs(&facts)
}

fn log(c: &Cells, v: &Value) -> String {
    table_or(
        &[
            "TX", "HASH", "TIME", "COMMAND", "CHANNEL", "SIGNER", "RECORDS",
        ],
        rows(
            v,
            &[
                &|t| t["tx"].to_string(),
                &|t| c.short(&t["hash"]),
                &|t| c.cell(&t["recorded_at"]),
                &|t| c.cell(&t["action"]),
                &|t| c.cell(&t["channel"]),
                &|t| c.cell(&t["signer"]),
                &|t| {
                    let mut said: Vec<String> = Vec::new();
                    let mut parts = 0;
                    for w in t["writes"].as_array().into_iter().flatten() {
                        match s(&w["kind"]) {
                            "" => {}
                            "part" => parts += 1,
                            _ => said.push(s(&w["summary"]).to_owned()),
                        }
                    }
                    match parts {
                        0 => {}
                        1 | 2 => said.extend(
                            t["writes"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter(|w| w["kind"] == "part")
                                .map(|w| s(&w["summary"]).to_owned()),
                        ),
                        n => said.push(format!("{n} parts")),
                    }
                    let changed = list(c, &t["changes"]);
                    if !changed.is_empty() {
                        said.push(format!("{} changed", changed.join(" and ")));
                    }
                    said.join(", ")
                },
            ],
        ),
        "no transactions",
    )
}

fn verify(c: &Cells, v: &Value) -> String {
    let l = &v["ledger"];
    let mut facts = vec![(
        "ledger",
        format!(
            "{}, hash chain {}, {} match their logged digests",
            count(
                l["transactions"].as_u64().unwrap_or(0) as usize,
                "transaction"
            ),
            s(&l["chain"]),
            count(l["records"].as_u64().unwrap_or(0) as usize, "record")
        ),
    )];
    facts.push(("head", s(&l["head"]).to_owned()));
    let signed: Vec<String> = l["signed_by"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, n)| format!("{name} {n} ({})", key_ids(c, &l["keys"][name])))
        .collect();
    if !signed.is_empty() {
        facts.push((
            "signed",
            format!("{}, each trusted when it signed", signed.join(", ")),
        ));
    }
    let changes: Vec<String> = l["catalog_changes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| format!("tx:{} ({})", t["tx"], s(&t["action"])))
        .collect();
    if !changes.is_empty() {
        facts.push((
            "catalog",
            format!("signers or policy changed at {}", changes.join(", ")),
        ));
    }
    let r = &v["release"];
    if !r.is_null() {
        let decisions = r["dispositions"].as_array().cloned().unwrap_or_default();
        let same = decisions
            .iter()
            .filter(|d| d["at_release"] == d["replayed"])
            .count();
        facts.push((
            "release",
            format!(
                "{} replays from receipt {}: {} of {} decisions match, gate {}, {}",
                s(&r["edition"]),
                c.short(&r["receipt_id"]),
                same,
                decisions.len(),
                if r["evidence_gate_open"] == true {
                    "open"
                } else {
                    "closed"
                },
                count(
                    r["review_records"].as_u64().unwrap_or(0) as usize,
                    "review record"
                )
            ),
        ));
    }
    let a = &v["attestation"];
    if !a.is_null() {
        facts.push((
            "attested",
            format!(
                "by {}, envelope {}, statement matches the ledger",
                s(&a["signer"]),
                c.short(&a["sha256"])
            ),
        ));
    }
    let b = &v["rebuild"];
    if !b.is_null() {
        facts.push((
            "rebuilt",
            format!(
                "{} from {} with composer {}, {}",
                c.short(&b["sha256"]),
                count(
                    b["sources"].as_array().map_or(0, Vec::len),
                    "pinned source file"
                ),
                c.short(&b["composer"]["used"]),
                if b["identical"] == true {
                    "byte-identical to the release"
                } else {
                    "different bytes"
                }
            ),
        ));
    }
    facts.push(("verified", verdict(c, v)));
    pairs(&facts)
}

/// `yes`, or `no` followed by each problem on its own line.
fn verdict(c: &Cells, v: &Value) -> String {
    let problems = list(c, &v["problems"]);
    if problems.is_empty() && v["verified"] != false {
        "yes".into()
    } else {
        std::iter::once("no".to_owned())
            .chain(problems)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// A signer's public keys, shortened.
fn key_ids(c: &Cells, keys: &Value) -> String {
    let keys: Vec<String> = keys
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| format!("key {}", c.short(k)))
        .collect();
    keys.join(", ")
}

fn attest(c: &Cells, v: &Value) -> String {
    pairs(&[
        (
            "attested",
            format!("{} in {}", s(&v["edition"]), s(&v["attestation"])),
        ),
        (
            "subject",
            format!(
                "{} sha256 {}",
                s(&v["subject"]["name"]),
                c.short(&v["subject"]["digest"]["sha256"])
            ),
        ),
        (
            "predicate",
            format!(
                "SLSA provenance v1, {} resolved dependencies, {}",
                v["resolved_dependencies"].as_u64().unwrap_or(0),
                count(v["byproducts"].as_u64().unwrap_or(0) as usize, "byproduct")
            ),
        ),
        (
            "signed",
            format!("{}, envelope {}", s(&v["signer"]), c.short(&v["sha256"])),
        ),
    ])
}

fn provenance(c: &Cells, v: &Value) -> String {
    let yes = |r: &Value| c.cell(&r["verified"]);
    let tx = |r: &Value| c.cell(&r["tx"]);
    let mut body = Vec::new();
    let mut notes = Vec::new();
    let g = &v["glb"];
    if !g.is_null() {
        body.push(vec![
            "glb".into(),
            format!("{}, bytes of {}", c.short(&g["sha256"]), s(&g["edition"])),
            "-".into(),
            "-".into(),
            yes(g),
        ]);
    }
    let save = &v["save"];
    if !save.is_null() {
        body.push(vec![
            "save".into(),
            format!(
                "{}/{}, load {}",
                s(&save["instance"]),
                s(&save["event"]),
                s(&save["load"])
            ),
            c.cell(&save["signer"]),
            tx(save),
            yes(save),
        ]);
    }
    let l = &v["load"];
    if !l.is_null() {
        body.push(vec![
            "load".into(),
            format!(
                "{}, {} {}, bytes of {}",
                s(&l["event"]),
                s(&l["selected_resource"]),
                c.short(&l["selected_sha256"]),
                c.cell(&l["bytes_of"])
            ),
            c.cell(&l["packager"]),
            tx(l),
            yes(l),
        ]);
        if l["matches_release"] == false {
            let reason = if s(&l["fallback_reason"]).is_empty() {
                format!("ran {}", s(&l["selected_resource"]))
            } else {
                format!("fell back to {}", s(&l["selected_resource"]))
            };
            notes.push((
                "stale pack",
                format!(
                    "{} was built for {} ({}) and {reason} with the bytes of {} ({})",
                    s(&l["event"]),
                    s(&l["requested_edition"]),
                    c.short(&l["requested_sha256"]),
                    c.cell(&l["bytes_of"]),
                    c.short(&l["selected_sha256"])
                ),
            ));
        }
    }
    let r = &v["release"];
    body.push(vec![
        "release".into(),
        format!("{}, GLB {}", s(&r["edition"]), c.short(&r["sha256"])),
        c.cell(&r["signer"]),
        tx(r),
        yes(r),
    ]);
    let a = &v["attestation"];
    if a.is_null() {
        body.push(vec![
            "attestation".into(),
            "none".into(),
            "-".into(),
            "-".into(),
            "-".into(),
        ]);
    } else {
        body.push(vec![
            "attestation".into(),
            format!("envelope {}", c.short(&a["sha256"])),
            c.cell(&a["signer"]),
            tx(a),
            yes(a),
        ]);
    }
    for d in v["decisions"].as_array().into_iter().flatten() {
        body.push(vec![
            "decision".into(),
            format!(
                "{} {}, {} at release, {} now",
                s(&d["handle"]),
                s(&d["scope"]),
                s(&d["at_release"]),
                s(&d["now"])
            ),
            c.cell(&d["signer"]),
            tx(d),
            yes(d),
        ]);
    }
    for o in v["observations"].as_array().into_iter().flatten() {
        let attachment = match o["attachment"]["file"].as_str() {
            Some(file) => format!(", {file} {}", c.short(&o["attachment"]["sha256"])),
            None => String::new(),
        };
        body.push(vec![
            "observation".into(),
            format!("{} {}{attachment}", s(&o["handle"]), s(&o["scope"])),
            c.cell(&o["signer"]),
            tx(o),
            yes(o),
        ]);
    }
    for p in v["parts"].as_array().into_iter().flatten() {
        body.push(vec![
            "part".into(),
            format!("{} at {}", s(&p["part"]), s(&p["role"])),
            c.cell(&p["signer"]),
            tx(p),
            yes(p),
        ]);
    }
    for f in v["sources"].as_array().into_iter().flatten() {
        body.push(vec![
            "source".into(),
            format!("{} {}", s(&f["file"]), c.short(&f["sha256"])),
            c.cell(&f["signer"]),
            tx(f),
            yes(f),
        ]);
    }
    let keys: Vec<String> = v["keys"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, k)| format!("{name} {}", key_ids(c, k)))
        .collect();
    if !keys.is_empty() {
        notes.push(("keys", keys.join("\n")));
    }
    notes.push(("verified", verdict(c, v)));
    format!(
        "{}\n{}",
        table(&["LINK", "RECORD", "SIGNER", "TX", "VERIFIED"], &body),
        pairs(&notes)
    )
}

fn orders(c: &Cells, v: &Value) -> String {
    let mut body = Vec::new();
    for o in v.as_array().into_iter().flatten() {
        for (role, delta) in o["changes"].as_object().into_iter().flatten() {
            body.push(vec![
                c.cell(&o["name"]),
                format!("{}-{}", o["first"], o["last"]),
                role.clone(),
                part_id(c, &delta["from"]),
                part_id(c, &delta["to"]),
            ]);
        }
    }
    table_or(
        &["ORDER", "BUILDS", "POSITION", "FROM", "TO"],
        body,
        "no orders in force",
    )
}

/// A slot or finish selection by its id.
fn part_id(c: &Cells, selection: &Value) -> String {
    match selection {
        Value::Object(o) => o
            .get("id")
            .map(|id| c.cell(id))
            .unwrap_or_else(|| c.cell(selection)),
        other => c.cell(other),
    }
}

fn schedule(c: &Cells, v: &Value) -> String {
    let mut out = vec![format!(
        "order {}: {} {} {} builds {}-{}{}",
        s(&v["name"]),
        s(&v["trim"]),
        s(&v["pack"]),
        s(&v["platform"]),
        v["first"],
        v["last"],
        if v["supersedes"].is_null() {
            String::new()
        } else {
            format!(", supersedes {}", s(&v["supersedes"]))
        }
    )];
    let body: Vec<Vec<String>> = v["changes"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(role, d)| vec![role.clone(), part_id(c, &d["from"]), part_id(c, &d["to"])])
        .collect();
    out.push(table(&["POSITION", "FROM", "TO"], &body));
    out.join("\n")
}

fn conflicts(c: &Cells, v: &Value) -> String {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            format!(
                "{}: {} requires {}",
                s(&x["order"]),
                s(&x["position"]),
                part_id(c, &x["required"])
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn impact(c: &Cells, v: &Value) -> String {
    let part = s(&v["part"]);
    let mut out = vec![part.to_string()];
    out.push(table_or(
        &["CANDIDATE", "NAMES", "STATUS", "PATHS"],
        rows(
            &v["candidates"],
            &[
                &|r| c.short(&r["candidate"]),
                &|r| c.cell(&r["names"]),
                &|r| c.cell(&r["status"]),
                &|r| c.cell(&r["paths"]),
            ],
        ),
        "no candidate selects it",
    ));
    out.push(table_or(
        &["EDITION", "AS DESIGNED", "INSTALLATION", "LOADS"],
        rows(
            &v["editions"],
            &[
                &|r| c.cell(&r["edition"]),
                &|r| match r["design_paths"].as_array() {
                    Some(p) if p.is_empty() => "not selected".into(),
                    _ => c.cell(&r["design_paths"]),
                },
                &|r| c.cell(&r["installation"]),
                &|r| c.cell(&r["loads"]),
            ],
        ),
        "no released edition selects it",
    ));
    let mut none = Vec::new();
    let mut section = |key: &str, empty: &str, text: String| {
        if v[key].as_array().is_some_and(|r| !r.is_empty()) {
            out.push(text);
        } else {
            none.push(empty.to_owned());
        }
    };
    section(
        "loads",
        "loads",
        table(
            &["LOAD", "LOADED", "STATUS", "POSSIBLE EDITIONS"],
            &rows(
                &v["loads"],
                &[
                    &|r| c.cell(&r["load"]),
                    &|r| c.short(&r["selected_sha256"]),
                    &|r| c.cell(&r["status"]),
                    &|r| {
                        r["possible_editions_and_paths"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|p| c.cell(&p[0]))
                            .collect::<Vec<_>>()
                            .join(", ")
                    },
                ],
            ),
        ),
    );
    section(
        "saves",
        "saves",
        table(
            &["SAVE", "CURRENT EVENT", "STATUS"],
            &rows(
                &v["saves"],
                &[
                    &|r| c.cell(&r["instance"]),
                    &|r| c.cell(&r["current"]["event"]),
                    &|r| c.cell(&r["current"]["status"]),
                ],
            ),
        ),
    );
    section(
        "orders",
        "orders",
        table(
            &["ORDER", "BUILDS", "BEFORE", "AFTER"],
            &rows(
                &v["orders"],
                &[
                    &|r| c.cell(&r["name"]),
                    &|r| {
                        format!(
                            "{} {} {}-{}",
                            s(&r["pack"]),
                            s(&r["platform"]),
                            r["first"],
                            r["last"]
                        )
                    },
                    &|r| c.cell(&r["baseline_paths"]),
                    &|r| c.cell(&r["candidate_paths"]),
                ],
            ),
        ),
    );
    if !none.is_empty() {
        out.push(format!("no {}", none.join(", no ")));
    }
    out.join("\n")
}

fn trace_forward(c: &Cells, v: &Value) -> String {
    let mut head = format!(
        "{}  observation on {}",
        c.cell(&v["handle"]),
        s(&v["scope"])
    );
    if v["withdrawn"] == true {
        head.push_str(", withdrawn");
    }
    let mut lines = vec![head];
    if !v["note"].is_null() {
        lines.push(format!("note: {}", s(&v["note"])));
    }
    if !v["if_withdrawn"].is_null() {
        lines.push(effects(c, &v["if_withdrawn"], None, None));
    }
    let mut cited = Vec::new();
    for e in v["editions"].as_array().into_iter().flatten() {
        for d in e["decisions"].as_array().into_iter().flatten() {
            let then = &d["at_release"];
            let now = s(&d["current"]["status"]);
            let live = list(c, &d["live"]);
            cited.push(vec![
                c.cell(&e["edition"]),
                c.cell(&d["handle"]),
                s(&then["scope"]).to_owned(),
                format!(
                    "{} → {}",
                    s(&then["status"]),
                    if now.is_empty() { "withdrawn" } else { now }
                ),
                if live.is_empty() {
                    "none".into()
                } else {
                    live.join(", ")
                },
            ]);
        }
    }
    lines.push(table_or(
        &[
            "EDITION",
            "DECISION",
            "REQUIREMENT",
            "AT RELEASE → NOW",
            "LIVE SUPPORT",
        ],
        cited,
        "no edition cited it",
    ));
    lines.push(table_or(
        &["LOAD", "STATUS", "SAVES"],
        rows(
            &v["installations"],
            &[&|i| c.cell(&i["load"]), &|i| c.cell(&i["status"]), &|i| {
                i["service_events"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|e| format!("{}/{}", s(&e["instance"]), s(&e["event"])))
                    .collect::<Vec<_>>()
                    .join(", ")
            }],
        ),
        "no observed loads",
    ));
    lines.join("\n")
}

fn trace_back(c: &Cells, v: &Value) -> String {
    let mut out = Vec::new();
    for event in v["history"].as_array().into_iter().flatten() {
        let load = &event["observed_load"];
        out.push(format!(
            "{}/{}: load {} installed {}",
            s(&event["instance"]),
            s(&event["event"]),
            s(&event["load"]),
            c.short(&load["selected_sha256"])
        ));
        let origins = event["possible_releases"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if origins.is_empty() {
            out.push("  no released edition has these bytes".into());
        }
        for origin in &origins {
            out.push(format!(
                "  {} (receipt {})",
                s(&origin["edition"]),
                c.short(&origin["receipt"])
            ));
            let mut body = Vec::new();
            for d in origin["at_release"].as_array().into_iter().flatten() {
                let now = origin["current"]
                    .as_array()
                    .and_then(|cs| cs.iter().find(|x| x["id"] == d["id"]))
                    .map_or("withdrawn".to_owned(), |x| c.cell(&x["status"]));
                let support = origin["grounds"][s(&d["id"])]["support"].clone();
                let files: Vec<String> = support
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|o| origin["grounds"][s(o)]["attachment"]["file"].as_str())
                    .map(str::to_owned)
                    .collect();
                body.push(vec![
                    c.cell(&d["scope"]),
                    c.cell(&d["status"]),
                    now,
                    if files.is_empty() {
                        "-".into()
                    } else {
                        files.join(", ")
                    },
                ]);
            }
            for line in table(&["REQUIREMENT", "AT RELEASE", "NOW", "EVIDENCE"], &body).lines() {
                out.push(format!("  {line}"));
            }
        }
    }
    if out.is_empty() {
        "no installations".into()
    } else {
        out.join("\n")
    }
}

/// The view for one command, if it has one; anything else prints its JSON.
/// `fit-map`: the verdict first, then the base car, dead options and replays.
fn fit_map(_c: &Cells, v: &Value) -> String {
    let findings = v["findings"].as_array().cloned().unwrap_or_default();
    let of = |code: &str| {
        findings
            .iter()
            .filter(|f| s(&f["code"]) == code)
            .collect::<Vec<_>>()
    };
    let orderable: f64 = s(&v["orderable"]).parse().unwrap_or(0.0);
    let fitting: f64 = s(&v["fitting"]).parse().unwrap_or(0.0);
    let share = if orderable > 0.0 {
        100.0 * fitting / orderable
    } else {
        0.0
    };
    let mut out = vec![pairs(&[
        ("orderable", format!("{orderable:.3e} cars")),
        ("fitting", format!("{fitting:.3e} ({share:.1}%)")),
        (
            "base car",
            if v["base_fits"] == true {
                "fits".into()
            } else {
                "clashes".into()
            },
        ),
    ])];
    let base = of("base-clash");
    if !base.is_empty() {
        out.push(table(
            &["BASE CAR", "PART", "AGAINST", "CLEARANCE"],
            &base
                .iter()
                .map(|f| {
                    vec![
                        s(&f["path"]).into(),
                        s(&f["part"]).into(),
                        s(&f["against"]).into(),
                        format!("{} mm", f["clearance_mm"]),
                    ]
                })
                .collect::<Vec<_>>(),
        ));
    }
    let dead = of("dead-option");
    if !dead.is_empty() {
        // One row per part: the positions where it can never fit and its best clearance.
        let mut parts: Vec<(String, Vec<String>, f64)> = Vec::new();
        for f in &dead {
            let part = s(&f["part"]).to_owned();
            let at = s(&f["path"])
                .split("__")
                .next()
                .unwrap_or("")
                .trim_start_matches("Wheel")
                .to_owned();
            let best = f["best_clearance_mm"].as_f64().unwrap_or(f64::NAN);
            match parts.iter_mut().find(|(p, _, _)| *p == part) {
                Some((_, hubs, b)) => {
                    hubs.push(at);
                    *b = b.max(best);
                }
                None => parts.push((part, vec![at], best)),
            }
        }
        out.push(table(
            &["NEVER FITS", "AT", "BEST CLEARANCE"],
            &parts
                .into_iter()
                .map(|(p, hubs, b)| vec![p, hubs.join(" "), format!("{b} mm")])
                .collect::<Vec<_>>(),
        ));
    }
    let dup = of("duplicate-placement");
    if !dup.is_empty() {
        out.push(format!(
            "{} would put a wheel assembly on another hub",
            count(dup.len(), "order")
        ));
    }
    for check in v["catalog"].as_array().into_iter().flatten() {
        out.push(format!(
            "[{}] {}: {}",
            s(&check["code"]),
            s(&check["path"]),
            s(&check["detail"])
        ));
    }
    if let Some(rules) = v["proposed_rules"].as_object().filter(|r| !r.is_empty()) {
        out.push(format!(
            "{} would close the offer (fit-map --write-rules)",
            count(rules.len(), "exclusion rule")
        ));
    }
    if let Some(replays) = v["replays"].as_array().filter(|r| !r.is_empty()) {
        out.push(table(
            &["REPLAY", "HUB", "PREDICTED", "INTERSECTING PAIRS", "AGREES"],
            &replays
                .iter()
                .map(|r| {
                    let car = r["car"]
                        .as_object()
                        .map(|o| {
                            o.values()
                                .map(|x| s(x).to_owned())
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .unwrap_or_default();
                    vec![
                        if car.is_empty() {
                            "base car".into()
                        } else {
                            car
                        },
                        s(&r["hub"]).into(),
                        format!("{} mm", r["predicted_mm"]),
                        r["intersecting_pairs"].to_string(),
                        if r["agrees"] == true {
                            "yes".into()
                        } else {
                            "NO".into()
                        },
                    ]
                })
                .collect::<Vec<_>>(),
        ));
    }
    out.join("\n\n")
}

pub fn render(command: &str, v: &Value, c: &Cells) -> Option<String> {
    Some(match command {
        "fit-map" => fit_map(c, v),
        "init" => pairs(&[
            ("catalog", c.cell(&v["catalog"])),
            ("trims", c.cell(&v["trims"])),
        ]),
        "inspect" => {
            let files: Vec<Vec<String>> = v["files"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(path, sha)| vec![path.clone(), c.short(sha)])
                .collect();
            format!(
                "{}\n{}",
                pairs(&[
                    ("nodes", c.cell(&v["nodes"])),
                    ("materials", c.cell(&v["materials"])),
                ]),
                table(&["FILE", "SHA256"], &files)
            )
        }
        "check" => propose(c, v, false),
        "propose" => propose(c, v, true),
        "stage" => s(v
            .get("output")
            .filter(|o| o.is_string())
            .unwrap_or(&v["glb"]))
        .to_owned(),
        "compare" => compare(c, v),
        "evidence" | "decide" => record_line(c, v),
        "withdraw" => withdraw(c, v),
        "coverage" => coverage(c, v),
        "history" => history(c, v),
        "why" => why(c, v),
        "publish" => publish(c, v),
        "where-used" => table_or(
            &["CANDIDATE", "STATUS", "LEVEL", "PATH", "ITEM", "SOURCE"],
            rows(
                &v["uses"],
                &[
                    &|u| match u["edition"].as_str() {
                        Some(e) => e.to_owned(),
                        None => c.cell(&u["candidate"]),
                    },
                    &|u| c.cell(&u["status"]),
                    &|u| c.cell(&u["level"]),
                    &|u| {
                        u["path"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|p| s(p).to_owned())
                            .collect::<Vec<_>>()
                            .join("/")
                    },
                    &|u| c.cell(&u["item"]),
                    &|u| match s(&u["kind"]) {
                        "assembly" => "assembly".into(),
                        _ => c.cell(&u["source"]["file"]),
                    },
                ],
            ),
            "no released edition or open candidate carries it",
        ),
        "inspect-fit" => report(c, &v["id"], &v["report"], v["reused"] == true),
        "show" => show(c, v),
        "list" => listing(c, v),
        "policy" => policy(c, v),
        "trust" | "untrust" => table_or(
            &["SIGNER", "PUBLIC KEY", "ROLES"],
            v["signers"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| {
                    vec![
                        s(&r["name"]).to_owned(),
                        s(&r["public_key"]).chars().take(16).collect(),
                        c.cell(&r["roles"]),
                    ]
                })
                .collect(),
            "no signers",
        ),
        "add-part" => {
            let d = &v["definition"];
            let source = &d["source"];
            let from = match s(&source["type"]) {
                "subtree" => format!("subtree {} of {}", s(&source["node"]), s(&source["file"])),
                _ => format!("whole scene of {}", s(&source["file"])),
            };
            let pinned = list(c, &v["pinned"]);
            let mut out = format!(
                "{} {}: {}, {from}",
                if v["added"] == true {
                    "added"
                } else {
                    "unchanged"
                },
                s(&v["part"]),
                s(&d["kind"])
            );
            if !pinned.is_empty() {
                out.push_str(&format!("; pinned {}", pinned.join(", ")));
            }
            out
        }
        "log" => log(c, v),
        "verify" => verify(c, v),
        "attest" => attest(c, v),
        "provenance" => provenance(c, v),
        "trace" => trace(v),
        "holds" => table_or(
            &["NCR", "HELD ON", "CHARACTERISTIC", "REASON"],
            rows(
                v,
                &[
                    &|h| c.cell(&h["ncr"]),
                    &|h| c.cell(&h["candidate"]),
                    &|h| c.cell(&h["characteristic"]),
                    &|h| c.cell(&h["reason"]),
                ],
            ),
            "no holds",
        ),
        "open-ncr" => format!(
            "opened {} on {}: {} failed in report {}; reinspect against plan {}",
            s(&v["ncr"]),
            c.cell(&v["candidate"]),
            s(&v["characteristic"]),
            c.short(&v["report"]),
            c.short(&v["plan"])
        ),
        "reinspect" => format!(
            "closed {} for {}: fit report {} passes",
            s(&v["ncr"]),
            c.cell(&v["candidate"]),
            c.short(&v["report"])
        ),
        "concession" => format!(
            "granted a concession on {} for {} {} builds {}-{} by {}",
            s(&v["ncr"]),
            s(&v["pack"]),
            s(&v["platform"]),
            v["first"],
            v["last"],
            s(&v["author"])
        ),
        "first-article" => format!(
            "qualified {}: {} replaces {} at {} on trim {}\ntrial {}, fit report {}, engine review {}",
            s(&v["name"]),
            s(&v["substitute"]),
            s(&v["replaces"]),
            s(&v["role"]),
            s(&v["trim"]),
            c.cell(&v["candidate"]),
            c.short(&v["report"]),
            c.cell(&v["review"])
        ),
        "substitutes" => table_or(
            &["NAME", "SUBSTITUTE", "REPLACES"],
            rows(
                &v["approved"],
                &[
                    &|a| c.cell(&a["name"]),
                    &|a| c.cell(&a["substitute"]),
                    &|a| c.cell(&a["replaces"]),
                ],
            ),
            "none",
        ),
        "supersede" | "successor" => format!(
            "{} → {}: {}",
            s(&v["previous"]),
            s(&v["successor"]),
            s(&v["reason"])
        ),
        "schedule" => schedule(c, v),
        "orders" => orders(c, v),
        "queue-package" => format!(
            "queued {}: {} for {} {} build {}",
            s(&v["job"]),
            c.cell(&v["candidate"]),
            s(&v["pack"]),
            s(&v["platform"]),
            v["build"]
        ),
        "package-queue" => table_or(
            &["JOB", "BUILD", "CANDIDATE", "STATUS", "CONFLICT"],
            rows(
                v,
                &[
                    &|j| c.cell(&j["job"]),
                    &|j| format!("{} {} {}", s(&j["pack"]), s(&j["platform"]), j["build"]),
                    &|j| c.cell(&j["candidate"]),
                    &|j| c.cell(&j["status"]),
                    &|j| {
                        let text = conflicts(c, &j["conflicts"]);
                        if text.is_empty() { "-".into() } else { text }
                    },
                ],
            ),
            "no queued packages",
        ),
        "service" => format!(
            "recorded {}/{}: load {} installed {}",
            s(&v["instance"]),
            s(&v["event"]),
            s(&v["load"]),
            c.short(&v["installed_sha256"])
        ),
        "garage-history" => table_or(
            &["EVENT", "PREVIOUS", "LOAD", "INSTALLED", "BYTES OF"],
            rows(
                v,
                &[
                    &|e| c.cell(&e["event"]),
                    &|e| c.cell(&e["previous"]),
                    &|e| c.cell(&e["load"]),
                    &|e| c.short(&e["installed_sha256"]),
                    &|e| c.cell(&e["bytes_of"]),
                ],
            ),
            "no installations",
        ),
        "impact" => impact(c, v),
        "handoff" => {
            let body = rows(
                &v["choices"],
                &[
                    &|x| c.cell(&x["request"]),
                    &|x| c.cell(&x["decision"]["alternative"]),
                    &|x| c.cell(&x["decision"]["verdict"]),
                    &|x| c.cell(&x["decision"]["candidate"]),
                    &|x| {
                        x["selected_parts"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|p| format!("{} {}", s(&p["role"]), part_id(c, &p["after"])))
                            .collect::<Vec<_>>()
                            .join(", ")
                    },
                    &|x| c.cell(&x["brief"]),
                ],
            );
            format!(
                "{}\n{}",
                s(&v["scope"]),
                table_or(
                    &[
                        "REQUEST",
                        "ALTERNATIVE",
                        "VERDICT",
                        "CANDIDATE",
                        "SELECTS",
                        "BRIEF"
                    ],
                    body,
                    "no decisions"
                )
            )
        }
        "trace-forward" => trace_forward(c, v),
        "trace-back" => trace_back(c, v),
        "request" => format!(
            "request {} on {}: {}\nalternatives {}",
            s(&v["request"]),
            c.cell(&v["baseline"]),
            s(&v["brief"]),
            list(c, &v["alternatives"]).join(", ")
        ),
        "resolve-request" => format!(
            "{}: {} {} for {} by {}{}",
            s(&v["request"]),
            s(&v["alternative"]),
            match s(&v["verdict"]) {
                "accept" => "accepted",
                _ => "rejected",
            },
            s(&v["scope"]),
            s(&v["author"]),
            if v["candidate"].is_null() {
                String::new()
            } else {
                format!(" (candidate {})", c.cell(&v["candidate"]))
            }
        ),
        "show-request" => format!(
            "{}  baseline {}  \"{}\"\n{}",
            s(&v["request"]),
            c.cell(&v["baseline"]),
            s(&v["brief"]),
            table(
                &[
                    "ALTERNATIVE",
                    "CANDIDATE",
                    "GLB SHA256",
                    "DISPOSITION",
                    "INTENT"
                ],
                &rows(
                    &v["proposals"],
                    &[
                        &|p| c.cell(&p["alternative"]),
                        &|p| c.cell(&p["candidate"]),
                        &|p| c.short(&p["sha256"]),
                        &|p| match (s(&p["verdict"]), p["chosen"] == true) {
                            ("accept", false) => "-".into(),
                            _ => c.cell(&p["verdict"]),
                        },
                        &|p| c.cell(&p["intent"]),
                    ],
                ),
            )
        ),
        "register-load" => format!(
            "registered {}: {} {} for {}, signed by {}",
            s(&v["event"]),
            s(&v["selected_resource"]),
            c.short(&v["selected_sha256"]),
            s(v.get("edition")
                .filter(|e| e.is_string())
                .unwrap_or(&v["trial_label"])),
            s(&v["packager"])
        ),
        "loads" => {
            let Some(first) = v.as_array().and_then(|rows| rows.first()) else {
                return Some("no loads".into());
            };
            format!(
                "{} release sha256 {}\n{}",
                s(first
                    .get("edition")
                    .filter(|e| e.is_string())
                    .unwrap_or(&first["trial_label"])),
                c.short(&first["requested_sha256"]),
                table(
                    &["LOAD", "RESOURCE", "LOADED", "BYTES OF", "FALLBACK"],
                    &rows(
                        v,
                        &[
                            &|l| c.cell(&l["event"]),
                            &|l| c.cell(&l["selected_resource"]),
                            &|l| c.short(&l["selected_sha256"]),
                            &|l| c.cell(&l["bytes_of"]),
                            &|l| {
                                let reason = s(&l["fallback_reason"]);
                                if reason.is_empty() {
                                    String::new()
                                } else {
                                    reason.to_owned()
                                }
                            },
                        ],
                    ),
                )
            )
        }
        _ => return None,
    })
}

/// A Dive trace as the model's steps: one row per state, each variable in a
/// column, sets joined and the frozen record as its decision and true flags.
fn trace(v: &Value) -> String {
    let value = |x: &Value| -> String {
        if let Some(set) = x.get("set").and_then(Value::as_array) {
            let items: Vec<&str> = set.iter().filter_map(Value::as_str).collect();
            return if items.is_empty() {
                "-".into()
            } else {
                items.join(", ")
            };
        }
        if let Some(record) = x.get("record").and_then(Value::as_object) {
            let mut parts = vec![
                record
                    .get("decision")
                    .and_then(Value::as_str)
                    .unwrap_or("-")
                    .to_owned(),
            ];
            parts.extend(
                record
                    .iter()
                    .filter(|(_, flag)| **flag == Value::Bool(true))
                    .map(|(name, _)| name.clone()),
            );
            return parts.join(", ");
        }
        match x {
            Value::Bool(b) => if *b { "yes" } else { "no" }.into(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }
    };
    let variables: Vec<&str> = v["variables"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut headers = vec!["STEP".to_owned(), "ACTION".to_owned()];
    headers.extend(variables.iter().map(|name| name.to_uppercase()));
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    let body: Vec<Vec<String>> = v["states"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, state)| {
            let mut row = vec![
                i.to_string(),
                state["action"]["name"].as_str().unwrap_or("-").to_owned(),
            ];
            row.extend(variables.iter().map(|name| value(&state["values"][*name])));
            row
        })
        .collect();
    table(&headers, &body)
}
