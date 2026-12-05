//! Engine-independent selection and release records for rigid game cars.
use anyhow::{Context, Result, ensure};
use clap::Subcommand;
mod assembly;
mod audit;
mod changes;
mod delivery;
mod fit;
mod labels;
mod ledger;
mod preflight;
mod quality;
mod replay;
mod supplier;
mod trace;
use ledger::Ledger;
pub use preflight::{PreflightError, PreflightReport};
use quality::{ObservationContext, Requirement};
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Map<T> = BTreeMap<String, T>;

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
}

/// Inspection requirements and authorities that gate publication.
#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReleasePolicy {
    required: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    roles: Map<BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    concessions: Map<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    requirements: Map<Requirement>,
}
#[derive(Debug, Serialize, Deserialize, JsonSchema, Subcommand)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    /// Authorize one open nonconformance for a scoped preview build range.
    Concession(quality::Concession),
    /// Install the starter catalog, editable kit, and release policy.
    Init {},
    /// List the selected scene's real node and material names and all input file hashes.
    Inspect { file: String },
    /// Check a resolved configuration and build a transient GLB.
    Check(Selection),
    /// Freeze a candidate GLB and its resolved bill of materials.
    Propose(Selection),
    /// Materialize the exact candidate GLB for inspection before publication.
    Stage {
        candidate: String,
        /// Also write the GLB to this path in the project.
        #[arg(long)]
        output: Option<String>,
    },
    /// Identify changed fitted parts and observations whose declared asset inputs changed.
    Compare { before: String, after: String },
    /// Record an attributed observation for a candidate property.
    Evidence(Observation),
    /// Explain the live inspection grounds covering each current release requirement.
    Coverage {
        candidate: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Accept or reject a property, optionally citing independent observations.
    Decide(Decision),
    /// Withdraw an observation or ruling with its reason.
    Withdraw {
        candidate: String,
        record: String,
        author: String,
        reason: String,
    },
    /// Reopen the immutable baseline, candidate and review history.
    History {
        candidate: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Explain one requirement on a candidate or edition: the live evidence behind
    /// each current decision and what withdrawing each cited observation would flip.
    Why {
        candidate: String,
        requirement: String,
        /// Explain an edition as its release record froze it: the policy, review and concessions in force at publication.
        #[arg(long)]
        #[serde(default)]
        at_release: bool,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Export one requirement's review on a candidate or edition as a Dive
    /// trace over the variables of models/Release.tla.
    Trace {
        candidate: String,
        requirement: String,
    },
    /// Freeze the current candidate and review IDs for one named edition.
    Publish(Release),
    /// List released occurrences selecting a particular part revision.
    WhereUsed {
        part: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Measure the candidate against a revisioned chassis plan.
    InspectFit {
        candidate: String,
        plan: String,
        /// Reuse an earlier measurement: a fit sample digest, or a fit report digest or label.
        #[arg(long)]
        reuse: Option<String>,
        /// Label the fit report so later commands can cite it by name.
        #[arg(long)]
        name: Option<String>,
    },
    /// Qualify a trial fit using a scoped dimension plan and a grounded engine review.
    FirstArticle {
        #[command(flatten)]
        #[serde(flatten)]
        article: supplier::ArticleSpec,
    },
    /// Show supplier substitutions currently supported at this position.
    Substitutes { candidate: String, role: String },
    /// Name the successor of a supplier part or revisioned finish.
    Supersede {
        previous: String,
        successor: String,
        reason: String,
    },
    /// Look up the recommended successor for a revision.
    Successor { revision: String },
    /// Open a nonconformance that holds a fitment on a measured characteristic.
    OpenNcr {
        name: String,
        report: String,
        characteristic: String,
        reason: String,
    },
    /// Close rework for a corrected descendant with fresh measurements.
    Reinspect {
        ncr: String,
        report: String,
        instruction: String,
    },
    /// List unresolved holds on a candidate and the baselines it descends from.
    Holds {
        candidate: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Record an effectivity record: a selection change for a pack, platform and inclusive build range.
    Schedule {
        #[command(flatten)]
        #[serde(flatten)]
        order: delivery::OrderSpec,
    },
    /// List the effectivity records in force for one game build.
    Orders {
        trim: String,
        pack: String,
        platform: String,
        build: u64,
    },
    /// Queue a candidate for a particular pack, platform and build.
    QueuePackage {
        name: String,
        candidate: String,
        pack: String,
        platform: String,
        build: u64,
    },
    /// Find queued selections invalidated by an effectivity record or rollback.
    PackageQueue {
        #[arg(long)]
        order: Option<String>,
    },
    /// Append an observed installation or replacement to a saved car.
    Service {
        instance: String,
        event: String,
        load: String,
        reason: String,
        #[arg(long)]
        previous: Option<String>,
    },
    /// Recover the installation sequence for a saved car.
    GarageHistory { instance: String },
    /// Trace a part revision through candidates, editions, loads and saved cars.
    Impact {
        part: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Recover maker decisions for exactly one family, trim, or stage target.
    Handoff {
        #[arg(value_name = "TARGET")]
        scope: String,
    },
    /// Trace an observation forward through dependent decisions, releases and observed installations.
    TraceForward { observation: String },
    /// Trace a saved car back to the possible source editions and their supporting evidence.
    TraceBack {
        instance: String,
        /// Read the ledger as of an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        as_of: Option<String>,
    },
    /// Record an artist brief and the alternatives under consideration.
    Request {
        name: String,
        baseline: String,
        brief: String,
        #[arg(long = "alternative", required = true)]
        alternatives: Vec<String>,
    },
    /// Record the disposition for one alternative on a request.
    ResolveRequest {
        request: String,
        alternative: String,
        author: String,
        verdict: Verdict,
        /// Family, trim or stage the disposition applies to.
        #[arg(value_name = "TARGET")]
        scope: String,
        #[arg(long)]
        candidate: Option<String>,
    },
    /// Inspect the request and each recorded alternative decision.
    ShowRequest { request: String },
    /// Import the observed package load and bind it to the released edition.
    RegisterLoad { event: String, directory: String },
    /// Inspect package loads for a released edition.
    Loads { edition: String },
    /// Check the transaction log's hash chain and every record against its logged digest.
    /// Given an edition, also replay its release from the release record.
    Verify { edition: Option<String> },
    /// List logged transactions with their time, command, channel, catalog and the records each wrote.
    Log {
        /// Only transactions after an edition's publication, transaction tx:N, or a UTC date or time.
        #[arg(long)]
        since: Option<String>,
    },
    /// Show machine-readable catalog and operation schemas.
    Schema {},
}
impl Action {
    /// The command name, as the CLI and MCP spell it.
    fn name(&self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_object()?.keys().next().cloned())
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
    trim: String,
    /// Label the stored candidate so later commands can name it (propose only).
    #[arg(long)]
    name: Option<String>,
    /// Optional named request matching this order's baseline.
    #[arg(long)]
    request: Option<String>,
    /// Maker's change request, kept in the candidate BOM.
    #[arg(long)]
    intent: Option<String>,
    /// Prior candidate providing the reference for preservation checks.
    #[arg(long)]
    baseline: Option<String>,
    /// Occurrence whose selected revision, local geometry and mount must match the baseline.
    #[arg(long)]
    #[serde(default)]
    preserve: Vec<String>,
    /// Override one fitted occurrence using ROLE=PART_REVISION.
    #[arg(long = "set")]
    #[serde(default)]
    set: Vec<String>,
    /// Set a hub in chassis space, meters, with ROLE=X,Y,Z.
    #[arg(long)]
    #[serde(default)]
    mount: Vec<String>,
    #[arg(long)]
    finish: Option<String>,
}
#[derive(Debug, clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    candidate: String,
    scope: String,
    observer: String,
    /// Label the observation so decisions can cite it by name.
    #[arg(long)]
    name: Option<String>,
    #[arg(long)]
    #[serde(default)]
    depends_on: Vec<String>,
    note: String,
    #[arg(long)]
    attachment: Option<String>,
    #[arg(long, default_value = "inspection")]
    #[serde(default = "inspection")]
    method: String,
    #[arg(long)]
    engine: Option<String>,
    #[arg(long)]
    camera: Option<String>,
    #[arg(long)]
    lighting: Option<String>,
    #[command(flatten)]
    #[serde(flatten)]
    context: ObservationContext,
}
#[derive(Debug, clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    candidate: String,
    scope: String,
    author: String,
    verdict: Verdict,
    note: String,
    /// Label the decision so later commands can name it.
    #[arg(long)]
    name: Option<String>,
    #[arg(long)]
    #[serde(default)]
    support: Vec<String>,
    #[arg(long)]
    supersedes: Option<String>,
}
#[derive(Debug, clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Release {
    candidate: String,
    edition: String,
    #[arg(long)]
    pack: Option<String>,
    #[arg(long)]
    platform: Option<String>,
    #[arg(long)]
    build: Option<u64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, clap::ValueEnum, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Accept,
    Reject,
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
        ensure!(
            fs::read(path)? == bytes,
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
        ensure!(
            fs::read(path)? == bytes,
            "Conflicting contents at {}",
            path.display()
        );
    }
    fs::File::open(parent)?.sync_all()?;
    Ok(())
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
}
impl Shop {
    pub fn open(root: &Path, channel: Channel) -> Result<Self> {
        Ok(Self {
            root: root.to_path_buf(),
            channel,
        })
    }
    pub fn run(&self, action: Action) -> Result<Value> {
        if matches!(action, Action::Init {}) {
            std::fs::create_dir_all(&self.root)?;
        }
        let root = self.root.canonicalize()?;
        let write = matches!(
            action,
            Action::Propose(_)
                | Action::Evidence(_)
                | Action::Decide(_)
                | Action::Withdraw { .. }
                | Action::Schedule { .. }
                | Action::Service { .. }
                | Action::QueuePackage { .. }
                | Action::FirstArticle { .. }
                | Action::Supersede { .. }
                | Action::Concession(_)
                | Action::Reinspect { .. }
                | Action::OpenNcr { .. }
                | Action::InspectFit { .. }
                | Action::Request { .. }
                | Action::ResolveRequest { .. }
                | Action::RegisterLoad { .. }
                | Action::Publish(_)
                | Action::Init {}
        );
        let writer = write.then(|| ledger::Writer {
            action: action.name(),
            channel: self.channel.name(),
        });
        let db = Ledger::open(&root.join(".botty-shop"), writer)?;
        let session = Session {
            root,
            db,
            catalog: OnceCell::new(),
        };
        let publish = matches!(action, Action::Publish(_));
        let value = session.execute(action)?;
        session.commit()?;
        // The GLB export is a recoverable projection of a committed edition.
        if publish {
            session.export(&value)?;
        }
        Ok(value)
    }
}
struct Session {
    root: PathBuf,
    db: Ledger,
    /// botty.json as this request first read it.
    catalog: OnceCell<Option<Vec<u8>>>,
}
impl Session {
    /// Store the catalog this request ran under, once per version, and
    /// commit, logging the catalog's digest on the transaction.
    fn commit(&self) -> Result<()> {
        let mut catalog = None;
        if self.db.writing()
            && let Some(bytes) = self.catalog_file()
        {
            let sha = digest(bytes);
            self.db.insert("catalogs", &sha, bytes)?;
            catalog = Some(sha);
        }
        self.db.commit(catalog.as_deref())
    }
    fn catalog_file(&self) -> Option<&Vec<u8>> {
        self.catalog
            .get_or_init(|| fs::read(self.root.join("botty.json")).ok())
            .as_ref()
    }
    fn export(&self, receipt: &Value) -> Result<()> {
        let sha = receipt["sha256"].as_str().context("Missing digest")?;
        let bytes = fs::read(self.store().join("objects").join(sha))?;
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
        ensure!(path.starts_with(&self.root), "Path outside project");
        Ok(path)
    }
    fn worker(&self, request: Value, dest: Option<&Path>) -> Result<Value> {
        let worker = tempfile::Builder::new().suffix(".mjs").tempfile()?;
        worker
            .as_file()
            .write_all(include_bytes!("../geometry/worker.mjs"))?;
        let mut cmd = Command::new("node");
        cmd.arg(worker.path());
        if let Some(p) = dest {
            cmd.arg(p);
        }
        let mut child = cmd
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Start Node geometry adapter")?;
        serde_json::to_writer(child.stdin.take().unwrap(), &request)?;
        let output = child.wait_with_output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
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
        let catalog: Catalog = serde_json::from_value(value).map_err(|e| {
            PreflightReport::from(PreflightError::InvalidCatalog {
                detail: e.to_string(),
            })
        })?;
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
        for pair in &s.set {
            match pair.split_once('=') {
                Some((role, id)) => {
                    selected.insert(role.into(), id.into());
                }
                None => found.push(PreflightError::MalformedArgument {
                    path: format!("--set {pair}"),
                    expected: "ROLE=PART_REVISION",
                }),
            }
        }
        let resolved = self.resolve_assembly(&catalog, &selected, keep, &mut found)?;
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
                }
            }
            bom["work_order"]["request"] = json!(name);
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
            if self.events(&candidate)?.0.is_empty() {
                self.append(&candidate, json!({"type":"proposal"}))?;
            }
        }
        Ok(json!({"candidate":candidate,"stored":keep,"bom":bom}))
    }
    fn candidate(&self, id: &str) -> Result<Value> {
        identifier(id)?;
        let bytes = self
            .db
            .require("candidates", id)
            .context("Unknown candidate")?;
        ensure!(digest(&bytes) == id, "Candidate record digest mismatch");
        Ok(serde_json::from_slice(&bytes)?)
    }
    fn frozen(&self, edition: &str, mut receipt: Value) -> Result<Value> {
        let id = receipt
            .as_object_mut()
            .context("Invalid release")?
            .remove("receipt_id")
            .context("Missing receipt ID")?;
        let id = id.as_str().context("Invalid receipt ID")?;
        identifier(id)?;
        let bytes = encoded(&receipt)?;
        ensure!(
            receipt["edition"] == edition
                && digest(&bytes) == id
                && self.db.require("releases", id)? == bytes,
            "Release record digest mismatch"
        );
        receipt["receipt_id"] = json!(id);
        Ok(receipt)
    }
    fn events(&self, id: &str) -> Result<(Vec<String>, Map<Value>)> {
        let order = String::from_utf8(self.db.current("heads", id)?.unwrap_or_default())?;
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
            let v: Value = serde_json::from_slice(&bytes)?;
            ensure!(
                v["candidate"] == id,
                "Review belongs to a different candidate"
            );
            if let Some(attachment) = v["attachment"]["sha256"].as_str() {
                identifier(attachment)?;
                let bytes = fs::read(self.store().join("attachments").join(attachment))
                    .context("Missing evidence attachment")?;
                ensure!(
                    digest(&bytes) == attachment,
                    "Evidence attachment digest mismatch"
                );
            }
            chain.push(next.clone());
            let parent = v["parent"].as_str().context("Invalid parent")?.to_owned();
            all.insert(next, v);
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
        let (chain, _) = self.events(id)?;
        value["parent"] = json!(chain.last().cloned().unwrap_or_default());
        value["candidate"] = json!(id);
        value["recorded_unix_ms"] = json!(now_ms()?);
        let bytes = encoded(&value)?;
        let key = digest(&bytes);
        self.db.insert("events", &key, &bytes)?;
        self.db.set_head(id, &key)?;
        Ok(json!({"id":key,"record":value}))
    }
    fn history(&self, id: &str) -> Result<Value> {
        let bom = self.candidate(id)?;
        let (chain, events) = self.events(id)?;
        self.review(id, bom, &chain, &events)
    }
    /// A review summarized: the BOM, the chain in append order, its records,
    /// each standing decision's status and the decisions that block release.
    fn review(&self, id: &str, bom: Value, chain: &[String], events: &Map<Value>) -> Result<Value> {
        let review = quality::ReviewChain::new(events, chain)?;
        let dead = review.dead(None);
        let mut checks = Vec::new();
        let mut blockers = Vec::new();
        for (d, status) in review.rulings.iter().zip(review.standing(&dead)) {
            let Some(status) = status else { continue };
            checks.push(json!({"id":d.id,"scope":events[d.id]["scope"],"status":quality::status_name(status)}));
            if status != botty_release::support::Status::Accept {
                blockers.push(d.id);
            }
        }
        Ok(
            json!({"candidate":id,"bom":bom,"order":chain,"records":events,"current":checks,"blockers":blockers}),
        )
    }
    fn scope(&self, id: &str, scope: &str) -> Result<()> {
        let bom = self.candidate(id)?;
        let role = scope.split('.').next().unwrap_or("");
        ensure!(
            role == "car" || bom["slots"].get(role).is_some(),
            "Unknown scope {scope}"
        );
        Ok(())
    }
    fn execute(&self, action: Action) -> Result<Value> {
        use Action::*;
        if let Why {
            at_release: true,
            as_of: Some(_),
            ..
        } = &action
        {
            anyhow::bail!("Use --at-release or --as-of, not both");
        }
        // Labels and edition names resolve as of the horizon too, so a name
        // bound later is unknown there.
        if let Some(reference) = action.as_of() {
            let seq = self.horizon(reference)?;
            self.db.set_horizon(Some(seq));
        }
        match self.resolve(action)? {
            Init {} => self.init(),
            Coverage { candidate, .. } => {
                self.coverage(&self.catalog()?.policy, &self.history(&candidate)?)
            }
            InspectFit {
                candidate,
                plan,
                reuse,
                name,
            } => {
                let result = self.inspect_fit(&candidate, &plan, reuse.as_deref())?;
                self.label(
                    name.as_deref(),
                    "fit-report",
                    result["id"].as_str().unwrap_or(""),
                )?;
                Ok(result)
            }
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
            Loads { edition } => {
                let mut rows = self.related("loads", "edition", &edition)?;
                rows.extend(
                    self.related("loads", "candidate", &edition)?
                        .into_iter()
                        .filter(|r| r["subject"] == "staged"),
                );
                Ok(json!(rows))
            }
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
            GarageHistory { instance } => Ok(json!(self.service_history(&instance)?)),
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
                let result = self.assemble(s, true)?;
                let id = result["candidate"].as_str().unwrap_or("");
                self.label(name.as_deref(), "candidate", id)?;
                Ok(result)
            }
            Stage { candidate, output } => self.stage(&candidate, output.as_deref()),
            Compare { before, after } => self.compare(&before, &after),
            History { candidate, .. } => self.reopen(&candidate),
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
            Evidence(observation) => {
                let name = observation.name.clone();
                let result = self.observe(observation)?;
                self.label(
                    name.as_deref(),
                    "observation",
                    result["id"].as_str().unwrap_or(""),
                )?;
                Ok(result)
            }
            Decide(decision) => {
                let name = decision.name.clone();
                let result = self.decide(decision)?;
                self.label(
                    name.as_deref(),
                    "ruling",
                    result["id"].as_str().unwrap_or(""),
                )?;
                Ok(result)
            }
            Withdraw {
                candidate,
                record,
                author,
                reason,
            } => self.withdraw(&candidate, &record, &author, &reason),
            Concession(grant) => self.concession(grant),
            Publish(release) => self.publish(release),
            WhereUsed { part, .. } => self.where_used(&part),
            Verify { edition } => self.verify(edition.as_deref()),
            Log { since } => self.log(since.as_deref()),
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
            ("botty.json", include_bytes!("../kit/botty.json").as_slice()),
        ] {
            immutable(&self.root.join(name), bytes)?;
        }
        Ok(json!({"catalog":"botty.json","trims":["street","rally"]}))
    }
    fn stage(&self, candidate: &str, output: Option<&str>) -> Result<Value> {
        let bom = self.candidate(candidate)?;
        let sha = bom["file"]["sha256"]
            .as_str()
            .context("Missing output digest")?;
        let relative = format!(".botty-shop/inspection/{candidate}.glb");
        let mut result = json!({"candidate":candidate,"glb":relative,"sha256":sha});
        self.export(&result)?;
        if let Some(output) = output {
            let path = self.root.join(output);
            let parent = path.parent().context("Missing output directory")?;
            fs::create_dir_all(parent)?;
            ensure!(
                parent.canonicalize()?.starts_with(&self.root) && !output.contains(".."),
                "Path outside project"
            );
            fs::write(&path, fs::read(self.root.join(&relative))?)?;
            result["output"] = json!(output);
        }
        Ok(result)
    }
    /// Report changed fitted parts and whether each observation's declared inputs still match.
    fn compare(&self, before: &str, after: &str) -> Result<Value> {
        let old = self.history(before)?;
        let new = self.candidate(after)?;
        let previous = &old["bom"]["file"]["signatures"];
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
        let old_slots = old["bom"]["slots"]
            .as_object()
            .context("Missing prior occurrences")?;
        let new_slots = new["slots"]
            .as_object()
            .context("Missing next occurrences")?;
        let roles: BTreeSet<_> = old_slots.keys().chain(new_slots.keys()).collect();
        let selection_changes: Vec<_> = roles
            .into_iter()
            .filter_map(|role| {
                let before = &old["bom"]["slots"][role]["id"];
                let after = &new["slots"][role]["id"];
                (before != after).then(|| json!({"role":role,"before":before,"after":after}))
            })
            .collect();
        let mut observations = Vec::new();
        let (order, events) = self.events(before)?;
        let dead = quality::withdrawn(&events, &order);
        for id in order {
            let r = &events[&id];
            if r["type"] != "observation" {
                continue;
            }
            let stale = dead.contains(&id);
            let deps = r["depends_on"]
                .as_array()
                .context("Missing observation dependencies")?;
            let matches = deps.iter().all(|d| {
                d.as_str()
                    .is_some_and(|k| previous[k] == current[k] && !current[k].is_null())
            });
            observations.push(json!({"id":id,"scope":r["scope"],"asset_inputs_match":matches,"depends_on":deps,"method":r["method"],"engine":r["engine"],"camera":r["camera"],"lighting":r["lighting"],"withdrawn":stale}));
        }
        Ok(
            json!({"before":before,"after":after,"changed":changed,"selections":selection_changes,"observations":observations}),
        )
    }
    /// Show a candidate's history, or an edition's history with its frozen release record.
    fn reopen(&self, candidate: &str) -> Result<Value> {
        let Some(bytes) = self.db.get("editions", candidate)? else {
            return self.history(candidate);
        };
        let frozen = self.frozen(candidate, serde_json::from_slice(&bytes)?)?;
        let mut current =
            self.history(frozen["candidate"].as_str().context("Missing candidate")?)?;
        let then = frozen["review_order"]
            .as_array()
            .context("Missing frozen review order")?;
        ensure!(
            current["order"]
                .as_array()
                .context("Missing review order")?
                .starts_with(then),
            "Review chain diverges from its released baseline"
        );
        current["at_release"] = frozen;
        Ok(current)
    }
    fn observe(&self, o: Observation) -> Result<Value> {
        let Observation {
            candidate,
            scope,
            observer,
            name: _,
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
            ensure!(
                bom["file"]["signatures"].get(input).is_some(),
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
        let mut record = json!({"type":"observation","scope":scope,"observer":observer,"depends_on":depends_on,"method":method,"engine":engine,"camera":camera,"lighting":lighting,"note":note,"attachment":attachment});
        for (key, value) in self
            .context(&candidate, &scope, &context)?
            .as_object()
            .unwrap()
        {
            if !value.is_null() {
                record[key] = value.clone();
            }
        }
        self.append(&candidate, record)
    }
    fn decide(&self, d: Decision) -> Result<Value> {
        self.scope(&d.candidate, &d.scope)?;
        let h = self.history(&d.candidate)?;
        if matches!(d.verdict, Verdict::Accept) {
            ensure!(
                self.covered(&self.catalog()?.policy, &d.scope, &d.author, &d.support, &h)?,
                "Acceptance lacks applicable evidence or authority"
            );
        }
        let (order, events) = self.events(&d.candidate)?;
        let dead = quality::withdrawn(&events, &order);
        for id in &d.support {
            ensure!(
                h["records"][id]["type"] == "observation" && h["records"][id]["scope"] == d.scope,
                "Support must identify an observation of this scope"
            );
            ensure!(!dead.contains(id), "Support already withdrawn");
        }
        if let Some(old) = h["current"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["scope"] == d.scope)
        {
            ensure!(
                d.supersedes.as_deref() == old["id"].as_str(),
                "Scope already ruled; name its current ruling with --supersedes"
            );
        } else {
            ensure!(d.supersedes.is_none(), "No current ruling to supersede");
        }
        self.append(
            &d.candidate,
            json!({"type":"ruling","scope":d.scope,"author":d.author,"verdict":d.verdict,"note":d.note,"support":d.support,"supersedes":d.supersedes}),
        )
    }
    fn withdraw(&self, candidate: &str, record: &str, author: &str, reason: &str) -> Result<Value> {
        self.candidate(candidate)?;
        let (_, events) = self.events(candidate)?;
        let event = events.get(record).context("Unknown review record")?;
        ensure!(
            event["type"] == "observation" || event["type"] == "ruling",
            "Expected an observation or ruling"
        );
        ensure!(
            !events.values().any(|e| e["withdraws"] == record),
            "Record already withdrawn"
        );
        self.append(
            candidate,
            json!({"type":"withdrawal","withdraws":record,"author":author,"reason":reason}),
        )
    }
    /// Return an existing edition unchanged, after checking it still binds the same bytes.
    fn republish(&self, r: &Release, target: Option<&Value>, bytes: &[u8]) -> Result<Value> {
        let edition = &r.edition;
        let old = self.frozen(edition, serde_json::from_slice(bytes)?)?;
        ensure!(
            target.is_none_or(|t| *t == old["target"]),
            "Edition target differs"
        );
        ensure!(old["candidate"] == r.candidate, "Edition is immutable");
        let bom = self.candidate(&r.candidate)?;
        let sha = bom["file"]["sha256"].as_str().context("Missing digest")?;
        let relative = format!(".botty-shop/exports/{edition}.glb");
        ensure!(
            old["bom"] == bom
                && old["sha256"] == sha
                && old["glb"] == relative
                && old["edition"] == *edition,
            "Frozen release binding differs"
        );
        Ok(old)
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
            _ => anyhow::bail!("Supply pack, platform and build together"),
        };
        let (candidate, edition) = (&r.candidate, &r.edition);
        slug(edition)?;
        ensure!(
            identifier(edition).is_err(),
            "Edition names must be distinct from candidate digests"
        );
        if let Some(bytes) = self.db.get("editions", edition)? {
            return self.republish(&r, target.as_ref(), &bytes);
        }
        if let Some(bytes) = self.db.get("labels", edition)? {
            let label: Value = serde_json::from_slice(&bytes)?;
            ensure!(
                label["kind"] == "candidate" && label["id"] == *candidate,
                "Edition name is a label of another record"
            );
        }
        let h = self.history(candidate)?;
        let catalog = self.catalog()?;
        let mut applied = Vec::new();
        if let Some(t) = &target {
            let (orders, conflicts) = self.check_orders(&h["bom"], t)?;
            ensure!(
                conflicts.is_empty(),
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
        ensure!(
            remaining.is_empty(),
            "Open nonconformances: {}",
            remaining
                .iter()
                .map(|d| d["ncr"].as_str().unwrap_or("?"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let gate = self.evidence_gate(&catalog.policy, &h, &waivers, None)?;
        ensure!(
            gate.open,
            "Release blocked. Open inspection decisions {:?}. Required inspections {:?}",
            gate.blocking,
            gate.missing
        );
        let sha = h["bom"]["file"]["sha256"]
            .as_str()
            .context("Missing export digest")?;
        let object = self.store().join("objects").join(sha);
        ensure!(digest(&fs::read(&object)?) == sha, "Export digest mismatch");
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
        let mut release = json!({"policy":catalog.policy,"published_unix_ms":now_ms()?,"edition":edition,"candidate":candidate,"glb":relative,"sha256":sha,"bom":h["bom"],"review_order":h["order"],"dispositions":h["current"],"ledger_seq":ledger_seq,"ledger_root":ledger_root});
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
        Ok(release)
    }
    fn where_used(&self, part: &str) -> Result<Value> {
        let mut uses = Vec::new();
        for edition in self.db.keys("editions")? {
            let receipt = serde_json::from_slice(&self.db.require("editions", &edition)?)?;
            let release = self.frozen(&edition, receipt)?;
            if let Some(nested) = release["bom"]["assemblies"].as_object() {
                for (role, id) in nested {
                    if *id == part {
                        uses.push(json!({"edition":edition,"role":role,"path":role.split("__").collect::<Vec<_>>(),"candidate":release["candidate"]}));
                    }
                }
            }
            for (role, selection) in release["bom"]["slots"]
                .as_object()
                .context("Invalid release")?
            {
                if selection["id"] == part {
                    uses.push(json!({"edition":edition,"role":role,"path":role.split("__").collect::<Vec<_>>(),"candidate":release["candidate"],"source":selection["part"]["source"]}));
                }
            }
        }
        Ok(json!({"part":part,"uses":uses}))
    }
}
