//! Verification job: check real runs. `botty-release explore` writes every
//! short schedule through the proved transitions for Dive to validate.
//!
//! Run schedules of review events through the proved transitions and record
//! every state they pass through as a Dive trace over `models/Release.tla`.
//!
//! ```console
//! $ botty-release run propose inspect:a decide:accept:a publish
//! $ botty-release explore 6 target/traces
//! ```
//!
//! `run` prints one trace. `explore` writes one trace for every schedule of
//! the given length, and for every shorter schedule after which no event can
//! happen.
use std::path::Path;
use std::process::ExitCode;

use botty_release::model::{Ground, Grounds};
use botty_release::review::Review;
use botty_release::support::Verdict;
use botty_release::trace;
#[allow(unused_imports)]
use vstd::prelude::*;

/// Something a maker or the catalog can do to one candidate's review.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    /// `propose`: the candidate is stored.
    Propose,
    /// `evidence`: an observation becomes a ground.
    Inspect(Ground),
    /// `decide`: a verdict citing some grounds.
    Decide(Verdict, Grounds),
    /// `withdraw` of a ground's observation.
    Withdraw(Ground),
    /// `withdraw` of the standing decision.
    Reopen,
    /// The catalog stops or starts requiring the inspection.
    Policy,
    /// `publish`.
    Publish,
}

impl Event {
    /// The model action the event is.
    fn action(self) -> &'static str {
        match self {
            Event::Propose => "Propose",
            Event::Inspect(_) => "Inspect",
            Event::Decide(..) => "Decide",
            Event::Withdraw(_) => "Withdraw",
            Event::Reopen => "Reopen",
            Event::Policy => "Policy",
            Event::Publish => "Publish",
        }
    }
}

/// Apply `event` through the proved transition, or `None` when it cannot
/// happen in this state.
fn step(review: &Review, event: Event) -> Option<Review> {
    let review = review.clone();
    let (next, happened) = match event {
        Event::Propose => review.propose(),
        Event::Inspect(g) => review.inspect(g),
        Event::Decide(v, g) => review.decide(v, g),
        Event::Withdraw(g) => review.withdraw(g),
        Event::Reopen => review.reopen(),
        Event::Policy => review.policy(),
        Event::Publish => review.publish(),
    };
    happened.then_some(next)
}

fn ground(name: &str) -> Option<Ground> {
    match name {
        "a" => Some(Ground::A),
        "b" => Some(Ground::B),
        _ => None,
    }
}

fn grounds(names: &str) -> Option<Grounds> {
    let mut set = Grounds { a: false, b: false };
    for c in names.chars() {
        match c {
            'a' if !set.a => set.a = true,
            'b' if !set.b => set.b = true,
            _ => return None,
        }
    }
    Some(set)
}

/// Parse `propose`, `inspect:a`, `decide:accept:ab`, `withdraw:b`, `reopen`,
/// `policy` or `publish`.
fn parse(word: &str) -> Option<Event> {
    let parts: Vec<&str> = word.split(':').collect();
    match parts.as_slice() {
        ["propose"] => Some(Event::Propose),
        ["inspect", g] => ground(g).map(Event::Inspect),
        ["decide", verdict, rest @ ..] if rest.len() <= 1 => {
            let verdict = match *verdict {
                "accept" => Verdict::Accept,
                "reject" => Verdict::Reject,
                _ => return None,
            };
            grounds(rest.first().copied().unwrap_or("")).map(|g| Event::Decide(verdict, g))
        }
        ["withdraw", g] => ground(g).map(Event::Withdraw),
        ["reopen"] => Some(Event::Reopen),
        ["policy"] => Some(Event::Policy),
        ["publish"] => Some(Event::Publish),
        _ => None,
    }
}

/// Run one schedule and return its trace, or the first event that could not
/// happen.
fn run(words: &[String]) -> Result<String, String> {
    let mut review = Review::new();
    let mut rows = vec![trace::row(&review.state(), None)];
    for word in words {
        let event = parse(word).ok_or_else(|| format!("unknown event `{word}`"))?;
        review = step(&review, event)
            .ok_or_else(|| format!("`{word}` cannot happen after {} step(s)", rows.len() - 1))?;
        rows.push(trace::row(&review.state(), Some(event.action())));
    }
    Ok(trace::document(&rows))
}

/// Every event a maker or the catalog could attempt.
fn events() -> Vec<Event> {
    let both = [Ground::A, Ground::B];
    let mut all = vec![Event::Propose];
    all.extend(both.map(Event::Inspect));
    for verdict in [Verdict::Accept, Verdict::Reject] {
        for (a, b) in [(false, false), (true, false), (false, true), (true, true)] {
            all.push(Event::Decide(verdict, Grounds { a, b }));
        }
    }
    all.extend(both.map(Event::Withdraw));
    all.extend([Event::Reopen, Event::Policy, Event::Publish]);
    all
}

/// Collect the trace of every schedule of exactly `depth` events, and of
/// every shorter schedule after which nothing more can happen.
fn explore(review: &Review, rows: &mut Vec<String>, depth: usize, traces: &mut Vec<String>) {
    if depth == 0 {
        traces.push(trace::document(rows));
        return;
    }
    let mut moved = false;
    for event in events() {
        if let Some(next) = step(review, event) {
            moved = true;
            rows.push(trace::row(&next.state(), Some(event.action())));
            explore(&next, rows, depth - 1, traces);
            rows.pop();
        }
    }
    if !moved {
        traces.push(trace::document(rows));
    }
}

/// Write the trace of every schedule of `depth` events into `directory`.
fn write_all(depth: usize, directory: &Path) -> Result<usize, String> {
    let review = Review::new();
    let mut traces = Vec::new();
    explore(
        &review,
        &mut vec![trace::row(&review.state(), None)],
        depth,
        &mut traces,
    );
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    for (index, trace) in traces.iter().enumerate() {
        let path = directory.join(format!("{index:06}.json"));
        std::fs::write(&path, trace).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(traces.len())
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match arguments.split_first() {
        Some((command, schedule)) if command == "run" => run(schedule),
        Some((command, [depth, directory])) if command == "explore" => depth
            .parse::<usize>()
            .map_err(|error| error.to_string())
            .and_then(|depth| write_all(depth, Path::new(directory)))
            .map(|count| format!("{count} traces")),
        _ => Err(String::from(
            "usage: botty-release run EVENT... | botty-release explore DEPTH DIRECTORY",
        )),
    };
    match outcome {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("botty-release: {message}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{events, parse, run};

    #[test]
    fn every_event_parses_back() {
        let words = [
            "propose",
            "inspect:a",
            "inspect:b",
            "decide:accept",
            "decide:accept:a",
            "decide:accept:b",
            "decide:accept:ab",
            "decide:reject",
            "decide:reject:a",
            "decide:reject:b",
            "decide:reject:ab",
            "withdraw:a",
            "withdraw:b",
            "reopen",
            "policy",
            "publish",
        ];
        let parsed: Vec<_> = words.iter().map(|w| parse(w).unwrap()).collect();
        assert_eq!(parsed, events());
        assert!(parse("decide:accept:aa").is_none());
        assert!(parse("inspect:c").is_none());
    }

    #[test]
    fn publication_needs_live_accepted_evidence() {
        let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        let guarded = run(&words(&["propose", "publish"]));
        assert_eq!(guarded.is_err(), !cfg!(feature = "weak"));
        assert!(
            run(&words(&[
                "propose",
                "inspect:a",
                "decide:accept:a",
                "publish"
            ]))
            .is_ok()
        );
        let withdrawn = run(&words(&[
            "propose",
            "inspect:a",
            "decide:accept:a",
            "withdraw:a",
            "publish",
        ]));
        assert_eq!(withdrawn.is_err(), !cfg!(feature = "weak"));
    }

    #[test]
    fn events_that_cannot_happen_are_reported() {
        let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        assert!(run(&words(&["inspect:a"])).is_err());
        assert!(run(&words(&["propose", "reopen"])).is_err());
        assert!(run(&words(&["propose", "decide:accept:a"])).is_err());
        assert!(run(&words(&["frobnicate"])).is_err());
    }
}
