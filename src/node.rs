//! Node.js, which runs the bundled composer and fit workers. The shop checks
//! once per process that `node` starts and is recent enough, and refuses with
//! `node-not-found` or `node-too-old` before any work that needs it.
use crate::refusal::refusal;
use anyhow::Result;
use serde_json::json;
use std::{io::ErrorKind, process::Command, sync::OnceLock};

/// The oldest Node release the bundled workers support.
pub const MINIMUM: (u64, u64) = (22, 12);

/// The outcome of the one `node --version` check: the version string, or the
/// refusal's code, message and detail.
type Checked = std::result::Result<String, (&'static str, String, serde_json::Value)>;

static VERSION: OnceLock<Checked> = OnceLock::new();

/// `major.minor` from a `node --version` line such as `v22.12.0`.
fn parse(version: &str) -> Option<(u64, u64)> {
    let mut parts = version.trim().trim_start_matches('v').split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

fn check() -> Checked {
    let wanted = format!("{}.{}", MINIMUM.0, MINIMUM.1);
    let output = match Command::new("node").arg("--version").output() {
        Ok(output) => output,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err((
                "node-not-found",
                format!(
                    "Node.js {wanted} or later is required to compose and measure cars, and no node is on PATH; install Node.js and run again"
                ),
                json!({"required": wanted}),
            ));
        }
        Err(e) => {
            return Err((
                "node-not-found",
                format!("Could not start node: {e}"),
                json!({"required": wanted}),
            ));
        }
    };
    let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    match parse(&version) {
        Some(found) if found >= MINIMUM => Ok(version),
        _ => Err((
            "node-too-old",
            format!(
                "Node.js {wanted} or later is required to compose and measure cars; node on PATH reports {}",
                if version.is_empty() {
                    "no version"
                } else {
                    &version
                }
            ),
            json!({"required": wanted, "found": version}),
        )),
    }
}

/// The version of the `node` on PATH, checked once per process.
pub(crate) fn version() -> Result<String> {
    VERSION
        .get_or_init(check)
        .clone()
        .map_err(|(code, message, detail)| refusal(code, message, detail))
}

/// A `node` command, after checking that a supported Node is on PATH.
pub(crate) fn command() -> Result<Command> {
    version()?;
    Ok(Command::new("node"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_major_then_minor() {
        assert_eq!(parse("v22.12.0"), Some((22, 12)));
        assert_eq!(parse("v24.1.0\n"), Some((24, 1)));
        assert_eq!(parse("garbage"), None);
        assert!(parse("v22.11.9").unwrap() < MINIMUM);
        assert!(parse("v23.0.0").unwrap() >= MINIMUM);
    }
}
