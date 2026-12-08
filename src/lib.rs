//! Engine-independent selection and release records for rigid game cars.
use anyhow::{Context, Result, ensure};
use clap::Subcommand;
mod assembly;
use assembly::Fill;
mod audit;
mod catalog_edit;
mod changes;
mod delivery;
mod fit;
mod fitmap;
mod handles;
mod ledger;
mod listing;
mod node;
mod preflight;
pub mod provenance;
mod quality;
mod records;
pub mod refusal;
mod replay;
pub mod signing;
mod supplier;
mod trace;
pub mod view;
mod views;
use ledger::Ledger;
pub use preflight::{PreflightError, PreflightReport};
use quality::{ObservationContext, Requirement};
use records::{Event, History, Release as ReleaseRecord};
use refusal::{refusal, refuse, refuse_unless};
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cell::{OnceCell, RefCell},
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
};

type Map<T> = BTreeMap<String, T>;

/// The bundled composer that turns a resolved BOM into a GLB.
const COMPOSER: &[u8] = include_bytes!("../geometry/worker.mjs");

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Source {
    Whole { file: String },
    Subtree { file: String, node: String },
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// Supplier interface dimensions in meters, keyed by characteristic.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    interface_m: Map<f64>,
    kind: Kind,
    source: Source,
    /// Supplier forward direction in a Y-up source. Default is negative Z.
    #[serde(default)]
    forward: Forward,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub enum Forward {
    #[default]
    #[serde(rename = "-Z")]
    NegativeZ,
    #[serde(rename = "+Z")]
    PositiveZ,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub struct Kind(String);
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finish {
    /// Restrict this finish to materials on the named fitted occurrences.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    roles: BTreeSet<String>,
    material: String,
    rgba: [f64; 4],
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Trim {
    select: Map<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    #[serde(default)]
    policy: ReleasePolicy,
    schema_version: u32,
    #[serde(default)]
    assemblies: Map<assembly::Assembly>,
    #[serde(default)]
    rules: Map<assembly::Rule>,
    slots: Map<Kind>,
    parts: Map<Part>,
    pins: Map<String>,
    base: Map<String>,
    trims: Map<Trim>,
    finishes: Map<Finish>,
    /// How each wheel position moves in the game, for the catalog fit map.
    #[serde(default)]
    motion: Map<fitmap::Motion>,
    /// Who may sign this project's transactions: each signer's public key and roles.
    #[serde(default)]
    signers: signing::Signers,
}

/// Inspection requirements and authorities that gate publication.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReleasePolicy {
    required: BTreeSet<String>,
    /// Each signer's roles. `botty.json` keeps them under `signers`; the
    /// loaded policy and every release record carry a copy.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(skip)]
    roles: Map<BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    concessions: Map<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    requirements: Map<Requirement>,
}
#[derive(Debug, Serialize, Deserialize, JsonSchema, Subcommand)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    /// Install the starter catalog, editable kit, and release policy.
    Init {},
    /// Check a trim and its part choices, and build a throwaway GLB.
    Check(Selection),
    /// Build a candidate GLB and store it with its bill of materials.
    Propose(Selection),
    /// List the selected scene's real node and material names and all input file hashes.
    Inspect {
        /// GLB or glTF file in the project, such as delivery.glb.
        file: String,
    },
    /// Show which fitted parts changed between two candidates and which observations those changes affect.
    Compare {
        /// The earlier candidate or edition, such as rally-v1.
        before: String,
        /// The later candidate or edition, such as rally-v2.
        after: String,
    },
    /// Write out the exact GLB: an edition's released export or a candidate's inspection copy.
    Stage {
        /// Edition, candidate name, hex prefix or digest, such as rally-v2.
        candidate: String,
        /// Also write an immutable copy to this path in the project, such as rally.glb.
        #[arg(long)]
        to: Option<String>,
    },
    /// Record an attributed observation for a candidate property.
    Evidence(Observation),
    /// Accept or reject a property, optionally citing independent observations.
    Decide(Decision),
    /// Release a candidate as a named edition, freezing its review.
    Publish(Release),
    /// List candidates, editions, fit reports, nonconformances or requests.
    List {
        /// What to list: candidates, editions, reports, ncrs or requests.
        kind: listing::Kind,
        /// Only rows about this candidate, such as rally-v2.
        #[arg(long)]
        candidate: Option<String>,
        /// Only candidates released as this edition, such as rally-v1.
        #[arg(long)]
        edition: Option<String>,
        /// Only rows whose selection includes this part revision, such as nose.sport@2.
        #[arg(long)]
        part: Option<String>,
        /// Only fit reports on this requirement, such as WheelFL.fit.
        #[arg(long)]
        scope: Option<String>,
        /// Only rows of this trim, such as rally.
        #[arg(long)]
        trim: Option<String>,
    },
    /// Summarize an edition, candidate, review record or fit report.
    Show {
        /// Any record handle, such as rally-v2, rally-v2/engine or a hex prefix.
        handle: String,
    },
    /// Show the release policy, or edit it in botty.json.
    Policy(catalog_edit::PolicyEdit),
    /// Show a candidate's numbered review log, or an edition's with its release record.
    History {
        /// Candidate or edition, such as rally-v1.
        candidate: String,
        /// Cut an edition's review to what its release record froze.
        #[arg(long)]
        #[serde(default)]
        at_release: bool,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Explain one requirement on a candidate or edition: the live evidence behind
    /// each current decision and what withdrawing each cited observation would flip.
    Why {
        /// Candidate or edition, such as rally-v2.
        candidate: String,
        /// Requirement scope, such as WheelFL.fit or car.engine.
        requirement: String,
        /// Explain an edition as its release record froze it: the policy, review and concessions in force at publication.
        #[arg(long)]
        #[serde(default)]
        at_release: bool,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Show, for each current release requirement, the decisions and live evidence that cover it.
    Coverage {
        /// Candidate or edition, such as rally-v2.
        candidate: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Step through how one requirement's review on a candidate or edition reached its state.
    #[command(
        after_long_help = "With --json, prints the steps as a Dive trace of models/Release.tla."
    )]
    Trace {
        /// Candidate or edition, such as rally-v2.
        candidate: String,
        /// Requirement scope, such as WheelFL.fit.
        requirement: String,
    },
    /// Withdraw an observation or decision with its reason.
    Withdraw {
        /// CANDIDATE/LABEL, CANDIDATE/N, CANDIDATE:SCOPE, prefix or digest, such as rally-v2/fit.
        record: String,
        /// Who withdraws it; must be the signer, such as inspector.
        author: String,
        /// Why it no longer holds, such as "Measured the wrong hub".
        reason: String,
    },
    /// List released editions and candidates in review that carry a part or assembly revision, at every assembly level.
    WhereUsed {
        /// Part or assembly revision, such as nose.sport@2.
        part: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Check every car the catalog can build for wheel clearance through steering and suspension travel.
    FitMap {
        /// Rebuild the base car, the deepest clash and the tightest fit through the
        /// composer and check them with an independent overlap test.
        #[arg(long)]
        #[serde(default)]
        replay: bool,
        /// Add the proposed exclusion rules to botty.json, then report again.
        #[arg(long)]
        #[serde(default)]
        write_rules: bool,
    },
    /// Measure a candidate's wheel clearance against a revisioned chassis plan and keep the fit report.
    InspectFit {
        /// Candidate to measure, such as rally-v2.
        candidate: String,
        /// Fit plan file in the project, such as clearance.json.
        plan: String,
        /// Reuse an earlier measurement: a fit sample digest, a fit report, or a candidate whose reports measured one sample.
        #[arg(long)]
        reuse: Option<String>,
    },
    /// Open a nonconformance (NCR) that holds a candidate on a failed measurement.
    OpenNcr {
        /// Name for the nonconformance, such as oversize-tires.
        name: String,
        /// A fit report, or the candidate whose report fails the characteristic.
        report: String,
        /// The measured characteristic that failed, as the fit report names it, such as "Front-left arch clearance (m)".
        characteristic: String,
        /// What must change, such as "Fit tires that clear the arches".
        reason: String,
    },
    /// Close a nonconformance once a repaired candidate passes fresh measurements.
    Reinspect {
        /// The nonconformance, such as oversize-tires.
        ncr: String,
        /// A fit report, or the repaired candidate whose report passes the nonconformance's plan.
        report: String,
        /// What was done to fix it, such as "Refitted the stock tires and remeasured".
        instruction: String,
    },
    /// List unresolved holds on a candidate and the baselines it descends from.
    Holds {
        /// Candidate or edition, such as oversize-trial.
        candidate: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Let a candidate with an open nonconformance ship in a limited range of preview builds.
    Concession(quality::Concession),
    /// Approve a supplier part for first use at one position, citing a passing fit report and an engine review.
    FirstArticle {
        #[command(flatten)]
        #[serde(flatten)]
        article: supplier::ArticleSpec,
    },
    /// Show supplier substitutions currently supported at this position.
    Substitutes {
        /// Candidate or edition, such as rally-v2.
        candidate: String,
        /// Position in the car, such as WheelFL__Rim.
        role: String,
    },
    /// Name the successor of a supplier part or revisioned finish.
    Supersede {
        /// The revision being replaced, such as rim.basket@1.
        previous: String,
        /// The revision to use instead, such as rim.basket@2.
        successor: String,
        /// Why, such as "Supplier reissued the basket rim".
        reason: String,
    },
    /// Look up the recommended successor for a revision.
    Successor {
        /// Part or finish revision, such as rim.basket@1.
        revision: String,
    },
    /// Schedule a selection change for a pack, platform and inclusive range of game builds.
    Schedule {
        #[command(flatten)]
        #[serde(flatten)]
        order: delivery::OrderSpec,
    },
    /// List the scheduled selection changes in force for one game build.
    Orders {
        /// Trim, such as rally.
        trim: String,
        /// Content pack, such as winter.
        pack: String,
        /// Platform, such as console.
        platform: String,
        /// Game build number, such as 1042.
        build: u64,
    },
    /// Queue a candidate for a particular pack, platform and build.
    QueuePackage {
        /// Name for the package job, such as console-1081.
        name: String,
        /// Candidate or edition to package, such as rally-v2.
        candidate: String,
        /// Content pack, such as winter.
        pack: String,
        /// Platform, such as console.
        platform: String,
        /// Game build number, such as 1081.
        build: u64,
    },
    /// List queued packages that a scheduled change or rollback has made stale.
    PackageQueue {
        /// Only jobs affected by this scheduled change, such as winter-nose.
        #[arg(long)]
        order: Option<String>,
    },
    /// Record a package load: a game build loading a released car, signed by its packager.
    RegisterLoad {
        /// Name for the load, such as tour-clean.
        event: String,
        /// Directory in the project holding load.json and load.dsse.json, such as loads/tour.
        directory: String,
    },
    /// Inspect package loads for a released edition or staged candidate.
    Loads {
        /// Edition or candidate, such as rally-v2.
        edition: String,
    },
    /// Record that a saved car installed or replaced its car from a registered load.
    Service {
        /// The saved car, such as tour.
        instance: String,
        /// Name for this service event, such as first.
        event: String,
        /// The registered load it installed, such as tour-clean.
        load: String,
        /// Why, such as "New save".
        reason: String,
        /// The saved car's previous service event, such as first.
        #[arg(long)]
        previous: Option<String>,
    },
    /// Show the installation sequence for a saved car.
    GarageHistory {
        /// The saved car, such as tour.
        instance: String,
    },
    /// Trace a part revision through candidates, editions, loads and saved cars.
    Impact {
        /// Part revision, such as nose.stock@1.
        part: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Trace an observation forward through dependent decisions, releases and observed installations.
    TraceForward {
        /// Observation handle, such as rally-v2/fit.
        observation: String,
    },
    /// Trace a saved car back to the possible source editions and their supporting evidence.
    TraceBack {
        /// The saved car, such as tour.
        instance: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Record an artist brief and the alternatives under consideration.
    Request {
        /// Name for the request, such as winter.
        name: String,
        /// Candidate or edition the alternatives start from, such as rally-v1.
        baseline: String,
        /// The brief, such as "Try the sport nose for winter Rally".
        brief: String,
        /// Names of the alternatives, such as fleet and rally.
        #[arg(long = "alternative", required = true)]
        alternatives: Vec<String>,
    },
    /// Record the disposition for one alternative on a request.
    ResolveRequest {
        /// The request, such as winter.
        request: String,
        /// The alternative, such as rally.
        alternative: String,
        /// Who decides; must be the signer, such as artist.
        author: String,
        /// accept or reject.
        verdict: Verdict,
        /// Family, trim or stage the disposition applies to, such as winter-pack.
        #[arg(value_name = "TARGET")]
        scope: String,
        /// The candidate that implements the alternative; an accept defaults to the newest one proposed for it.
        #[arg(long)]
        candidate: Option<String>,
    },
    /// Show a request, the candidate proposed for each alternative and each decision.
    ShowRequest {
        /// The request, such as winter.
        request: String,
    },
    /// List the maker's request decisions for one family, trim or stage target.
    Handoff {
        /// Family, trim or stage, such as winter-pack.
        #[arg(value_name = "TARGET")]
        scope: String,
    },
    /// Add a part revision to botty.json and pin every file its source reads.
    AddPart(catalog_edit::PartSpec),
    /// Pin trusted signers in botty.json with their public keys and roles.
    Trust {
        /// Signer names; each must match the name its holder signs as, such as inspector.
        #[arg(required = true)]
        names: Vec<String>,
        /// The signer's public key; omit to read it from the local key of that name.
        #[arg(long)]
        key: Option<String>,
        /// A role such as maker, inspector, release-manager or packager. Given roles replace the
        /// signer's roles; with none, a pinned signer keeps its roles.
        #[arg(long)]
        #[serde(default)]
        role: Vec<String>,
    },
    /// Remove a trusted signer from botty.json.
    Untrust {
        /// Signer name, such as inspector.
        name: String,
    },
    /// Check that the ledger is intact: its hash chain, every signature and every record.
    /// Given an edition, also replay its release from the release record.
    Verify {
        /// Edition to replay, such as rally-v2; omit to check only the ledger.
        edition: Option<String>,
        /// Require the first transaction to be signed by this public key, or by the public key of
        /// the local key with this name.
        #[arg(long)]
        trust: Option<String>,
        /// Require the log to contain the transaction with this hash, such as the head an earlier
        /// verify printed, so a log cut back to before it fails.
        #[arg(long)]
        head: Option<String>,
        /// Recompose the edition's GLB in a scratch directory from its pinned source files and
        /// require the released bytes.
        #[arg(long)]
        #[serde(default)]
        rebuild: bool,
        /// Rebuild with this composer bundle, a file inside the project, instead of the bundled one.
        #[arg(long)]
        composer: Option<String>,
        /// Check this attestation file, inside the project, instead of the one the ledger holds.
        #[arg(long)]
        attestation: Option<String>,
    },
    /// Sign a provenance statement (in-toto, SLSA) for a released edition as a release
    /// manager, keep it in the ledger and write it beside the released GLB.
    Attest {
        /// Edition, such as rally-v2.
        edition: String,
    },
    /// Walk a saved car, an edition, or a GLB file or digest back to its pinned source files,
    /// with the signer of every link and whether it verifies.
    Provenance {
        /// A saved car, edition, GLB file or digest, such as tour.
        #[arg(value_name = "SAVE|EDITION|GLB")]
        target: String,
        /// Require the first transaction to be signed by this public key, or by the public key of
        /// the local key with this name.
        #[arg(long)]
        trust: Option<String>,
    },
    /// List logged transactions with their time, command, channel, catalog and the records each wrote.
    Log {
        /// Only transactions after an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        since: Option<String>,
    },
    /// Show machine-readable catalog and operation schemas.
    Schema {},
}
/// Commands that can write. Each appends to the ledger, edits botty.json
/// through it, or writes a new file in the project; none overwrites or
/// deletes a record. `policy` and `fit-map` write only when asked to edit,
/// and `stage` only with `to`, which writes a file but no transaction.
pub const WRITES: &[&str] = &[
    "init",
    "propose",
    "stage",
    "evidence",
    "decide",
    "publish",
    "policy",
    "withdraw",
    "fit-map",
    "inspect-fit",
    "open-ncr",
    "reinspect",
    "concession",
    "first-article",
    "supersede",
    "schedule",
    "queue-package",
    "register-load",
    "service",
    "request",
    "resolve-request",
    "add-part",
    "trust",
    "untrust",
    "attest",
];

impl Action {
    /// Whether this request writes a signed transaction to the ledger.
    fn writes(&self) -> bool {
        match self {
            Action::Policy(edit) => edit.edits(),
            Action::FitMap { write_rules, .. } => *write_rules,
            Action::Stage { .. } => false,
            action => WRITES.contains(&action.name().as_str()),
        }
    }

    /// The command name, as the CLI and MCP spell it.
    pub fn name(&self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| match v {
                Value::String(s) => Some(s),
                Value::Object(o) => o.keys().next().cloned(),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// The transaction a read is held to.
    fn as_of(&self) -> Option<&str> {
        use Action::*;
        match self {
            Coverage { as_of, .. }
            | History { as_of, .. }
            | Why { as_of, .. }
            | WhereUsed { as_of, .. }
            | Holds { as_of, .. }
            | Impact { as_of, .. }
            | TraceBack { as_of, .. } => as_of.as_deref(),
            _ => None,
        }
    }
}
#[derive(Debug, clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    /// Trim from botty.json to build, such as street or rally.
    trim: String,
    /// Name the stored candidate so later commands can use it, such as rally-v2 (propose only).
    #[arg(long)]
    name: Option<String>,
    /// Named request this change answers, sharing its baseline, such as winter.
    #[arg(long)]
    request: Option<String>,
    /// The request alternative this change implements, such as rally.
    #[arg(long)]
    alternative: Option<String>,
    /// Maker's change request, kept in the candidate BOM, such as "Sport nose for winter".
    #[arg(long)]
    intent: Option<String>,
    /// Prior candidate the preservation checks compare against, such as rally-v1.
    #[arg(long)]
    baseline: Option<String>,
    /// Occurrence whose selected revision, local geometry and mount must match the baseline, such as Body.
    #[arg(long)]
    #[serde(default)]
    preserve: Vec<String>,
    /// Override one fitted occurrence using ROLE=PART_REVISION, such as Front=nose.sport@2.
    #[arg(long = "set")]
    #[serde(default)]
    set: Vec<String>,
    /// Fit one part revision in every position of its kind, nested ones included, such as tire.oversize@1. A --set for a position wins.
    #[arg(long = "set-all")]
    #[serde(default)]
    set_all: Vec<String>,
    /// Set a hub in chassis space, meters, with ROLE=X,Y,Z, such as WheelFL=0.8,0.3,1.2.
    #[arg(long)]
    #[serde(default)]
    mount: Vec<String>,
    /// Finish revision to apply, such as mint@1.
    #[arg(long)]
    finish: Option<String>,
}
#[derive(Debug, clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    /// Candidate observed, such as rally-v2.
    candidate: String,
    /// Requirement or property observed, such as WheelFL.fit or car.engine.
    scope: String,
    /// Who observed it; must be the signer, such as inspector.
    observer: String,
    /// Label the observation, unique in the candidate's chain, so it can be named CANDIDATE/LABEL, such as side-view.
    #[arg(long)]
    label: Option<String>,
    /// Asset input the observation relies on, so a change to it makes the observation stale, such as part:WheelFL or mount:WheelFL.
    #[arg(long)]
    #[serde(default)]
    depends_on: Vec<String>,
    /// What was seen, such as "Front tire clears the arch".
    note: String,
    /// Evidence file in the project, such as drive.json.
    #[arg(long)]
    attachment: Option<String>,
    /// How it was observed, such as "Drive and steer".
    #[arg(long, default_value = "inspection")]
    #[serde(default = "inspection")]
    method: String,
    /// Game engine and version used, such as "Godot 4.7".
    #[arg(long)]
    engine: Option<String>,
    /// Camera setup used, such as orbit.
    #[arg(long)]
    camera: Option<String>,
    /// Lighting setup used, such as dusk.
    #[arg(long)]
    lighting: Option<String>,
    #[command(flatten)]
    #[serde(flatten)]
    context: ObservationContext,
}
#[derive(Debug, clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// Candidate decided on, such as rally-v2.
    candidate: String,
    /// Requirement or property decided, such as WheelFL.fit.
    scope: String,
    /// Who decides; must be the signer, such as reviewer.
    author: String,
    /// accept or reject.
    verdict: Verdict,
    /// The reason, such as "Arch clearance accepted".
    note: String,
    /// Label the decision, unique in the candidate's chain, so it can be named CANDIDATE/LABEL, such as fit-ok.
    #[arg(long)]
    label: Option<String>,
    /// Observations this decision cites: labels, positions or other record handles, such as side-view.
    #[arg(long)]
    #[serde(default)]
    support: Vec<String>,
    /// The decision this one replaces: `current` for the one standing now, or a record handle.
    #[arg(long)]
    supersedes: Option<String>,
}
#[derive(Debug, clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Release {
    /// Candidate to release, such as rally-v2.
    candidate: String,
    /// Edition name; defaults to the candidate's name.
    edition: Option<String>,
    /// Content pack the edition ships in, such as winter; give pack, platform and build together.
    #[arg(long)]
    pack: Option<String>,
    /// Platform the edition ships on, such as console.
    #[arg(long)]
    platform: Option<String>,
    /// Game build the edition ships in, such as 1042.
    #[arg(long)]
    build: Option<u64>,
}
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Accept,
    Reject,
}
impl Verdict {
    fn name(self) -> &'static str {
        match self {
            Verdict::Accept => "accept",
            Verdict::Reject => "reject",
        }
    }
}

fn inspection() -> String {
    "inspection".into()
}
fn now_ms() -> Result<u64> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis()
        .try_into()?)
}
fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(
        &fs::read(path).with_context(|| path.display().to_string())?,
    )?)
}
fn encoded<T: Serialize>(v: &T) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec_pretty(v)?)
}
fn slug_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}
fn slug(s: &str) -> Result<()> {
    ensure!(slug_ok(s), "Invalid identifier {s:?}");
    Ok(())
}
fn identifier(id: &str) -> Result<()> {
    ensure!(
        id.len() == 64
            && id
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "Invalid digest"
    );
    Ok(())
}
fn immutable(path: &Path, bytes: &[u8]) -> Result<()> {
    if path.is_file() {
        refuse_unless!(
            fs::read(path)? == bytes,
            "immutable-conflict",
            json!({"path": path.display().to_string()}),
            "Immutable record already exists with different contents: {}",
            path.display()
        );
        return Ok(());
    }
    let parent = path.parent().context("Missing parent")?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if let Err(e) = temp.persist_noclobber(path) {
        if e.error.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(e.into());
        }
        refuse_unless!(
            fs::read(path)? == bytes,
            "immutable-conflict",
            json!({"path": path.display().to_string()}),
            "Conflicting contents at {}",
            path.display()
        );
    }
    fs::File::open(parent)?.sync_all()?;
    Ok(())
}
/// The first line of a Git LFS pointer file.
const LFS_POINTER: &[u8] = b"version https://git-lfs.github.com/spec/v1";
/// Why a source file's bytes differ from its pinned digest, when the
/// cause is an unfetched Git LFS pointer.
fn lfs_hint(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(LFS_POINTER) {
        ": it is an unfetched Git LFS pointer; run `git lfs pull` to fetch it"
    } else {
        ""
    }
}
/// Refuse when a file that a worker request names under `dir` is an
/// unfetched Git LFS pointer, before Node tries to parse it as glTF.
fn refuse_lfs_pointers(dir: &Path, request: &Value) -> Result<()> {
    match request {
        Value::String(name) => {
            let path = dir.join(name);
            if !path.is_file() {
                return Ok(());
            }
            let mut head = [0u8; LFS_POINTER.len()];
            let read = fs::File::open(&path).and_then(|mut f| {
                use std::io::Read as _;
                f.read_exact(&mut head)
            });
            refuse_unless!(
                read.is_err() || head != LFS_POINTER,
                "lfs-pointer",
                json!({"file": name}),
                "{name} is an unfetched Git LFS pointer; run `git lfs pull` to fetch it"
            );
            Ok(())
        }
        Value::Array(items) => items.iter().try_for_each(|v| refuse_lfs_pointers(dir, v)),
        Value::Object(fields) => fields
            .values()
            .try_for_each(|v| refuse_lfs_pointers(dir, v)),
        _ => Ok(()),
    }
}
/// The project file a failed adapter run could not open, from Node's
/// `ENOENT: ..., '<path>'` message.
fn missing_file(stderr: &str, root: &Path) -> Option<String> {
    let line = stderr.lines().find(|l| l.contains("ENOENT"))?;
    let quoted = line.rsplit('\'').nth(1)?;
    let path = Path::new(quoted);
    let relative = path.strip_prefix(root).unwrap_or(path);
    Some(relative.to_string_lossy().into_owned())
}
/// Where a request arrived. Every logged transaction records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Cli,
    Mcp,
}
impl Channel {
    fn name(self) -> &'static str {
        match self {
            Channel::Cli => "cli",
            Channel::Mcp => "mcp",
        }
    }
}

/// A failed `verify`: the report it found, listing each problem.
#[derive(Debug)]
pub struct VerificationFailed(pub Value);
impl std::fmt::Display for VerificationFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let problems: Vec<&str> = self.0["problems"]
            .as_array()
            .map(|ps| ps.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let plural = if problems.len() == 1 { "" } else { "s" };
        write!(f, "Verification found {} problem{plural}", problems.len())?;
        for problem in problems {
            write!(f, "\n  {problem}")?;
        }
        Ok(())
    }
}
impl std::error::Error for VerificationFailed {}

pub struct Shop {
    root: PathBuf,
    channel: Channel,
    /// The signer named on the command line, if any.
    signer: Option<String>,
}
/// One operation's result: the JSON every client reads, after `--fields` and
/// `--status`, and the view a person reads when one was asked for.
pub struct Output {
    pub json: Value,
    pub text: Option<String>,
}
impl Shop {
    pub fn open(root: &Path, channel: Channel) -> Result<Self> {
        Ok(Self {
            root: root.to_path_buf(),
            channel,
            signer: None,
        })
    }
    /// Refuse before touching the project when it has no directory
    /// (`project-not-found`) or no botty.json (`no-catalog`), so a mistyped
    /// path leaves no `.botty-shop/` behind. `init` creates both, and `schema`
    /// needs only the directory.
    pub fn require_project(&self, action: &Action) -> Result<()> {
        if matches!(action, Action::Init {}) {
            return Ok(());
        }
        let root = self.root.display().to_string();
        refuse_unless!(
            self.root.is_dir(),
            "project-not-found",
            json!({"project": root}),
            "No project directory at {root}; point the shop at an existing project, or run init to create one"
        );
        refuse_unless!(
            matches!(action, Action::Schema {}) || self.root.join("botty.json").is_file(),
            "no-catalog",
            json!({"project": root}),
            "{root} has no botty.json; run init to start a project there, or point the shop at an existing project"
        );
        Ok(())
    }
    /// Sign writes as `signer`. A command that records an author or observer
    /// must name this signer there.
    pub fn signed_by(mut self, signer: Option<String>) -> Self {
        self.signer = signer;
        self
    }
    /// The key a write signs with: the record's author or observer, else the
    /// signer named on the command line, else `BOTTY_SHOP_SIGNER`. The key
    /// must live outside the project.
    fn key(&self, root: &Path, action: &Action) -> Result<signing::Key> {
        let authored = authored(action);
        let name = match (authored, self.signer.clone()) {
            (Some(author), Some(signer)) if author != signer => {
                return Err(refusal(
                    "signer-mismatch",
                    format!("{signer} cannot sign a record by {author}; records name their signer"),
                    json!({"signer": signer, "author": author}),
                ));
            }
            (Some(name), _) | (None, Some(name)) => name,
            (None, None) => std::env::var("BOTTY_SHOP_SIGNER")
                .ok()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    refusal(
                        "unsigned-write",
                        format!(
                            "{} writes to the ledger; name a signing key with --signer or BOTTY_SHOP_SIGNER",
                            action.name()
                        ),
                        json!({"action": action.name()}),
                    )
                })?,
        };
        let dir = signing::keys_dir()?;
        if let Ok(keys) = dir.canonicalize() {
            refuse_unless!(
                !keys.starts_with(root),
                "keys-inside-project",
                json!({"keys": keys}),
                "Signing keys must live outside the project, not in {}",
                keys.display()
            );
        }
        signing::load(&dir, &name)
    }
}

/// The author or observer a command records, which must be its signer.
fn authored(action: &Action) -> Option<String> {
    let value = serde_json::to_value(action).ok()?;
    let fields = value.as_object()?.values().next()?;
    ["author", "observer"]
        .iter()
        .find_map(|k| fields.get(*k)?.as_str().map(str::to_owned))
}

impl Shop {
    pub fn run(&self, action: Action) -> Result<Value> {
        Ok(self.serve(action, &view::Pick::default(), false)?.json)
    }
    /// Run one operation, keep the fields and rows `pick` selects, and render
    /// the human view if `human`.
    pub fn serve(&self, action: Action, pick: &view::Pick, human: bool) -> Result<Output> {
        let prepared = self.prepare(&action);
        self.serve_prepared(action, prepared, pick, human)
    }
    /// Compose and measure GLBs for `propose` and `inspect-fit` before the
    /// write lock, so writers wait only for the ledger. Anything that fails
    /// here runs again under the lock, which reports it.
    pub fn prepare(&self, action: &Action) -> Prepared {
        let wanted = match action {
            Action::Propose(_) => true,
            Action::InspectFit { reuse, .. } => reuse.is_none(),
            _ => false,
        };
        if !wanted {
            return Prepared::default();
        }
        let attempt = || -> Result<Prepared> {
            self.require_project(action)?;
            let root = self.root.canonicalize()?;
            let session = Session {
                db: Ledger::open(&root.join(".botty-shop"), None)?,
                root,
                catalog: OnceCell::new(),
                shown_cache: Default::default(),
                adapter: Prepared::default(),
            };
            match session.canonicalize(serde_json::from_value(serde_json::to_value(action)?)?)? {
                Action::Propose(s) => {
                    session.assemble(s, false)?;
                }
                Action::InspectFit { candidate, .. } => {
                    session.measure(&candidate)?;
                }
                _ => {}
            }
            let catalog = session.catalog_file().map(|b| digest(b));
            let mut adapter = session.adapter;
            adapter.catalog = catalog;
            Ok(adapter)
        };
        attempt().unwrap_or_default()
    }
    /// Run one operation under the write lock, reusing what `prepare` composed
    /// and measured. A catalog edit since then is refused, since the
    /// prepared GLBs were built from the catalog as it was.
    pub fn serve_prepared(
        &self,
        action: Action,
        prepared: Prepared,
        pick: &view::Pick,
        human: bool,
    ) -> Result<Output> {
        self.require_project(&action)?;
        if matches!(action, Action::Init {}) {
            std::fs::create_dir_all(&self.root)?;
        }
        let root = self.root.canonicalize()?;
        let write = action.writes();
        let command = action.name();
        let writer = if write {
            Some(ledger::Writer {
                action: command.clone(),
                channel: self.channel.name(),
                key: self.key(&root, &action)?,
            })
        } else {
            None
        };
        let db = Ledger::open(&root.join(".botty-shop"), writer)?;
        let session = Session {
            root,
            db,
            catalog: OnceCell::new(),
            shown_cache: Default::default(),
            adapter: prepared,
        };
        if let Some(composed) = &session.adapter.catalog {
            let now = session.catalog_file().map(|b| digest(b));
            refuse_unless!(
                now.as_ref() == Some(composed),
                "catalog-changed",
                json!({"composed_with": composed, "catalog": now}),
                "botty.json changed while {} was building its GLB; run it again",
                command
            );
        }
        // Refuse an untrusted signer before doing any work. A new project's
        // first signer is pinned by `init` or `trust`, and admitted when the
        // transaction commits. The file is read fresh here: the catalog a
        // request runs under is the one it first reads after any edit.
        let pinned = session
            .catalog_before(session.db.tip()?.0 + 1)?
            .is_some_and(|c| {
                c.get("signers")
                    .is_some_and(|s| s.as_object().is_some_and(|s| !s.is_empty()))
            });
        if write
            && pinned
            && let Ok(bytes) = fs::read(session.root.join("botty.json"))
        {
            session.authorize(Some(&bytes))?;
        }
        let publish = matches!(action, Action::Publish(_));
        let attest = matches!(action, Action::Attest { .. });
        let value = session.execute(action)?;
        let receipt = publish.then(|| value.clone());
        let attested = attest.then(|| value.clone());
        let json = view::select(&command, value, pick)?;
        let text = human.then(|| view::render(&command, &json, pick, &|id| session.display(id)));
        session.commit()?;
        // The GLB export is a recoverable projection of a committed edition.
        if let Some(receipt) = receipt {
            session.export(&receipt)?;
        }
        if let Some(receipt) = attested {
            session.export_attestation(&receipt)?;
        }
        Ok(Output { json, text })
    }
}
struct Session {
    root: PathBuf,
    db: Ledger,
    /// botty.json as this request first read it.
    catalog: OnceCell<Option<Vec<u8>>>,
    /// Display handles found so far.
    shown_cache: handles::ShownCell,
    /// Geometry adapter results, computed before the write lock or earlier
    /// in this request.
    adapter: Prepared,
}
/// Geometry adapter results computed before the write lock, keyed by the
/// request each answers, and the digest of the catalog they were built from.
#[derive(Default)]
pub struct Prepared {
    catalog: Option<String>,
    outputs: RefCell<Map<(Value, Option<Vec<u8>>)>>,
}
impl Session {
    /// Store the catalog this request ran under, once per version, and
    /// commit, logging the catalog's digest on the transaction.
    fn commit(&self) -> Result<()> {
        let mut catalog = None;
        let mut changed = false;
        if self.db.writing()
            && let Some(bytes) = self.catalog_file()
        {
            let sha = digest(bytes);
            self.db.insert("catalogs", &sha, bytes)?;
            let (tip, _) = self.db.tip()?;
            changed = tip > 0 && self.db.catalog_at(tip)?.as_deref() != Some(sha.as_str());
            catalog = Some(sha);
        }
        if self.db.has_pending() || changed {
            self.authorize(self.catalog_file().map(Vec::as_slice))?;
        }
        self.db.commit_logging(catalog.as_deref(), changed)
    }
    /// Admit this transaction's signer under the signers in force before it,
    /// given the catalog it records.
    fn authorize(&self, next: Option<&[u8]>) -> Result<()> {
        let Some(key) = self.db.key() else {
            return Ok(());
        };
        let prior = self.catalog_before(self.db.tip()?.0 + 1)?;
        let next = next.map(serde_json::from_slice::<Value>).transpose()?;
        signing::admit(
            prior.as_ref(),
            next.as_ref(),
            self.db.action().unwrap_or_default(),
            &key.name,
            &key.public_key(),
        )?;
        Ok(())
    }
    /// The catalog in force before transaction `seq`.
    fn catalog_before(&self, seq: i64) -> Result<Option<Value>> {
        let Some(sha) = self.db.catalog_at(seq - 1)? else {
            return Ok(None);
        };
        let bytes = self
            .db
            .current("catalogs", &sha)?
            .with_context(|| format!("Missing logged catalog {sha}"))?;
        Ok(Some(serde_json::from_slice(&bytes)?))
    }
    fn catalog_file(&self) -> Option<&Vec<u8>> {
        self.catalog
            .get_or_init(|| fs::read(self.root.join("botty.json")).ok())
            .as_ref()
    }
    /// The stored GLB with digest `sha`, which `record` pins.
    fn object(&self, sha: &str, record: &str) -> Result<Vec<u8>> {
        let relative = format!(".botty-shop/objects/{sha}");
        match fs::read(self.root.join(&relative)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(refusal(
                "missing-object",
                format!(
                    "The stored GLB {sha} that {record} pins is missing from .botty-shop/objects; \
                     run the `propose` that composed it again, which recomposes the identical GLB, \
                     or restore .botty-shop/objects from a complete copy"
                ),
                json!({"sha256": sha, "record": record, "path": relative}),
            )),
            read => read.with_context(|| relative.clone()),
        }
    }
    fn export(&self, receipt: &Value) -> Result<()> {
        let sha = receipt["sha256"].as_str().context("Missing digest")?;
        let record = match (receipt["edition"].as_str(), receipt["candidate"].as_str()) {
            (Some(edition), _) => format!("edition {edition}"),
            (None, Some(candidate)) => format!("candidate {}", self.display(candidate)),
            _ => "the release".into(),
        };
        let bytes = self.object(sha, &record)?;
        ensure!(digest(&bytes) == sha, "Export digest mismatch");
        immutable(
            &self
                .root
                .join(receipt["glb"].as_str().context("Missing export path")?),
            &bytes,
        )
    }
    fn store(&self) -> PathBuf {
        self.root.join(".botty-shop")
    }
    fn local(&self, file: &str) -> Result<PathBuf> {
        let path = self.root.join(file).canonicalize()?;
        refuse_unless!(
            path.starts_with(&self.root),
            "path-outside-project",
            json!({"path": file}),
            "Path outside project: {file}"
        );
        Ok(path)
    }
    /// A relative path to a file that may not exist yet, refused before
    /// anything is created unless it stays inside the project: no root, no
    /// `..`, and the nearest existing directory above it, symlinks resolved,
    /// under the project root.
    fn inside(&self, file: &str) -> Result<PathBuf> {
        let refused = || {
            refusal(
                "path-outside-project",
                format!("Path outside project: {file}"),
                json!({"path": file}),
            )
        };
        let relative = Path::new(file);
        if file.is_empty()
            || !relative.components().all(|c| {
                matches!(
                    c,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )
            })
        {
            return Err(refused());
        }
        let path = self.root.join(relative);
        let mut existing = path.parent();
        while let Some(dir) = existing {
            if dir.exists() {
                break;
            }
            existing = dir.parent();
        }
        match existing.map(Path::canonicalize) {
            Some(Ok(dir)) if dir.starts_with(&self.root) => Ok(path),
            _ => Err(refused()),
        }
    }
    /// Run the composer, or reuse its answer to the same request.
    fn worker(&self, request: Value, dest: Option<&Path>) -> Result<Value> {
        let key = format!(
            "{}{}",
            dest.is_some(),
            String::from_utf8(encoded(&request)?)?
        );
        self.worker_as(key, request, dest)
    }
    /// `worker`, remembering the answer under `key`.
    fn worker_as(&self, key: String, request: Value, dest: Option<&Path>) -> Result<Value> {
        if let Some((value, bytes)) = self.adapter.outputs.borrow().get(&key) {
            if let (Some(path), Some(bytes)) = (dest, bytes) {
                fs::write(path, bytes)?;
            }
            return Ok(value.clone());
        }
        refuse_lfs_pointers(&self.root, &request)?;
        let value = self.compose_in(&self.root, COMPOSER, request, dest)?;
        let bytes = dest.map(fs::read).transpose()?;
        self.adapter
            .outputs
            .borrow_mut()
            .insert(key, (value.clone(), bytes));
        Ok(value)
    }
    /// Run a composer bundle on a request from inside `dir`, which every
    /// source path in the request is relative to.
    fn compose_in(
        &self,
        dir: &Path,
        bundle: &[u8],
        request: Value,
        dest: Option<&Path>,
    ) -> Result<Value> {
        let worker = tempfile::Builder::new().suffix(".mjs").tempfile()?;
        worker.as_file().write_all(bundle)?;
        let mut cmd = node::command()?;
        cmd.arg(worker.path());
        if let Some(p) = dest {
            cmd.arg(p);
        }
        let mut child = cmd
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Start Node geometry adapter")?;
        serde_json::to_writer(child.stdin.take().unwrap(), &request)?;
        let output = child.wait_with_output()?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success()
            && let Some(file) = missing_file(&stderr, dir)
        {
            return Err(PreflightReport::from(PreflightError::MissingSource { file }).into());
        }
        ensure!(output.status.success(), "{}", stderr.trim());
        Ok(serde_json::from_slice(&output.stdout)?)
    }
    /// Read and validate the project catalog: the file as this request first
    /// read it, or the version in force at the read horizon. Every command
    /// uses this one loader.
    fn catalog(&self) -> Result<Catalog> {
        let bytes = match self.db.horizon() {
            Some(seq) => {
                let sha = self
                    .db
                    .catalog_at(seq)?
                    .with_context(|| format!("No catalog was recorded by tx:{seq}"))?;
                self.db.require("catalogs", &sha)?
            }
            None => self.catalog_file().cloned().with_context(|| {
                format!("Missing catalog {}", self.root.join("botty.json").display())
            })?,
        };
        let value: Value = serde_json::from_slice(&bytes)?;
        let mut catalog: Catalog = serde_json::from_value(value).map_err(|e| {
            PreflightReport::from(PreflightError::InvalidCatalog {
                detail: e.to_string(),
            })
        })?;
        if !catalog.policy.roles.is_empty() {
            return Err(PreflightReport::from(PreflightError::InvalidCatalog {
                detail: "policy.roles: roles belong to signers; pin each with `botty-shop trust NAME --role ROLE`".into(),
            })
            .into());
        }
        catalog.policy.roles = catalog
            .signers
            .iter()
            .filter(|(_, s)| !s.roles.is_empty())
            .map(|(name, s)| (name.clone(), s.roles.clone()))
            .collect();
        if !matches!(catalog.schema_version, 1 | 2) {
            return Err(PreflightReport::from(PreflightError::UnsupportedSchema {
                version: catalog.schema_version,
            })
            .into());
        }
        Ok(catalog)
    }
    fn assemble(&self, s: Selection, keep: bool) -> Result<Value> {
        let catalog = self.catalog()?;
        let mut found = Vec::new();
        if catalog.slots.is_empty() {
            found.push(PreflightError::NoMounts);
        }
        for (role, kind) in &catalog.slots {
            for value in [role, &kind.0] {
                if !slug_ok(value) {
                    found.push(PreflightError::InvalidIdentifier {
                        path: format!("slots.{role}"),
                        value: value.clone(),
                    });
                }
            }
        }
        if catalog.schema_version != 2 {
            if !catalog.assemblies.is_empty() {
                found.push(PreflightError::SchemaFeature {
                    feature: "Nested assemblies",
                });
            }
            if !catalog.rules.is_empty() {
                found.push(PreflightError::SchemaFeature {
                    feature: "Option rules",
                });
            }
        }
        let mut selected = catalog.base.clone();
        match catalog.trims.get(&s.trim) {
            Some(trim) => selected.extend(trim.select.clone()),
            None => found.push(PreflightError::UnknownTrim {
                trim: s.trim.clone(),
            }),
        }
        let mut fill = Fill::default();
        for pair in &s.set {
            match pair.split_once('=') {
                Some((role, id)) => {
                    selected.insert(role.into(), id.into());
                    fill.pinned.insert(role.into());
                }
                None => found.push(PreflightError::MalformedArgument {
                    path: format!("--set {pair}"),
                    expected: "ROLE=PART_REVISION",
                }),
            }
        }
        for id in &s.set_all {
            let kind = match (catalog.parts.get(id), catalog.assemblies.get(id)) {
                (Some(part), _) => &part.kind,
                (None, Some(assembly)) => &assembly.kind,
                (None, None) => {
                    found.push(PreflightError::UnknownPart {
                        path: format!("--set-all {id}"),
                        part: id.clone(),
                    });
                    continue;
                }
            };
            if let Some(other) = fill.by_kind.insert(kind.0.clone(), id.clone()) {
                found.push(PreflightError::MalformedArgument {
                    path: format!("--set-all {other} --set-all {id}"),
                    expected: "one --set-all revision per kind",
                });
            }
        }
        let resolved = self.resolve_assembly(&catalog, &selected, &fill, keep, &mut found)?;
        for (kind, id) in &fill.by_kind {
            if !resolved.filled.contains(kind) {
                found.push(PreflightError::SetAllUnmatched {
                    part: id.clone(),
                    kind: kind.clone(),
                });
            }
        }
        let mut slots = resolved.leaves;
        for spec in &s.mount {
            let Some((role, coords)) = spec.split_once('=') else {
                found.push(PreflightError::MalformedArgument {
                    path: format!("--mount {spec}"),
                    expected: "ROLE=X,Y,Z",
                });
                continue;
            };
            let Some(slot) = slots.get_mut(role) else {
                found.push(PreflightError::UnknownMount { role: role.into() });
                continue;
            };
            let Ok(xyz) = coords
                .split(',')
                .map(str::parse)
                .collect::<std::result::Result<Vec<f64>, _>>()
            else {
                found.push(PreflightError::MalformedArgument {
                    path: format!("--mount {spec}"),
                    expected: "ROLE=X,Y,Z",
                });
                continue;
            };
            if xyz.len() != 3 || !xyz.iter().all(|n| n.is_finite()) {
                found.push(PreflightError::NonFinite {
                    path: role.into(),
                    detail: "Expected three finite chassis coordinates".into(),
                });
                continue;
            }
            slot["mount_m"] = json!(xyz);
        }
        let finish = match &s.finish {
            Some(name) => match catalog.finishes.get(name) {
                Some(f) => {
                    if name.contains('@') {
                        self.bind_definition("finish-revisions", name, f, keep, &mut found)?;
                    }
                    if !f.rgba.iter().all(|x| (0.0..=1.0).contains(x)) {
                        found.push(PreflightError::NonFinite {
                            path: format!("finishes.{name}"),
                            detail: "Finish RGBA channels must be in [0,1]".into(),
                        });
                    }
                    Some(f)
                }
                None => {
                    found.push(PreflightError::UnknownFinish {
                        finish: name.clone(),
                    });
                    None
                }
            },
            None => None,
        };
        if s.baseline.is_none() && !s.preserve.is_empty() {
            found.push(PreflightError::PreserveWithoutBaseline);
        }
        for (path, other) in fitmap::duplicate_placements(&slots) {
            found.push(PreflightError::DuplicatePlacement { path, other });
        }
        // The geometry adapter only runs on a selection that resolved cleanly.
        PreflightReport::check(std::mem::take(&mut found))?;
        let temp = tempfile::NamedTempFile::new()?;
        let file = self.worker(json!({"slots":slots,"finish":finish}), Some(temp.path()))?;
        let bytes = fs::read(temp.path())?;
        ensure!(
            file["sha256"] == digest(&bytes),
            "Adapter output digest differs"
        );
        for (file, sha) in file["dependencies"]
            .as_object()
            .context("Missing source list")?
        {
            if catalog.pins.get(file).map(String::as_str) != sha.as_str() {
                found.push(PreflightError::StalePin { file: file.clone() });
            }
        }
        // A candidate commits all its part bindings together. Released and unreleased
        // candidates use the same revision namespace and proposals hold the writer lock.
        let bindings = file["part_bindings"]
            .as_object()
            .context("Missing part bindings")?;
        for (part, hash) in bindings {
            self.bind_definition(
                "part-interfaces",
                part,
                &catalog.parts[part].interface_m,
                keep,
                &mut found,
            )?;
            let fingerprint = hash.as_str().context("Missing fingerprint")?.as_bytes();
            match self.db.get("parts", part)? {
                Some(prior) if prior != fingerprint => {
                    found.push(PreflightError::SourceRebind { part: part.clone() });
                }
                None if keep => self.db.insert("parts", part, fingerprint)?,
                _ => {}
            }
        }
        if let Some(ref prior) = s.baseline {
            let baseline = self.candidate(prior)?;
            for role in &s.preserve {
                if !slots.contains_key(role) || baseline["slots"][role]["id"] != slots[role]["id"] {
                    found.push(PreflightError::PreservedChanged {
                        role: role.clone(),
                        aspect: "revision".into(),
                    });
                    continue;
                }
                for key in [format!("part:{role}"), format!("mount:{role}")] {
                    if baseline["file"]["signatures"][&key] != file["signatures"][&key] {
                        found.push(PreflightError::PreservedChanged {
                            role: role.clone(),
                            aspect: format!("at {key}"),
                        });
                    }
                }
            }
        }
        let mut bom = json!({"schema_version":1,"frame":{"from":"part-local","to":"chassis","length":"metre","up":"+Y","forward":"-Z","left":"-X"},"trim":s.trim,"work_order":{"intent":s.intent,"baseline":s.baseline,"preserve":s.preserve},"slots":slots,"finish":finish,"file":file});
        if catalog.schema_version == 2 {
            bom["schema_version"] = json!(2);
            bom["assemblies"] = json!(resolved.assemblies);
            bom["rules"] = json!(resolved.used_rules);
        }
        ensure!(
            s.alternative.is_none() || s.request.is_some(),
            "--alternative needs --request"
        );
        if let Some(name) = &s.request {
            match self.db.get("requests", name)? {
                None => found.push(PreflightError::UnknownRequest {
                    request: name.clone(),
                }),
                Some(bytes) => {
                    let request: Value = serde_json::from_slice(&bytes)?;
                    if s.baseline.is_none() || request["baseline"] != bom["work_order"]["baseline"]
                    {
                        found.push(PreflightError::RequestBaseline {
                            request: name.clone(),
                        });
                    }
                    if let Some(alternative) = &s.alternative
                        && !request["alternatives"]
                            .as_array()
                            .is_some_and(|xs| xs.contains(&json!(alternative)))
                    {
                        found.push(PreflightError::UnknownAlternative {
                            request: name.clone(),
                            alternative: alternative.clone(),
                        });
                    }
                }
            }
            bom["work_order"]["request"] = json!(name);
            if let Some(alternative) = &s.alternative {
                bom["work_order"]["alternative"] = json!(alternative);
            }
        }
        PreflightReport::check(found)?;
        let serialized = encoded(&bom)?;
        let candidate = digest(&serialized);
        if keep {
            immutable(
                &self
                    .store()
                    .join("objects")
                    .join(file["sha256"].as_str().context("Missing hash")?),
                &bytes,
            )?;
            self.db.insert("candidates", &candidate, &serialized)?;
            if self.db.get("builds", &candidate)?.is_none() {
                self.db.insert(
                    "builds",
                    &candidate,
                    &encoded(&provenance::build_record(&candidate)?)?,
                )?;
            }
            if self.db.current("heads", &candidate)?.is_none() {
                self.append(&candidate, json!({"type":"proposal"}))?;
            }
        }
        let mut result = json!({"candidate":candidate,"stored":keep,"bom":bom});
        if let Some(baseline) = &s.baseline {
            let before = self.candidate(baseline)?;
            let mut changes = Vec::new();
            for role in before["slots"]
                .as_object()
                .into_iter()
                .chain(bom["slots"].as_object())
                .flat_map(|slots| slots.keys())
                .collect::<BTreeSet<_>>()
            {
                let (was, now) = (&before["slots"][role]["id"], &bom["slots"][role]["id"]);
                if was != now {
                    changes.push(json!({"role":role,"before":was,"after":now}));
                }
            }
            result["changes"] = json!(changes);
        }
        Ok(result)
    }
    fn candidate(&self, id: &str) -> Result<Value> {
        identifier(id)?;
        let bytes = self
            .db
            .require("candidates", id)
            .context("Unknown candidate")?;
        refuse_unless!(
            digest(&bytes) == id,
            "digest-mismatch",
            json!({"collection": "candidates", "key": id}),
            "Candidate record digest mismatch"
        );
        Ok(serde_json::from_slice(&bytes)?)
    }
    /// An edition's release record, checked against its receipt in
    /// `releases`.
    fn release(&self, edition: &str) -> Result<ReleaseRecord> {
        let bytes = self
            .db
            .get("editions", edition)?
            .with_context(|| format!("Unknown edition {edition}"))?;
        self.release_from(edition, &bytes)
    }
    fn release_from(&self, edition: &str, bytes: &[u8]) -> Result<ReleaseRecord> {
        let release: ReleaseRecord = records::parse("editions", edition, bytes)?;
        let id = release
            .receipt_id
            .as_deref()
            .context("Missing receipt ID")?;
        identifier(id)?;
        let receipt = release.receipt_bytes()?;
        refuse_unless!(
            release.edition == edition
                && digest(&receipt) == id
                && self.db.require("releases", id)? == receipt,
            "digest-mismatch",
            json!({"collection": "editions", "key": edition}),
            "Release record digest mismatch"
        );
        Ok(release)
    }
    fn events(&self, id: &str) -> Result<(Vec<String>, Map<Event>)> {
        let order = match self.db.current("heads", id)? {
            Some(bytes) => records::head(id, &bytes)?,
            None => String::new(),
        };
        let mut chain = Vec::new();
        let mut all = Map::new();
        let mut next = order;
        while !next.is_empty() {
            identifier(&next)?;
            let bytes = self
                .db
                .current("events", &next)?
                .with_context(|| format!("Missing events record {next}"))?;
            ensure!(
                digest(&bytes) == next && !all.contains_key(&next),
                "Invalid review chain"
            );
            let event: Event = records::parse("events", &next, &bytes)?;
            ensure!(
                event.candidate() == id,
                "Review belongs to a different candidate"
            );
            if let Some(attachment) = event.observation().and_then(|o| o.attachment.as_ref()) {
                let sha = &attachment.sha256;
                identifier(sha)?;
                // `verify` and `provenance` report an altered attachment as a
                // failed link instead of refusing to read the review.
                let stored = fs::read(self.store().join("attachments").join(sha));
                let bytes = match stored {
                    Err(_) if self.db.auditing() => Vec::new(),
                    other => other.context("Missing evidence attachment")?,
                };
                refuse_unless!(
                    self.db.auditing() || digest(&bytes) == *sha,
                    "digest-mismatch",
                    json!({"collection": "attachments", "key": sha}),
                    "Evidence attachment digest mismatch"
                );
            }
            chain.push(next.clone());
            let parent = event.parent().to_owned();
            all.insert(next, event);
            next = parent;
        }
        chain.reverse();
        // Heads only move forward, so as of a past transaction the head is the
        // newest event on the chain that had been written by then.
        if self.db.horizon().is_some() {
            let mut keep = 0;
            for (i, event) in chain.iter().enumerate() {
                if self.db.visible("events", event)? {
                    keep = i + 1;
                }
            }
            for later in chain.split_off(keep) {
                all.remove(&later);
            }
        }
        Ok((chain, all))
    }
    fn append(&self, id: &str, mut value: Value) -> Result<Value> {
        // The head is the newest event; the triggers refuse a head that does
        // not extend it.
        let parent = match self.db.current("heads", id)? {
            Some(bytes) => records::head(id, &bytes)?,
            None => String::new(),
        };
        value["parent"] = json!(parent);
        value["candidate"] = json!(id);
        value["recorded_unix_ms"] = json!(now_ms()?);
        let bytes = encoded(&value)?;
        let key = digest(&bytes);
        // The record must read back as its type with the same bytes.
        let event: Event = records::parse("events", &key, &bytes)?;
        ensure!(
            records::bytes(&event)? == bytes,
            "Event {key} does not round-trip"
        );
        self.db.insert("events", &key, &bytes)?;
        self.db.set_head(id, &key)?;
        Ok(json!({"id":key,"record":value}))
    }
    fn history(&self, id: &str) -> Result<History> {
        let bom = self.candidate(id)?;
        let (chain, events) = self.events(id)?;
        self.review(id, bom, chain, events)
    }
    /// A review summarized: the BOM, the chain in append order, its records,
    /// each standing decision's status and the decisions that block release.
    fn review(
        &self,
        id: &str,
        bom: Value,
        chain: Vec<String>,
        events: Map<Event>,
    ) -> Result<History> {
        let review = quality::ReviewChain::new(&events, &chain)?;
        let dead = review.dead(None);
        let mut current = Vec::new();
        let mut blockers = Vec::new();
        for (d, status) in review.rulings.iter().zip(review.standing(&dead)) {
            let Some(status) = status else { continue };
            current.push(records::Disposition {
                id: d.id.to_owned(),
                scope: events[d.id].scope().unwrap_or("").to_owned(),
                status: status.into(),
            });
            if status != botty_release::support::Status::Accept {
                blockers.push(d.id.to_owned());
            }
        }
        drop(review);
        Ok(History {
            candidate: id.to_owned(),
            bom,
            order: chain,
            records: events,
            current,
            blockers,
        })
    }
    fn scope(&self, id: &str, scope: &str) -> Result<()> {
        let bom = self.candidate(id)?;
        let role = scope.split('.').next().unwrap_or("");
        refuse_unless!(
            role == "car" || bom["slots"].get(role).is_some(),
            "unknown-scope",
            json!({"scope": scope}),
            "Unknown scope {scope}"
        );
        Ok(())
    }
    fn execute(&self, action: Action) -> Result<Value> {
        use Action::*;
        match &action {
            Why {
                at_release: true,
                as_of: Some(_),
                ..
            }
            | History {
                at_release: true,
                as_of: Some(_),
                ..
            } => refuse!(
                "conflicting-options",
                json!({"options": ["at_release", "as_of"]}),
                "Use --at-release or --as-of, not both"
            ),
            _ => {}
        }
        // Names and edition names resolve as of the horizon too, so a name
        // bound later is unknown there.
        if let Some(reference) = action.as_of() {
            let seq = self.horizon(reference, true)?;
            self.db.set_horizon(Some(seq));
        }
        match self.canonicalize(action)? {
            Init {} => self.init(),
            FitMap {
                replay,
                write_rules,
            } => {
                // The fit worker reads every pinned source file.
                let pinned: Vec<String> = self.catalog()?.pins.into_keys().collect();
                refuse_lfs_pointers(&self.root, &json!(pinned))?;
                self.fit_map(replay, write_rules)
            }
            Coverage { candidate, .. } => {
                self.coverage(&self.catalog()?.policy, &self.history(&candidate)?)
            }
            InspectFit {
                candidate,
                plan,
                reuse,
            } => self.inspect_fit(&candidate, &plan, reuse.as_deref()),
            Request {
                name,
                baseline,
                brief,
                alternatives,
            } => self.request(name, baseline, brief, alternatives),
            ResolveRequest {
                request,
                alternative,
                author,
                verdict,
                scope,
                candidate,
            } => self.resolve_request(&request, &alternative, &author, verdict, &scope, candidate),
            ShowRequest { request } => self.show_request(&request),
            RegisterLoad { event, directory } => self.register_load(&event, &directory),
            Loads { edition } => self.loads(&edition),
            OpenNcr {
                name,
                report,
                characteristic,
                reason,
            } => self.open_ncr(&name, &report, &characteristic, &reason),
            Reinspect {
                ncr,
                report,
                instruction,
            } => self.repair(&ncr, &report, &instruction),
            Holds { candidate, .. } => Ok(json!(self.holds(&candidate)?)),
            FirstArticle { article } => self.first_article(article),
            Substitutes { candidate, role } => self.substitutes(&candidate, &role),
            Supersede {
                previous,
                successor,
                reason,
            } => self.successor(&previous, &successor, &reason),
            Successor { revision } => self.record("successors", &revision),
            Schedule { order } => self.schedule(order),
            Orders {
                trim,
                pack,
                platform,
                build,
            } => Ok(json!(self.active_orders(&trim, &pack, &platform, build)?)),
            Service {
                instance,
                event,
                load,
                reason,
                previous,
            } => self.service(&instance, &event, &load, previous.as_deref(), &reason),
            QueuePackage {
                name,
                candidate,
                pack,
                platform,
                build,
            } => self.queue_job(&name, &candidate, &pack, &platform, build),
            PackageQueue { order } => Ok(json!(self.package_queue(order.as_deref())?)),
            GarageHistory { instance } => {
                let mut rows = self.service_history(&instance)?;
                for row in &mut rows {
                    row["bytes_of"] = json!(self.bytes_of(&row["installed_sha256"])?);
                }
                Ok(json!(rows))
            }
            Impact { part, .. } => self.impact(&part),
            Handoff { scope } => self.handoff(&scope),
            TraceForward { observation } => self.trace_forward(&observation),
            TraceBack { instance, .. } => self.trace_back(&instance),
            Schema {} => Ok(json!({"catalog":schema_for!(Catalog),"actions":schema_for!(Action)})),
            Inspect { file } => {
                self.local(&file)?;
                self.worker(json!({"inspect":file}), None)
            }
            Check(s) => self.assemble(s, false),
            Propose(s) => {
                let name = s.name.clone();
                let mut result = self.assemble(s, true)?;
                let id = result["candidate"].as_str().unwrap_or("").to_owned();
                self.bind_name(name.as_deref(), &id)?;
                result["names"] = json!(self.names_of(&id)?);
                Ok(result)
            }
            Stage { candidate, to } => self.stage(&candidate, to.as_deref()),
            Compare { before, after } => self.compare(&before, &after),
            History {
                candidate,
                at_release,
                ..
            } => self.reopen(&candidate, at_release),
            Why {
                candidate,
                requirement,
                at_release,
                ..
            } => self.why(&candidate, &requirement, at_release),
            Trace {
                candidate,
                requirement,
            } => self.trace(&candidate, &requirement),
            Evidence(observation) => self.observe(observation),
            Decide(decision) => self.decide(decision),
            Withdraw {
                record,
                author,
                reason,
            } => self.withdraw(&record, &author, &reason),
            Concession(grant) => self.concession(grant),
            Publish(release) => self.publish(release),
            WhereUsed { part, .. } => self.where_used(&part),
            Verify {
                edition,
                trust,
                head,
                rebuild,
                composer,
                attestation,
            } => self.verify(
                edition.as_deref(),
                trust.as_deref(),
                head.as_deref(),
                rebuild,
                composer.as_deref(),
                attestation.as_deref(),
            ),
            Attest { edition } => self.attest(&edition),
            Provenance { target, trust } => self.provenance(&target, trust.as_deref()),
            Trust { names, key, role } => self.trust(&names, key.as_deref(), &role),
            Untrust { name } => self.untrust(&name),
            Log { since } => self.log(since.as_deref()),
            List {
                kind,
                candidate,
                edition,
                part,
                scope,
                trim,
            } => self.list(
                kind,
                &listing::Filter {
                    candidate,
                    edition,
                    part,
                    scope,
                    trim,
                },
            ),
            Show { handle } => self.show(&handle),
            Policy(edit) => self.policy(edit),
            AddPart(spec) => self.add_part(spec),
        }
    }
    fn init(&self) -> Result<Value> {
        for (name, bytes) in [
            (
                "parts/street-v1.glb",
                include_bytes!("../kit/parts/street-v1.glb").as_slice(),
            ),
            (
                "parts/rally-v1.glb",
                include_bytes!("../kit/parts/rally-v1.glb").as_slice(),
            ),
            (
                "parts/rally-v2.glb",
                include_bytes!("../kit/parts/rally-v2.glb").as_slice(),
            ),
            (
                "ASSET-LICENSE.txt",
                include_bytes!("../kit/ASSET-LICENSE.txt").as_slice(),
            ),
        ] {
            immutable(&self.root.join(name), bytes)?;
        }
        // The starter catalog pins the key that ran `init` as the project's
        // first signer and release manager.
        let key = self.db.key().context("init writes the catalog")?;
        let mut catalog: Value = serde_json::from_slice(include_bytes!("../kit/botty.json"))?;
        catalog["signers"] = json!({&key.name: signing::Signer {
            public_key: key.public_key(),
            roles: [signing::RELEASE_MANAGER.to_owned()].into(),
        }});
        let mut text = serde_json::to_string_pretty(&catalog)?;
        text.push('\n');
        immutable(&self.root.join("botty.json"), text.as_bytes())?;
        Ok(json!({"catalog":"botty.json","trims":["street","rally"],"signer":key.name}))
    }
    /// Materialize a GLB: an edition's released export after checking its
    /// frozen record, or a candidate's inspection copy. `to` adds an
    /// immutable copy inside the project.
    fn stage(&self, handle: &str, to: Option<&str>) -> Result<Value> {
        let output = to.map(|to| self.inside(to)).transpose()?;
        let mut result = if let Some(bytes) = self.db.get("editions", handle)? {
            let release = self.release_from(handle, &bytes)?;
            let result = json!({"edition":handle,"candidate":release.candidate,"glb":release.glb,"sha256":release.sha256});
            self.export(&result)?;
            result
        } else {
            let bom = self.candidate(handle)?;
            let sha = bom["file"]["sha256"]
                .as_str()
                .context("Missing output digest")?;
            let relative = format!(".botty-shop/inspection/{handle}.glb");
            let result = json!({"candidate":handle,"glb":relative,"sha256":sha});
            self.export(&result)?;
            result
        };
        if let (Some(to), Some(path)) = (to, output) {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let glb = result["glb"].as_str().context("Missing export path")?;
            immutable(&path, &fs::read(self.root.join(glb))?)?;
            result["output"] = json!(to);
        }
        Ok(result)
    }
    /// Report changed fitted parts and whether each observation's declared inputs still match.
    fn compare(&self, before: &str, after: &str) -> Result<Value> {
        let old = self.history(before)?;
        let new = self.candidate(after)?;
        let previous = &old.bom["file"]["signatures"];
        let current = &new["file"]["signatures"];
        let keys: BTreeSet<_> = previous
            .as_object()
            .context("Missing signatures")?
            .keys()
            .chain(current.as_object().context("Missing signatures")?.keys())
            .collect();
        let changed: Vec<_> = keys
            .into_iter()
            .filter(|k| previous[*k] != current[*k])
            .collect();
        let old_slots = old.bom["slots"]
            .as_object()
            .context("Missing prior occurrences")?;
        let new_slots = new["slots"]
            .as_object()
            .context("Missing next occurrences")?;
        let roles: BTreeSet<_> = old_slots.keys().chain(new_slots.keys()).collect();
        let selection_changes: Vec<_> = roles
            .into_iter()
            .filter_map(|role| {
                let before = &old.bom["slots"][role]["id"];
                let after = &new["slots"][role]["id"];
                (before != after).then(|| json!({"role":role,"before":before,"after":after}))
            })
            .collect();
        let mut observations = Vec::new();
        let (order, events) = self.events(before)?;
        let dead = quality::withdrawn(&events, &order);
        for id in order {
            let Some(r) = events[&id].observation() else {
                continue;
            };
            let stale = dead.contains(&id);
            let deps = &r.depends_on;
            let matches = deps
                .iter()
                .all(|k| previous[k] == current[k] && !current[k].is_null());
            observations.push(json!({"id":id,"handle":self.display(&id),"scope":r.scope,"asset_inputs_match":matches,"depends_on":deps,"method":r.method,"engine":r.engine,"camera":r.camera,"lighting":r.lighting,"withdrawn":stale}));
        }
        Ok(
            json!({"before":before,"after":after,"changed":changed,"selections":selection_changes,"observations":observations}),
        )
    }
    /// Show a candidate's history, or an edition's history with its frozen
    /// release record. `at_release` cuts an edition's chain to the review its
    /// release record froze.
    fn reopen(&self, handle: &str, at_release: bool) -> Result<Value> {
        let Some(bytes) = self.db.get("editions", handle)? else {
            refuse_unless!(
                !at_release,
                "not-released",
                json!({"handle": handle}),
                "--at-release needs an edition; {} is not published",
                self.display(handle)
            );
            let h = self.history(handle)?;
            let chain = self.chain_rows(&h)?;
            let mut shown = h.json();
            shown["chain"] = chain;
            return Ok(shown);
        };
        let frozen = self.release_from(handle, &bytes)?;
        let h = if at_release {
            self.frozen_review(&frozen)?.1
        } else {
            self.history(&frozen.candidate)?
        };
        ensure!(
            h.order.starts_with(&frozen.review_order),
            "Review chain diverges from its released baseline"
        );
        let chain = self.chain_rows(&h)?;
        let mut shown = h.json();
        shown["chain"] = chain;
        shown["at_release"] = frozen.json();
        Ok(shown)
    }
    /// One row per event of a history: its position, handle, type, scope,
    /// verdict, author, label and state. An observation is live or
    /// withdrawn; a decision shows its status while it stands, else
    /// superseded or withdrawn.
    fn chain_rows(&self, h: &History) -> Result<Value> {
        let events = &h.records;
        let chain = &h.order;
        let dead = quality::withdrawn(events, chain);
        let status: Map<Value> = h
            .current
            .iter()
            .map(|d| (d.id.clone(), json!(d.status)))
            .collect();
        let owner = h.candidate.as_str();
        let shown = self
            .display_candidate(owner)
            .unwrap_or_else(|| owner.to_owned());
        let handle = |n: usize, id: &str| match events[id].label() {
            Some(label) => format!("{shown}/{label}"),
            None => format!("{shown}/{n}"),
        };
        let position = |id: &str| chain.iter().position(|k| k == id).map(|i| i + 1);
        let mut rows = Vec::new();
        for (i, id) in chain.iter().enumerate() {
            let e = &events[id];
            let kind = e.kind();
            let state = match kind {
                "observation" if dead.contains(id) => json!("withdrawn"),
                "observation" => json!("live"),
                "ruling" if dead.contains(id) => json!("withdrawn"),
                "ruling" => status.get(id).cloned().unwrap_or(json!("superseded")),
                _ => Value::Null,
            };
            let refers = e.retracts().and_then(|r| position(r).map(|n| handle(n, r)));
            let scope = match e {
                Event::Withdrawal(w) => events.get(&w.withdraws).and_then(Event::scope),
                _ => e.scope(),
            };
            let parent = position(e.parent()).map(|n| handle(n, e.parent()));
            rows.push(
                json!({"n":i + 1,"id":id,"handle":handle(i + 1, id),"type":kind,"scope":scope,
                "verdict":e.ruling().map(|r| r.verdict),"by":e.by(),
                "label":e.label(),"state":state,"refers":refers,"parent":parent}),
            );
        }
        Ok(json!(rows))
    }
    /// A candidate as its short digest and names, for messages.
    fn described(&self, id: &str) -> String {
        let short: String = id.chars().take(7).collect();
        match self.names_of(id) {
            Ok(names) if !names.is_empty() => format!("{short} ({})", names.join(", ")),
            _ => short,
        }
    }
    /// A new event's handle and chain position, added to `append`'s result.
    fn with_handle(&self, mut result: Value) -> Result<Value> {
        let id = result["id"]
            .as_str()
            .context("Missing record id")?
            .to_owned();
        if let Some((handle, n)) = self.display_event(&id) {
            result["handle"] = json!(handle);
            result["n"] = json!(n);
        }
        Ok(result)
    }
    /// A label for a new event: a name unique within the candidate's chain.
    fn event_label(&self, candidate: &str, label: Option<String>) -> Result<Option<String>> {
        let Some(label) = label else { return Ok(None) };
        refuse_unless!(
            label != "current",
            "invalid-name",
            json!({"label": label}),
            "The label current is reserved: --supersedes current names the standing decision"
        );
        refuse_unless!(
            handles::distinct(&label),
            "invalid-name",
            json!({"label": label}),
            "Invalid label {label:?}: use letters, digits, - and _, with at least one character outside 0-9a-f"
        );
        let (chain, events) = self.events(candidate)?;
        refuse_unless!(
            !chain
                .iter()
                .any(|id| events[id].label() == Some(label.as_str())),
            "name-taken",
            json!({"label": label}),
            "{} already has a record labeled {label}",
            self.display(candidate)
        );
        Ok(Some(label))
    }
    fn observe(&self, o: Observation) -> Result<Value> {
        let Observation {
            candidate,
            scope,
            observer,
            label,
            mut depends_on,
            note,
            attachment,
            method,
            engine,
            camera,
            lighting,
            context,
        } = o;
        self.scope(&candidate, &scope)?;
        if depends_on.is_empty() {
            depends_on.push("export".into());
        }
        let bom = self.candidate(&candidate)?;
        for input in &depends_on {
            refuse_unless!(
                bom["file"]["signatures"].get(input).is_some(),
                "unknown-input",
                json!({"input": input}),
                "Unknown check input {input}"
            );
        }
        let attachment = attachment
            .map(|file| -> Result<Value> {
                let bytes = fs::read(self.local(&file)?)?;
                let sha = digest(&bytes);
                immutable(&self.store().join("attachments").join(&sha), &bytes)?;
                Ok(json!({"file":file,"sha256":sha}))
            })
            .transpose()?;
        let label = self.event_label(&candidate, label)?;
        let mut record = json!({"type":"observation","scope":scope,"observer":observer,"depends_on":depends_on,"method":method,"engine":engine,"camera":camera,"lighting":lighting,"note":note,"attachment":attachment});
        if let Some(label) = label {
            record["label"] = json!(label);
        }
        for (key, value) in self
            .context(&candidate, &scope, &context)?
            .as_object()
            .unwrap()
        {
            if !value.is_null() {
                record[key] = value.clone();
            }
        }
        let result = self.append(&candidate, record)?;
        self.with_handle(result)
    }
    fn decide(&self, d: Decision) -> Result<Value> {
        self.scope(&d.candidate, &d.scope)?;
        let h = self.history(&d.candidate)?;
        if matches!(d.verdict, Verdict::Accept) {
            let gaps =
                self.acceptance_gaps(&self.catalog()?.policy, &d.scope, &d.author, &d.support, &h)?;
            refuse_unless!(
                gaps.is_empty(),
                "acceptance-lacks-evidence",
                json!({"scope": d.scope, "author": d.author, "gaps": gaps}),
                "Acceptance lacks applicable evidence or authority for {}\n  {}",
                d.scope,
                gaps.join("\n  ")
            );
        }
        let (order, events) = self.events(&d.candidate)?;
        let dead = quality::withdrawn(&events, &order);
        for id in &d.support {
            refuse_unless!(
                h.records
                    .get(id)
                    .and_then(Event::observation)
                    .is_some_and(|o| o.scope == d.scope),
                "invalid-support",
                json!({"support": id, "scope": d.scope}),
                "Support must identify an observation of {}",
                d.scope
            );
            refuse_unless!(
                !dead.contains(id),
                "withdrawn-support",
                json!({"support": id}),
                "Support already withdrawn"
            );
        }
        if let Some(old) = h.current.iter().find(|e| e.scope == d.scope) {
            refuse_unless!(
                d.supersedes.as_deref() == Some(old.id.as_str()),
                "stale-supersedes",
                json!({"scope": d.scope, "standing": old.id, "supersedes": d.supersedes}),
                "{} already has a decision on {}; replace it with --supersedes current",
                self.display(&d.candidate),
                d.scope
            );
        } else {
            refuse_unless!(
                d.supersedes.is_none(),
                "stale-supersedes",
                json!({"scope": d.scope, "standing": null, "supersedes": d.supersedes}),
                "No decision stands on {} to supersede",
                d.scope
            );
        }
        let label = self.event_label(&d.candidate, d.label)?;
        let mut record = json!({"type":"ruling","scope":d.scope,"author":d.author,"verdict":d.verdict,"note":d.note,"support":d.support,"supersedes":d.supersedes});
        if let Some(label) = label {
            record["label"] = json!(label);
        }
        let result = self.append(&d.candidate, record)?;
        self.with_handle(result)
    }
    /// Withdraw an observation or decision and report what that changed:
    /// each decision whose status moved, and the editions that released one
    /// of those decisions.
    fn withdraw(&self, record: &str, author: &str, reason: &str) -> Result<Value> {
        let event = self.event(record)?;
        let candidate = event.candidate().to_owned();
        let (_, events) = self.events(&candidate)?;
        refuse_unless!(
            events.contains_key(record),
            "not-in-review",
            json!({"record": record, "candidate": candidate}),
            "{} is not in {}'s review",
            self.display(record),
            self.display(&candidate)
        );
        refuse_unless!(
            matches!(event, Event::Observation(_) | Event::Ruling(_)),
            "not-withdrawable",
            json!({"record": record, "type": event.kind()}),
            "Expected an observation or ruling"
        );
        refuse_unless!(
            !events
                .values()
                .any(|e| matches!(e, Event::Withdrawal(w) if w.withdraws == record)),
            "already-withdrawn",
            json!({"record": record}),
            "{} is already withdrawn",
            self.display(record)
        );
        let statuses = |h: &History| -> Map<Value> {
            h.current
                .iter()
                .map(|d| (d.id.clone(), json!(d.status)))
                .collect()
        };
        let before = self.history(&candidate)?;
        let was = statuses(&before);
        let result = self.append(
            &candidate,
            json!({"type":"withdrawal","withdraws":record,"author":author,"reason":reason}),
        )?;
        let now = statuses(&self.history(&candidate)?);
        let mut decisions = Vec::new();
        for (id, from) in &was {
            let to = match now.get(id) {
                Some(status) => status.clone(),
                None if id == record => json!("withdrawn"),
                None => json!("superseded"),
            };
            if *from != to {
                decisions.push(json!({"decision":id,"handle":self.display(id),
                    "scope":before.scope(id),"from":from,"to":to}));
            }
        }
        let mut editions = Vec::new();
        for edition in self.db.chronological("editions")? {
            let release = self.release(&edition)?;
            if release.candidate == candidate
                && release
                    .dispositions
                    .iter()
                    .any(|d| decisions.iter().any(|c| c["decision"] == d.id.as_str()))
            {
                editions.push(edition);
            }
        }
        let mut result = self.with_handle(result)?;
        result["effects"] = json!({"decisions":decisions,"editions":editions});
        Ok(result)
    }
    /// Return an existing edition unchanged, after checking it still binds the same bytes.
    fn republish(&self, r: &Release, target: Option<&Value>, bytes: &[u8]) -> Result<Value> {
        let edition = r.edition.as_deref().context("Missing edition")?;
        let old = self.release_from(edition, bytes)?;
        refuse_unless!(
            target.is_none_or(|t| Some(t) == old.target.as_ref()),
            "edition-immutable",
            json!({"edition": edition, "target": old.target}),
            "Edition {edition} is immutable: it was published for a different target"
        );
        refuse_unless!(
            old.candidate == r.candidate,
            "edition-immutable",
            json!({"edition": edition, "candidate": old.candidate}),
            "Edition {edition} is immutable: it releases {}, not {}",
            self.described(&old.candidate),
            self.described(&r.candidate)
        );
        let bom = self.candidate(&r.candidate)?;
        let sha = bom["file"]["sha256"].as_str().context("Missing digest")?;
        let relative = format!(".botty-shop/exports/{edition}.glb");
        refuse_unless!(
            old.bom == bom && old.sha256 == sha && old.glb == relative && old.edition == edition,
            "digest-mismatch",
            json!({"collection": "editions", "key": edition}),
            "Frozen release binding differs"
        );
        Ok(old.json())
    }
    /// Freeze an edition when its live evidence covers the policy, all in one transaction.
    fn publish(&self, r: Release) -> Result<Value> {
        let target = match (&r.pack, &r.platform, r.build) {
            (Some(p), Some(os), Some(n)) => {
                slug(p)?;
                slug(os)?;
                Some(json!({"pack":p,"platform":os,"build":n}))
            }
            (None, None, None) => None,
            _ => refuse!(
                "conflicting-options",
                json!({"options": ["pack", "platform", "build"]}),
                "Supply pack, platform and build together"
            ),
        };
        let candidate = &r.candidate;
        let edition = r.edition.as_deref().context("Missing edition")?;
        if let Some(bytes) = self.db.get("editions", edition)? {
            return self.republish(&r, target.as_ref(), &bytes);
        }
        refuse_unless!(
            handles::distinct(edition),
            "invalid-name",
            json!({"edition": edition}),
            "Invalid edition name {edition:?}: use letters, digits, - and _, with at least one character outside 0-9a-f"
        );
        if let Some(bytes) = self.db.get("names", edition)? {
            let row: Value = serde_json::from_slice(&bytes)?;
            refuse_unless!(
                row["candidate"] == *candidate,
                "name-taken",
                json!({"edition": edition, "candidate": row["candidate"]}),
                "{edition} names another candidate, {}",
                self.display(row["candidate"].as_str().unwrap_or(""))
            );
        }
        let h = self.history(candidate)?;
        let catalog = self.catalog()?;
        let mut applied = Vec::new();
        if let Some(t) = &target {
            let (orders, conflicts) = self.check_orders(&h.bom, t)?;
            refuse_unless!(
                conflicts.is_empty(),
                "effectivity-conflict",
                json!({"conflicts": conflicts}),
                "Effectivity requires a different selection:\n{}",
                delivery::describe_conflicts(&conflicts)
            );
            applied = orders;
        }
        let holds = self.holds(candidate)?;
        let waivers =
            self.effective_concessions(candidate, target.as_ref(), &catalog.policy, &h, &holds)?;
        let remaining = holds
            .iter()
            .filter(|d| !waivers.iter().any(|w| w["ncr"] == d["ncr"]))
            .collect::<Vec<_>>();
        let ncrs: Vec<&str> = remaining
            .iter()
            .map(|d| d["ncr"].as_str().unwrap_or("?"))
            .collect();
        refuse_unless!(
            ncrs.is_empty(),
            "open-nonconformance",
            json!({"ncrs": ncrs}),
            "Open nonconformances: {}",
            ncrs.join(", ")
        );
        let gate = self.evidence_gate(&catalog.policy, &h, &waivers, None)?;
        if !gate.open {
            let blocking: Vec<Value> = gate
                .blocking
                .iter()
                .map(|id| {
                    let status = gate
                        .statuses
                        .iter()
                        .find(|(k, _)| k == id)
                        .and_then(|(_, s)| *s)
                        .map(quality::status_name);
                    json!({"decision":id,"handle":self.display(id),"scope":h.scope(id),"status":status})
                })
                .collect();
            let mut lines = Vec::new();
            for b in &blocking {
                lines.push(format!(
                    "  open decision {} on {} ({})",
                    b["handle"].as_str().unwrap_or(""),
                    b["scope"].as_str().unwrap_or(""),
                    b["status"].as_str().unwrap_or("withdrawn")
                ));
            }
            if !gate.missing.is_empty() {
                lines.push(format!(
                    "  required inspections without a live accepted decision: {}",
                    gate.missing.join(", ")
                ));
            }
            return Err(refusal(
                "release-blocked",
                format!("Release blocked\n{}", lines.join("\n")),
                json!({"blocking": blocking, "missing": gate.missing}),
            ));
        }
        let sha = h.bom["file"]["sha256"]
            .as_str()
            .context("Missing export digest")?;
        let pinned_by = format!("candidate {}", self.display(candidate));
        ensure!(
            digest(&self.object(sha, &pinned_by)?) == sha,
            "Export digest mismatch"
        );
        let relative = format!(".botty-shop/exports/{edition}.glb");
        if self.root.join(&relative).exists() {
            ensure!(
                digest(&fs::read(self.root.join(&relative))?) == sha,
                "Conflicting export at {relative}"
            );
        }
        // The hash of the last transaction before this one binds the record to
        // the whole log as it stood at publication.
        let (ledger_seq, ledger_root) = self.db.tip()?;
        let mut release = json!({"policy":catalog.policy,"published_unix_ms":now_ms()?,"edition":edition,"candidate":candidate,"glb":relative,"sha256":sha,"bom":h.bom,"review_order":h.order,"dispositions":h.current,"ledger_seq":ledger_seq,"ledger_root":ledger_root});
        if let Some(t) = target {
            release["target"] = t;
        }
        if !applied.is_empty() {
            release["orders"] = json!(applied);
        }
        if !waivers.is_empty() {
            release["concessions"] = json!(waivers);
        }
        let bytes = encoded(&release)?;
        let receipt_id = digest(&bytes);
        self.db.insert("releases", &receipt_id, &bytes)?;
        release["receipt_id"] = json!(receipt_id);
        self.db.insert("editions", edition, &encoded(&release)?)?;
        self.shown_cache.borrow_mut().forget_candidates();
        Ok(release)
    }
    /// Package loads of an edition, or of a staged candidate, each with the
    /// edition its loaded bytes belong to and whether they are the release.
    fn loads(&self, edition: &str) -> Result<Value> {
        let mut rows = self.related("loads", "edition", edition)?;
        rows.extend(
            self.related("loads", "candidate", edition)?
                .into_iter()
                .filter(|r| r["subject"] == "staged"),
        );
        for row in &mut rows {
            row["matches_release"] = json!(row["selected_sha256"] == row["requested_sha256"]);
            row["bytes_of"] = json!(self.bytes_of(&row["selected_sha256"])?);
        }
        Ok(json!(rows))
    }
    /// The first edition published with these GLB bytes.
    fn bytes_of(&self, sha: &Value) -> Result<Option<String>> {
        for edition in self.db.chronological("editions")? {
            if self.release(&edition)?.sha256 == *sha {
                return Ok(Some(edition));
            }
        }
        Ok(None)
    }
    /// Every released edition and every candidate still in review that
    /// carries a part or assembly revision, with each assembly level it sits
    /// under, outermost first.
    fn where_used(&self, part: &str) -> Result<Value> {
        let mut uses = Vec::new();
        let mut released = BTreeSet::new();
        for edition in self.db.chronological("editions")? {
            let release = self.release(&edition)?;
            let carrier =
                json!({"edition":edition,"candidate":release.candidate,"status":"released"});
            released.insert(release.candidate.clone());
            uses.extend(implode(&release.bom, part, &carrier)?);
        }
        for id in self.db.chronological("candidates")? {
            if released.contains(&id) {
                continue;
            }
            let bom = self.candidate(&id)?;
            let carrier = json!({"edition":null,"candidate":id,"status":"open"});
            let rows = implode(&bom, part, &carrier)?;
            if rows.is_empty() {
                continue;
            }
            let status = self.status_of(&id, &[])?;
            if status == "rejected" {
                continue;
            }
            uses.extend(rows.into_iter().map(|mut row| {
                row["status"] = json!(status);
                row
            }));
        }
        Ok(json!({"part":part,"uses":uses}))
    }
}

/// The occurrences of `part` in one BOM, each preceded by the assemblies it
/// sits in. A shared assembly level is listed once.
fn implode(bom: &Value, part: &str, carrier: &Value) -> Result<Vec<Value>> {
    let assemblies = bom["assemblies"].as_object().cloned().unwrap_or_default();
    let slots = bom["slots"].as_object().context("Invalid BOM")?;
    let mut found: Vec<(&str, &str)> = assemblies
        .iter()
        .filter(|(_, id)| **id == part)
        .map(|(path, _)| (path.as_str(), "assembly"))
        .chain(
            slots
                .iter()
                .filter(|(_, s)| s["id"] == part)
                .map(|(path, _)| (path.as_str(), "part")),
        )
        .collect();
    found.sort();
    let mut rows = Vec::new();
    let mut listed = BTreeSet::new();
    let row = |path: &str, kind: &str, item: &Value| {
        let mut r = carrier.clone();
        let segments: Vec<&str> = path.split("__").collect();
        r["level"] = json!(segments.len());
        r["path"] = json!(segments);
        r["role"] = json!(path);
        r["kind"] = json!(kind);
        r["item"] = item.clone();
        r["match"] = json!(item == part);
        if kind == "part" {
            r["source"] = slots[path]["part"]["source"].clone();
        }
        r
    };
    for (path, kind) in found {
        let segments: Vec<&str> = path.split("__").collect();
        for depth in 1..segments.len() {
            let outer = segments[..depth].join("__");
            if let Some(id) = assemblies.get(&outer)
                && listed.insert(outer.clone())
            {
                rows.push(row(&outer, "assembly", id));
            }
        }
        if listed.insert(path.to_owned()) {
            let item = if kind == "part" {
                slots[path]["id"].clone()
            } else {
                assemblies[path].clone()
            };
            rows.push(row(path, kind, &item));
        }
    }
    Ok(rows)
}
