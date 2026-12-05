//! Output. `--fields` and `--status` select from the JSON every client reads,
//! and the human view renders that same JSON as aligned tables and short
//! summaries, so the two can never disagree.
use serde_json::{Map, Value, json};

/// The fields and rows a request keeps.
#[derive(Debug, Default, Clone)]
pub struct Pick {
    /// Top-level keys, or dotted paths into each row of the result's table.
    pub fields: Vec<String>,
    /// Keep only table rows whose `status` matches; `unreleased` keeps every
    /// status except `released`.
    pub status: Option<String>,
}

/// Where `--status` looks for rows.
fn status_rows<'a>(command: &str, value: &'a mut Value) -> Option<&'a mut Value> {
    let path = match command {
        "list" | "package-queue" => "",
        "inspect-fit" => "/report/findings",
        "show" if value["kind"] == "report" => "/report/findings",
        "coverage" => "/scopes",
        "impact" => "/loads",
        "where-used" => "/uses",
        _ => return None,
    };
    value.pointer_mut(path)
}

/// The rows `--fields` projects when a field is not a top-level key.
fn table_path(command: &str, value: &Value) -> Option<&'static str> {
    Some(match command {
        "list" | "holds" | "orders" | "package-queue" | "garage-history" | "loads" | "log" => "",
        "where-used" => "/uses",
        "coverage" => "/scopes",
        "history" => "/chain",
        "why" => "/decisions",
        "compare" => "/observations",
        "inspect-fit" => "/report/findings",
        "show" if value["kind"] == "report" => "/report/findings",
        "show" if value["kind"] == "edition" || value["kind"] == "candidate" => "/decisions",
        "impact" => "/loads",
        "handoff" => "/choices",
        "trace-forward" => "/installations",
        "trace-back" => "/history",
        "show-request" => "/proposals",
        "substitutes" => "/approved",
        "publish" => "/dispositions",
        _ => return None,
    })
}

/// Whether a dotted path names a key in a JSON value, even one set to null.
fn has(value: &Value, path: &str) -> bool {
    match path.rsplit_once('.') {
        Some((head, key)) => at(value, head).get(key).is_some(),
        None => value.get(path).is_some(),
    }
}

/// A dotted path into a JSON value.
pub fn at<'a>(value: &'a Value, path: &str) -> &'a Value {
    let mut here = value;
    for key in path.split('.') {
        here = match here {
            Value::Object(o) => o.get(key).unwrap_or(&Value::Null),
            Value::Array(xs) => key
                .parse::<usize>()
                .ok()
                .and_then(|i| xs.get(i))
                .unwrap_or(&Value::Null),
            _ => &Value::Null,
        };
    }
    here
}

/// Keep the rows and fields a request picked. CLI and MCP share it.
pub fn select(command: &str, mut value: Value, pick: &Pick) -> anyhow::Result<Value> {
    if let Some(wanted) = &pick.status {
        let rows = status_rows(command, &mut value)
            .and_then(Value::as_array_mut)
            .ok_or_else(|| {
                crate::refusal::refusal(
                    "unsupported-filter",
                    format!(
                        "--status filters list, inspect-fit, show of a fit report, coverage, package-queue, impact and where-used, not {command}"
                    ),
                    json!({"option": "status", "command": command}),
                )
            })?;
        rows.retain(|row| {
            let status = row["status"].as_str().unwrap_or("");
            if wanted == "unreleased" {
                status != "released"
            } else {
                status == wanted
            }
        });
    }
    if pick.fields.is_empty() {
        return Ok(value);
    }
    if value.is_object() && pick.fields.iter().all(|f| has(&value, f)) {
        let kept: Map<String, Value> = pick
            .fields
            .iter()
            .map(|f| (f.clone(), at(&value, f).clone()))
            .collect();
        return Ok(Value::Object(kept));
    }
    let rows = table_path(command, &value)
        .and_then(|path| value.pointer(path))
        .and_then(Value::as_array)
        .ok_or_else(|| {
            let keys = match &value {
                Value::Object(o) => o.keys().cloned().collect::<Vec<_>>().join(", "),
                _ => String::new(),
            };
            crate::refusal::refusal(
                "unknown-field",
                format!(
                    "Unknown field {}; {command} has {keys}",
                    pick.fields.join(",")
                ),
                json!({"fields": pick.fields, "command": command}),
            )
        })?;
    for field in &pick.fields {
        if !(rows.is_empty() || rows.iter().any(|row| has(row, field))) {
            return Err(crate::refusal::refusal(
                "unknown-field",
                format!("Unknown field {field} in {command} rows"),
                json!({"fields": [field], "command": command}),
            ));
        }
    }
    Ok(json!(
        rows.iter()
            .map(|row| {
                pick.fields
                    .iter()
                    .map(|f| (f.clone(), at(row, f).clone()))
                    .collect::<Map<String, Value>>()
            })
            .collect::<Vec<_>>()
    ))
}

/// Whether a string is a full digest.
fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// A number with at most three decimals and no trailing zeros.
fn number(n: &serde_json::Number) -> String {
    match n.as_f64() {
        Some(x) if n.is_f64() => {
            let s = format!("{x:.3}");
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s == "-0" { "0".into() } else { s.into() }
        }
        _ => n.to_string(),
    }
}

/// How a value reads in a table cell: digests as handles, lists joined,
/// numbers rounded, nothing as `-`.
pub struct Cells<'a> {
    pub display: &'a dyn Fn(&str) -> String,
}

impl Cells<'_> {
    pub fn cell(&self, value: &Value) -> String {
        match value {
            Value::Null => "-".into(),
            Value::Bool(b) => if *b { "yes" } else { "no" }.into(),
            Value::Number(n) => number(n),
            Value::String(s) if digest(s) => (self.display)(s),
            Value::String(s) if s.is_empty() => "-".into(),
            Value::String(s) => s.clone(),
            Value::Array(xs) if xs.is_empty() => "-".into(),
            Value::Array(xs) => xs
                .iter()
                .map(|x| self.cell(x))
                .collect::<Vec<_>>()
                .join(", "),
            Value::Object(o) if o.is_empty() => "-".into(),
            Value::Object(o) => o
                .iter()
                .map(|(k, v)| format!("{k} {}", self.cell(v)))
                .collect::<Vec<_>>()
                .join(", "),
        }
    }

    /// A digest as its first seven characters, whatever it names.
    pub fn short(&self, value: &Value) -> String {
        match value.as_str() {
            Some(s) if digest(s) => s[..7].to_owned(),
            _ => self.cell(value),
        }
    }
}

/// Raw text for `--fields`: strings unquoted, digests in full.
fn raw(value: &Value) -> String {
    match value {
        Value::Null => "-".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Array(xs) => xs.iter().map(raw).collect::<Vec<_>>().join(","),
        Value::Object(_) => value.to_string(),
    }
}

/// An aligned table: two spaces between columns, no trailing spaces.
pub fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }
    let line = |cells: Vec<&str>| {
        let mut out = String::new();
        for (i, cell) in cells.iter().enumerate() {
            if i + 1 == cells.len() {
                out.push_str(cell);
            } else {
                out.push_str(cell);
                out.push_str(&" ".repeat(widths[i] - cell.chars().count() + 2));
            }
        }
        out.trim_end().to_owned()
    };
    let mut lines = vec![line(headers.to_vec())];
    for row in rows {
        lines.push(line(row.iter().map(String::as_str).collect()));
    }
    lines.join("\n")
}

/// Label-value lines with the values aligned.
pub fn pairs(rows: &[(&str, String)]) -> String {
    let width = rows.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
    rows.iter()
        .map(|(k, v)| {
            let indent = " ".repeat(width + 2);
            let v = v.replace('\n', &format!("\n{indent}"));
            format!("{k:width$}  {v}").trim_end().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The human view of one result.
pub fn render(
    command: &str,
    value: &Value,
    pick: &Pick,
    display: &dyn Fn(&str) -> String,
) -> String {
    let cells = Cells { display };
    if !pick.fields.is_empty() {
        return render_fields(value, pick, &cells);
    }
    crate::views::render(command, value, &cells)
        .unwrap_or_else(|| serde_json::to_string_pretty(value).unwrap_or_default())
}

/// A section with no view of its own: rows of objects as a table with a
/// column per key, an object as label-value lines.
fn section(cells: &Cells, value: &Value) -> Option<String> {
    match value {
        Value::Array(rows) if !rows.is_empty() && rows.iter().all(Value::is_object) => {
            let mut keys: Vec<&String> = Vec::new();
            for row in rows {
                for key in row.as_object().into_iter().flat_map(Map::keys) {
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }
            }
            let headers: Vec<String> = keys
                .iter()
                .map(|k| k.replace('_', " ").to_uppercase())
                .collect();
            let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
            let body: Vec<Vec<String>> = rows
                .iter()
                .map(|row| keys.iter().map(|k| cells.cell(&row[k.as_str()])).collect())
                .collect();
            Some(table(&headers, &body))
        }
        Value::Object(object) if !object.is_empty() && object.values().all(Value::is_object) => {
            let mut keys: Vec<&String> = Vec::new();
            for row in object.values() {
                for key in row.as_object().into_iter().flat_map(Map::keys) {
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }
            }
            let mut headers = vec!["KEY".to_owned()];
            headers.extend(keys.iter().map(|k| k.replace('_', " ").to_uppercase()));
            let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
            let body: Vec<Vec<String>> = object
                .iter()
                .map(|(name, row)| {
                    let mut line = vec![name.clone()];
                    line.extend(keys.iter().map(|k| cells.cell(&row[k.as_str()])));
                    line
                })
                .collect();
            Some(table(&headers, &body))
        }
        Value::Object(object) => {
            let lines: Vec<(&str, String)> = object
                .iter()
                .map(|(k, v)| (k.as_str(), cells.cell(v)))
                .collect();
            Some(pairs(&lines))
        }
        _ => None,
    }
}

/// `--fields` in human mode: bare values for one field, or a table when that
/// field is a section of rows; a raw table for several fields.
fn render_fields(value: &Value, pick: &Pick, cells: &Cells) -> String {
    let rows: Vec<&Value> = match value {
        Value::Array(rows) => rows.iter().collect(),
        other => vec![other],
    };
    // Selected rows are keyed by the field as written, dots included.
    let at = |row: &'_ Value, field: &str| -> Value {
        row.get(field)
            .cloned()
            .unwrap_or_else(|| at(row, field).clone())
    };
    if pick.fields.len() == 1
        && let [row] = rows.as_slice()
        && let Some(text) = section(cells, &at(row, &pick.fields[0]))
    {
        return text;
    }
    if pick.fields.len() == 1 {
        let field = &pick.fields[0];
        let mut lines = Vec::new();
        for row in rows {
            match at(row, field) {
                Value::Array(xs) => lines.extend(xs.iter().map(raw)),
                one => lines.push(raw(&one)),
            }
        }
        return lines.join("\n");
    }
    let headers: Vec<String> = pick.fields.iter().map(|f| f.to_uppercase()).collect();
    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
    let body: Vec<Vec<String>> = rows
        .iter()
        .map(|row| pick.fields.iter().map(|f| raw(&at(row, f))).collect())
        .collect();
    table(&headers, &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_round_to_three_places() {
        let n = |x: f64| number(&serde_json::Number::from_f64(x).unwrap());
        assert_eq!(n(0.54412), "0.544");
        assert_eq!(n(0.27), "0.27");
        assert_eq!(n(1.0), "1");
        assert_eq!(n(-0.0001), "0");
        assert_eq!(number(&serde_json::Number::from(42)), "42");
    }

    #[test]
    fn tables_align_without_trailing_spaces() {
        let t = table(
            &["A", "LONG HEADER"],
            &[
                vec!["x".into(), "".into()],
                vec!["wide cell".into(), "1".into()],
            ],
        );
        assert_eq!(t, "A          LONG HEADER\nx\nwide cell  1");
    }

    #[test]
    fn status_and_fields_select_rows() {
        let value =
            json!([{"candidate":"a","status":"released"},{"candidate":"b","status":"rejected"}]);
        let pick = Pick {
            fields: vec!["candidate".into()],
            status: Some("unreleased".into()),
        };
        assert_eq!(
            select("list", value.clone(), &pick).unwrap(),
            json!([{"candidate":"b"}])
        );
        let one = Pick {
            fields: vec!["candidate".into()],
            status: None,
        };
        let cells = Cells {
            display: &|s: &str| s.to_owned(),
        };
        assert_eq!(
            render_fields(&select("list", value, &one).unwrap(), &one, &cells),
            "a\nb"
        );
        let bad = Pick {
            fields: vec![],
            status: Some("pass".into()),
        };
        assert!(select("history", json!({}), &bad).is_err());
    }

    #[test]
    fn fields_pick_top_level_keys_or_row_paths() {
        let value = json!({"part":"p","uses":[{"edition":"e","source":{"file":"f.glb"}}]});
        let keys = Pick {
            fields: vec!["part".into()],
            status: None,
        };
        assert_eq!(
            select("where-used", value.clone(), &keys).unwrap(),
            json!({"part":"p"})
        );
        let rows = Pick {
            fields: vec!["edition".into(), "source.file".into()],
            status: None,
        };
        assert_eq!(
            select("where-used", value, &rows).unwrap(),
            json!([{"edition":"e","source.file":"f.glb"}])
        );
        let nested = Pick {
            fields: vec!["release.bom.trim".into()],
            status: None,
        };
        let edition = json!({"kind":"edition","release":{"bom":{"trim":"rally"}},"decisions":[]});
        assert_eq!(
            select("show", edition, &nested).unwrap(),
            json!({"release.bom.trim":"rally"})
        );
    }
}
