//! Typed failures. A refusal carries a stable code and the detail a client
//! needs to act on it. A failure without one, such as an I/O error, reports
//! the code `error`.
use crate::{PreflightReport, VerificationFailed};
use serde_json::{Map, Value, json};
use std::fmt;

#[derive(Debug)]
pub struct Refusal {
    pub code: &'static str,
    pub message: String,
    /// Extra fields merged into the error object, such as `missing`.
    pub detail: Value,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refusal {}

/// A refusal with a code, a message and detail fields.
pub(crate) fn refusal(
    code: &'static str,
    message: impl Into<String>,
    detail: Value,
) -> anyhow::Error {
    Refusal {
        code,
        message: message.into(),
        detail,
    }
    .into()
}

/// Fail with a code unless `condition` holds.
macro_rules! refuse_unless {
    ($condition:expr, $code:expr, $detail:expr, $($message:tt)+) => {
        if !$condition {
            return Err($crate::refusal::refusal($code, format!($($message)+), $detail));
        }
    };
}
pub(crate) use refuse_unless;

/// Fail with a code.
macro_rules! refuse {
    ($code:expr, $detail:expr, $($message:tt)+) => {
        return Err($crate::refusal::refusal($code, format!($($message)+), $detail))
    };
}
pub(crate) use refuse;

/// The error object a failed operation reports: `code`, `message` and the
/// refusal's detail. Preflight keeps its `violations` and verification its
/// report.
pub fn error_object(e: &anyhow::Error) -> Value {
    let mut object = Map::new();
    let detail = if let Some(report) = e.downcast_ref::<PreflightReport>() {
        object.insert("code".into(), json!("preflight"));
        serde_json::to_value(report).unwrap_or(Value::Null)
    } else if let Some(failed) = e.downcast_ref::<VerificationFailed>() {
        object.insert("code".into(), json!("verification-failed"));
        failed.0.clone()
    } else if let Some(r) = e.chain().find_map(|c| c.downcast_ref::<Refusal>()) {
        object.insert("code".into(), json!(r.code));
        r.detail.clone()
    } else {
        object.insert("code".into(), json!("error"));
        Value::Null
    };
    object.insert("message".into(), json!(error_text(e)));
    if let Value::Object(fields) = detail {
        for (key, value) in fields {
            object.entry(key).or_insert(value);
        }
    }
    Value::Object(object)
}

/// The failure as a maker reads it on stderr.
pub fn error_text(e: &anyhow::Error) -> String {
    if let Some(report) = e.downcast_ref::<PreflightReport>() {
        return report.to_string();
    }
    if let Some(failed) = e.downcast_ref::<VerificationFailed>() {
        return failed.to_string();
    }
    format!("{e:#}")
}
