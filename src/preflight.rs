//! Typed preflight findings for a catalog and a requested selection.
//!
//! Every violation carries a stable code, the catalog or occurrence path it concerns
//! and a human detail. A check collects every violation it can before stopping, so a
//! maker sees the whole list at once instead of fixing one error per run.
use serde::{Serialize, Serializer, ser::SerializeStruct};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum PreflightError {
    /// The catalog file does not parse against the schema.
    InvalidCatalog {
        detail: String,
    },
    /// The catalog declares a schema version this build does not read.
    UnsupportedSchema {
        version: u32,
    },
    /// Nested assemblies and option rules need schema version 2.
    SchemaFeature {
        feature: &'static str,
    },
    /// The catalog declares no root mounts.
    NoMounts,
    /// A name is not a short ASCII identifier.
    InvalidIdentifier {
        path: String,
        value: String,
    },
    /// A command-line override does not have the expected shape.
    MalformedArgument {
        path: String,
        expected: &'static str,
    },
    UnknownTrim {
        trim: String,
    },
    UnknownFinish {
        finish: String,
    },
    UnknownMount {
        role: String,
    },
    UnknownPart {
        path: String,
        part: String,
    },
    UnknownRequest {
        request: String,
    },
    /// A `--set-all` revision matches no position of its kind.
    SetAllUnmatched {
        part: String,
        kind: String,
    },
    /// A root mount has no selected part or assembly.
    MissingSelection {
        path: String,
    },
    /// A selection names an occurrence that the resolved tree does not contain.
    UndeclaredOccurrence {
        path: String,
    },
    /// A part or assembly is a different kind from its position.
    KindMismatch {
        path: String,
        part: String,
        expected: String,
        found: String,
    },
    InvalidAssembly {
        path: String,
        assembly: String,
    },
    Cycle {
        path: String,
        assembly: String,
    },
    /// Occurrence names may not contain the nested path separator.
    ReservedSeparator {
        path: String,
    },
    /// Two occurrences of the same kind would sit in the same place, leaving another empty.
    DuplicatePlacement {
        path: String,
        other: String,
    },
    /// A rotation is not a unit quaternion.
    InvalidRotation {
        path: String,
    },
    /// A coordinate or color channel is outside its finite range.
    NonFinite {
        path: String,
        detail: String,
    },
    /// An option rule has no condition or no requirement.
    EmptyRule {
        rule: String,
    },
    /// A selection meets an option rule's condition but not its requirement.
    MissingRequired {
        rule: String,
        role: String,
        required: String,
        selected: Option<String>,
        condition: String,
    },
    /// A rule names a position or part that does not exist, so it can never fire.
    InertRule {
        rule: String,
        detail: String,
    },
    /// A catalog trim does not resolve to a valid car.
    TrimInvalid {
        trim: String,
        detail: String,
    },
    /// A selection meets an option rule's condition and picks a choice it excludes.
    ExcludedOption {
        rule: String,
        role: String,
        part: String,
        condition: String,
    },
    /// The adapter read a source file whose pin is missing or different.
    StalePin {
        file: String,
    },
    /// A named revision already has a different frozen definition.
    RevisionRebind {
        group: String,
        name: String,
    },
    /// A part revision already refers to different source inputs.
    SourceRebind {
        part: String,
    },
    /// Preserving an occurrence needs a baseline candidate.
    PreserveWithoutBaseline,
    /// A preserved occurrence changed against its baseline.
    PreservedChanged {
        role: String,
        aspect: String,
    },
    /// A named request applies to a different baseline.
    RequestBaseline {
        request: String,
    },
    /// A source file the selection reads is missing from the project.
    MissingSource {
        file: String,
    },
    /// The order names an alternative its request does not offer.
    UnknownAlternative {
        request: String,
        alternative: String,
    },
}

impl PreflightError {
    pub fn code(&self) -> &'static str {
        use PreflightError::*;
        match self {
            InvalidCatalog { .. } => "invalid-catalog",
            UnsupportedSchema { .. } => "unsupported-schema",
            SchemaFeature { .. } => "schema-feature",
            NoMounts => "no-mounts",
            InvalidIdentifier { .. } => "invalid-identifier",
            MalformedArgument { .. } => "malformed-argument",
            UnknownTrim { .. } => "unknown-trim",
            UnknownFinish { .. } => "unknown-finish",
            UnknownMount { .. } => "unknown-mount",
            UnknownPart { .. } => "unknown-part",
            UnknownRequest { .. } => "unknown-request",
            SetAllUnmatched { .. } => "set-all-unmatched",
            MissingSelection { .. } => "missing-selection",
            UndeclaredOccurrence { .. } => "undeclared-occurrence",
            KindMismatch { .. } => "kind-mismatch",
            InvalidAssembly { .. } => "invalid-assembly",
            Cycle { .. } => "cycle",
            ReservedSeparator { .. } => "reserved-separator",
            InvalidRotation { .. } => "invalid-rotation",
            DuplicatePlacement { .. } => "duplicate-placement",
            NonFinite { .. } => "non-finite",
            EmptyRule { .. } => "empty-rule",
            MissingRequired { .. } => "missing-required",
            ExcludedOption { .. } => "excluded-option",
            InertRule { .. } => "inert-rule",
            TrimInvalid { .. } => "trim-invalid",
            StalePin { .. } => "stale-pin",
            RevisionRebind { .. } => "revision-rebind",
            SourceRebind { .. } => "source-rebind",
            PreserveWithoutBaseline => "preserve-without-baseline",
            PreservedChanged { .. } => "preserved-changed",
            RequestBaseline { .. } => "request-baseline",
            UnknownAlternative { .. } => "unknown-alternative",
            MissingSource { .. } => "missing-source",
        }
    }

    pub fn path(&self) -> String {
        use PreflightError::*;
        match self {
            InvalidCatalog { .. } | UnsupportedSchema { .. } | SchemaFeature { .. } | NoMounts => {
                "botty.json".into()
            }
            InvalidIdentifier { path, .. }
            | MalformedArgument { path, .. }
            | UnknownPart { path, .. }
            | MissingSelection { path }
            | UndeclaredOccurrence { path }
            | KindMismatch { path, .. }
            | InvalidAssembly { path, .. }
            | Cycle { path, .. }
            | ReservedSeparator { path }
            | InvalidRotation { path }
            | DuplicatePlacement { path, .. }
            | NonFinite { path, .. } => path.clone(),
            SetAllUnmatched { part, .. } => format!("--set-all {part}"),
            UnknownTrim { trim } => format!("trims.{trim}"),
            UnknownFinish { finish } => format!("finishes.{finish}"),
            UnknownMount { role } | PreservedChanged { role, .. } => role.clone(),
            UnknownRequest { request } | RequestBaseline { request } => {
                format!("requests.{request}")
            }
            UnknownAlternative { request, .. } => format!("requests.{request}.alternatives"),
            MissingSource { file } => format!("pins.{file}"),
            TrimInvalid { trim, .. } => format!("trims.{trim}"),
            EmptyRule { rule }
            | MissingRequired { rule, .. }
            | ExcludedOption { rule, .. }
            | InertRule { rule, .. } => {
                format!("rules.{rule}")
            }
            StalePin { file } => format!("pins.{file}"),
            RevisionRebind { group, name } => format!("{group}.{name}"),
            SourceRebind { part } => format!("parts.{part}"),
            PreserveWithoutBaseline => "--preserve".into(),
        }
    }

    pub fn detail(&self) -> String {
        use PreflightError::*;
        match self {
            InvalidCatalog { detail }
            | NonFinite { detail, .. }
            | InertRule { detail, .. }
            | TrimInvalid { detail, .. } => detail.clone(),
            UnsupportedSchema { version } => format!("Unsupported catalog version {version}"),
            SchemaFeature { feature } => format!("{feature} require schema version 2"),
            NoMounts => "Declare at least one mount".into(),
            InvalidIdentifier { value, .. } => format!("Invalid identifier {value:?}"),
            MalformedArgument { expected, .. } => format!("Expected {expected}"),
            UnknownTrim { trim } => format!("Unknown trim {trim}"),
            UnknownFinish { finish } => format!("Unknown finish {finish}"),
            UnknownMount { role } => format!("Expected a declared mount, got {role}"),
            UnknownPart { part, .. } => format!("Unknown part {part}"),
            UnknownRequest { request } => format!("Unknown request {request}"),
            SetAllUnmatched { part, kind } => {
                format!("No position takes a {kind}, so --set-all {part} fits nothing")
            }
            MissingSelection { path } => format!("Missing base selection for {path}"),
            UndeclaredOccurrence { path } => {
                format!("Fitted role {path} differs from the declared mounts")
            }
            KindMismatch {
                path,
                part,
                expected,
                found,
            } => format!("{path} requires {expected}, received {found} ({part})"),
            InvalidAssembly { path, assembly } => format!("Invalid assembly {assembly} at {path}"),
            Cycle { path, assembly } => format!("Assembly cycle at {path}: {assembly}"),
            ReservedSeparator { path } => format!("Reserved path separator in {path}"),
            InvalidRotation { path } => format!("Rotation at {path} must be a unit quaternion"),
            DuplicatePlacement { path, other } => {
                format!("{path} would sit exactly where {other} already is")
            }
            EmptyRule { rule } => format!("Empty option rule {rule}"),
            MissingRequired {
                rule,
                role,
                required,
                selected,
                condition,
            } => format!(
                "Option rule {rule}: {condition} requires {role}={required}, selected {}",
                selected.as_deref().unwrap_or("nothing")
            ),
            ExcludedOption {
                rule,
                role,
                part,
                condition,
            } => format!("Option rule {rule}: {condition} excludes {role}={part}"),
            StalePin { file } => format!(
                "Missing or stale source pin: {file}; inspect the source and update its revision"
            ),
            RevisionRebind { group, name } => {
                format!("Revision {name} already has a different definition in {group}")
            }
            SourceRebind { part } => {
                format!("Part revision {part} already refers to different source inputs")
            }
            PreserveWithoutBaseline => "Preserving an occurrence requires --baseline".into(),
            PreservedChanged { role, aspect } => {
                format!("Preserved occurrence {role} changed {aspect}")
            }
            RequestBaseline { request } => format!("Request {request} baseline differs"),
            UnknownAlternative {
                request,
                alternative,
            } => format!("Request {request} has no alternative {alternative}"),
            MissingSource { file } => format!("Missing source file {file}"),
        }
    }
}

impl Serialize for PreflightError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("PreflightError", 3)?;
        s.serialize_field("code", self.code())?;
        s.serialize_field("path", &self.path())?;
        s.serialize_field("detail", &self.detail())?;
        s.end()
    }
}

impl fmt::Display for PreflightError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}: {}", self.code(), self.path(), self.detail())
    }
}

/// Every violation found before a check stopped.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PreflightReport {
    pub violations: Vec<PreflightError>,
}

impl PreflightReport {
    /// Succeed when nothing was found; otherwise fail with the whole list.
    pub fn check(violations: Vec<PreflightError>) -> anyhow::Result<()> {
        if violations.is_empty() {
            Ok(())
        } else {
            Err(Self { violations }.into())
        }
    }
}

impl From<PreflightError> for PreflightReport {
    fn from(violation: PreflightError) -> Self {
        Self {
            violations: vec![violation],
        }
    }
}

impl fmt::Display for PreflightReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.violations.len();
        write!(
            f,
            "Preflight found {n} violation{}",
            if n == 1 { "" } else { "s" }
        )?;
        for v in &self.violations {
            write!(f, "\n  {v}")?;
        }
        Ok(())
    }
}

impl std::error::Error for PreflightReport {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_code_path_and_detail() {
        let v = PreflightError::StalePin {
            file: "parts/a.glb".into(),
        };
        let json = serde_json::to_value(&v).unwrap();
        assert_eq!(json["code"], "stale-pin");
        assert_eq!(json["path"], "pins.parts/a.glb");
        assert!(
            json["detail"]
                .as_str()
                .unwrap()
                .contains("stale source pin")
        );
    }

    #[test]
    fn report_lists_every_violation() {
        let err = PreflightReport::check(vec![
            PreflightError::NoMounts,
            PreflightError::UnknownTrim {
                trim: "sport".into(),
            },
        ])
        .unwrap_err();
        let report = err.downcast_ref::<PreflightReport>().unwrap();
        assert_eq!(report.violations.len(), 2);
        let text = err.to_string();
        assert!(text.contains("[no-mounts]") && text.contains("[unknown-trim] trims.sport"));
        assert!(PreflightReport::check(Vec::new()).is_ok());
    }
}
