//! Verification job: check real runs. Writes runs as Dive traces, which
//! `dive validate-trace` checks against `models/Release.tla`.
//!
//! Dive traces over the variables of `models/Release.tla`.
//!
//! A trace is a list of model states, each labeled with the action that led
//! to it. `dive validate-trace` checks that the first state satisfies `Init`,
//! that each step satisfies `Next`, and that each label names an action that
//! is true on its step.
use crate::model::{Disposition, Grounds, Ruling, State};

/// The model's variables in the order `Release.tla` declares them.
pub const VARIABLES: [&str; 7] = [
    "proposed",
    "observed",
    "withdrawn",
    "ruling",
    "cited",
    "required",
    "frozen",
];

fn set(g: Grounds) -> String {
    let mut items = Vec::new();
    if g.a {
        items.push("\"a\"");
    }
    if g.b {
        items.push("\"b\"");
    }
    format!("{{\"set\":[{}]}}", items.join(","))
}

fn ruling(r: Ruling) -> &'static str {
    match r {
        Ruling::Open => "open",
        Ruling::Accept => "accept",
        Ruling::Reject => "reject",
    }
}

fn decision(d: Disposition) -> &'static str {
    match d {
        Disposition::Empty => "empty",
        Disposition::Open => "open",
        Disposition::Accept => "accept",
        Disposition::Reject => "reject",
    }
}

/// One state as a trace row, labeled with the model action that produced it.
/// The first row of a trace has no label.
pub fn row(state: &State, action: Option<&str>) -> String {
    let action = match action {
        Some(name) => format!("{{\"name\":\"{name}\"}}"),
        None => String::from("null"),
    };
    let f = state.frozen;
    format!(
        "{{\"action\":{action},\"values\":{{\"proposed\":{},\"observed\":{},\"withdrawn\":{},\"ruling\":\"{}\",\"cited\":{},\"required\":{},\"frozen\":{{\"record\":{{\"claimed\":{},\"decision\":\"{}\",\"evidence\":{},\"policy\":{}}}}}}}}}",
        state.proposed,
        set(state.observed),
        set(state.withdrawn),
        ruling(state.ruling),
        set(state.cited),
        state.required,
        f.claimed,
        decision(f.decision),
        f.evidence,
        f.policy,
    )
}

/// A recorded run as a dive-trace document. Its `behavior` ending claims
/// only that the rows are a run of the specification.
pub fn document(rows: &[String]) -> String {
    let variables: Vec<String> = VARIABLES.iter().map(|v| format!("\"{v}\"")).collect();
    format!(
        "{{\"format\":\"dive-trace\",\"version\":1,\"variables\":[{}],\"length\":{},\"ending\":{{\"kind\":\"behavior\"}},\"states\":[{}]}}",
        variables.join(","),
        rows.len(),
        rows.join(","),
    )
}
