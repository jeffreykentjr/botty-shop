//! Catalog fit map: does every car this catalog can build keep its spinning wheels clear?
//!
//! `check` validates one order. The fit map answers for every order at once. Wheels are
//! the only parts that move, and a spinning wheel can only touch the body and the parts
//! fitted near its hub, so the question factors: measure each wheel part once, measure
//! each obstacle once per hub through the wheel's steering lock and travel, then count.
//! For each choice of the obstacle parts that reach any wheel, every hub's rim and tire
//! choices are independent, so the number of fitting cars is a sum of products. No
//! search is needed; the same loops give each option's best clearance and a witness car.
use super::*;

/// How a wheel position moves in the game, and where those numbers come from.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    /// Largest steering angle either side of straight ahead, in radians.
    #[serde(default)]
    pub steer_max_rad: f64,
    /// Upward suspension travel, in meters.
    #[serde(default)]
    pub travel_m: f64,
    /// Smallest radial clearance that counts as a fit, in meters.
    #[serde(default)]
    pub min_clearance_m: f64,
    /// Occurrences that meet the wheel by design, such as its axle.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub mates: BTreeSet<String>,
    /// The requirement or file these numbers come from.
    pub basis: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Pose {
    pub lateral_m: f64,
    pub steer_rad: f64,
    pub travel_m: f64,
    pub point_m: [f64; 3],
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Clearance {
    pub spinning: String,
    pub part: String,
    pub obstacle: String,
    pub against: String,
    pub clearance_m: f64,
    pub at: Pose,
}

#[derive(Debug, Deserialize)]
struct HubFacts {
    pivot_m: [f64; 3],
    clearances: Vec<Clearance>,
}

#[derive(Debug, Deserialize)]
struct Facts {
    method: Value,
    hubs: Map<HubFacts>,
}

/// One fitted occurrence and the parts that may be ordered there.
#[derive(Debug, Clone)]
struct Variable {
    path: String,
    options: Vec<String>,
}

/// One rejected option with the reason it can never be built.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum FitFinding {
    /// A spinning part reaches into an obstacle at some steering and travel.
    Clash {
        hub: String,
        path: String,
        part: String,
        obstacle: String,
        against: String,
        clearance_mm: f64,
        steer_deg: f64,
        travel_mm: f64,
        lateral_mm: f64,
    },
    /// No orderable car with this option fits.
    DeadOption {
        path: String,
        part: String,
        best_clearance_mm: f64,
    },
    /// An assembly would put its parts where another position's parts already are.
    DuplicatePlacement {
        path: String,
        assembly: String,
        occupies: String,
    },
    /// The composed car disagrees with the prediction.
    ReplayDivergence {
        hub: String,
        car: Map<String>,
        predicted_mm: f64,
        intersecting_pairs: u64,
    },
    /// The catalog's own base car does not fit.
    BaseClash {
        hub: String,
        path: String,
        part: String,
        against: String,
        clearance_mm: f64,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct OptionRow {
    path: String,
    part: String,
    fits: bool,
    /// Cars with this option that the catalog rules allow.
    orderable: String,
    /// Of those, cars that fit.
    cars: String,
    /// Clearance of the best car with this option; `None` means nothing within the horizon.
    best_clearance_mm: Option<f64>,
    /// Choices that differ from the base car in that best car.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    witness: Map<String>,
}

#[derive(Debug, Serialize)]
pub struct FitMap {
    motion: Map<Motion>,
    method: Value,
    facts_sha256: String,
    orderable: String,
    fitting: String,
    base_fits: bool,
    /// Whole-catalog preflight: trims that do not resolve and rules that can never fire.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    catalog: Vec<PreflightError>,
    findings: Vec<FitFinding>,
    options: Vec<OptionRow>,
    /// Catalog rules that would make every orderable car fit.
    proposed_rules: Map<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    replays: Vec<Replay>,
}

const NONE: f64 = f64::INFINITY;

/// Two occurrences of one kind that resolve to the same placement.
pub(super) fn duplicate_placements(leaves: &Map<Value>) -> Vec<(String, String)> {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut out = Vec::new();
    for (path, leaf) in leaves {
        let part = &leaf["part"];
        let frames = leaf.get("frames").cloned().unwrap_or(Value::Null);
        let source = if frames.is_null() {
            json!([part["source"]["file"], part["source"]["node"]])
        } else {
            Value::Null
        };
        let key = json!([part["kind"], frames, leaf["mount_m"], source]).to_string();
        match seen.get(&key) {
            Some(first) => out.push((path.clone(), first.clone())),
            None => {
                seen.insert(key, path.clone());
            }
        }
    }
    out
}

struct Space {
    base: Map<String>,
    spinning: Map<Vec<Variable>>, // hub -> its spinning occurrences
    obstacles: Vec<Variable>,
    leaves: Map<Value>,
}

impl Session {
    /// Checks over the whole catalog rather than one order: every trim resolves, and every
    /// rule names positions and parts that exist with matching kinds, so none is inert.
    fn catalog_checks(&self, catalog: &Catalog) -> Result<Vec<PreflightError>> {
        let mut out = Vec::new();
        for (name, trim) in &catalog.trims {
            let mut selected = catalog.base.clone();
            selected.extend(trim.select.clone());
            let mut errors = Vec::new();
            self.resolve_assembly(catalog, &selected, &Fill::default(), false, &mut errors)?;
            for e in errors {
                if !matches!(e, PreflightError::ExcludedOption { .. }) {
                    out.push(PreflightError::TrimInvalid {
                        trim: name.clone(),
                        detail: e.to_string(),
                    });
                }
            }
        }
        let mut errors = Vec::new();
        let base =
            self.resolve_assembly(catalog, &catalog.base, &Fill::default(), false, &mut errors)?;
        let mut kinds: Map<Kind> = catalog.slots.clone();
        for (path, leaf) in &base.leaves {
            kinds.insert(
                path.clone(),
                serde_json::from_value(leaf["part"]["kind"].clone())?,
            );
        }
        for (path, id) in &base.assemblies {
            if let Some(a) = catalog.assemblies.get(id) {
                kinds.insert(path.clone(), a.kind.clone());
            }
        }
        for (name, rule) in &catalog.rules {
            for (role, id) in rule.when.iter().chain(&rule.requires).chain(&rule.excludes) {
                let found = catalog
                    .parts
                    .get(id)
                    .map(|p| &p.kind)
                    .or_else(|| catalog.assemblies.get(id).map(|a| &a.kind));
                let detail = match (kinds.get(role), found) {
                    (None, _) => Some(format!("{role} is not a position in the base car")),
                    (_, None) => Some(format!("{id} is not in the catalog")),
                    (Some(k), Some(f)) if k != f => {
                        Some(format!("{role} takes {}, {id} is {}", k.0, f.0))
                    }
                    _ => None,
                };
                if let Some(detail) = detail {
                    out.push(PreflightError::InertRule {
                        rule: name.clone(),
                        detail,
                    });
                }
            }
        }
        Ok(out)
    }

    fn fit_space(&self, catalog: &Catalog, found: &mut Vec<FitFinding>) -> Result<Space> {
        let mut errors = Vec::new();
        let base =
            self.resolve_assembly(catalog, &catalog.base, &Fill::default(), false, &mut errors)?;
        // The base car may break an exclusion rule; the map still describes it.
        errors.retain(|e| !matches!(e, PreflightError::ExcludedOption { .. }));
        PreflightReport::check(errors)?;
        ensure!(
            !catalog.motion.is_empty(),
            "The catalog declares no wheel motion"
        );
        // Alternative assemblies may only be ordered where they do not double up a position.
        for (slot, kind) in &catalog.slots {
            for (id, assembly) in &catalog.assemblies {
                if assembly.kind != *kind || catalog.base.get(slot) == Some(id) {
                    continue;
                }
                let mut selected = catalog.base.clone();
                selected.insert(slot.clone(), id.clone());
                let mut errors = Vec::new();
                let alt = self.resolve_assembly(
                    catalog,
                    &selected,
                    &Fill::default(),
                    false,
                    &mut errors,
                )?;
                errors.retain(|e| !matches!(e, PreflightError::ExcludedOption { .. }));
                if !errors.is_empty() {
                    continue;
                }
                if let Some((_, occupies)) = duplicate_placements(&alt.leaves)
                    .into_iter()
                    .find(|(p, o)| p.starts_with(slot.as_str()) || o.starts_with(slot.as_str()))
                {
                    found.push(FitFinding::DuplicatePlacement {
                        path: slot.clone(),
                        assembly: id.clone(),
                        occupies: occupies.split("__").next().unwrap_or(&occupies).into(),
                    });
                }
            }
        }
        let mut chosen = Map::new();
        let mut spinning: Map<Vec<Variable>> = Map::new();
        let mut obstacles = Vec::new();
        for (path, leaf) in &base.leaves {
            let kind: Kind = serde_json::from_value(leaf["part"]["kind"].clone())?;
            let options: Vec<String> = catalog
                .parts
                .iter()
                .filter(|(_, p)| p.kind == kind)
                .map(|(id, _)| id.clone())
                .collect();
            chosen.insert(
                path.clone(),
                leaf["id"].as_str().unwrap_or_default().to_string(),
            );
            let variable = Variable {
                path: path.clone(),
                options,
            };
            let hub = catalog
                .motion
                .keys()
                .find(|slot| *path == **slot || path.starts_with(&format!("{slot}__")));
            match hub {
                Some(slot) => spinning.entry(slot.clone()).or_default().push(variable),
                None => obstacles.push(variable),
            }
        }
        for slot in catalog.motion.keys() {
            ensure!(
                spinning.contains_key(slot),
                "Motion names {slot}, which has no fitted occurrence"
            );
        }
        Ok(Space {
            base: chosen,
            spinning,
            obstacles,
            leaves: base.leaves,
        })
    }

    fn fit_facts(&self, catalog: &Catalog, space: &Space) -> Result<(Facts, String)> {
        let use_of = |path: &str, id: &str| {
            let leaf = &space.leaves[path];
            let mut u = json!({"id": id, "part": catalog.parts[id], "mount_m": leaf["mount_m"]});
            if let Some(frames) = leaf.get("frames") {
                u["frames"] = frames.clone();
            }
            u
        };
        let uses = |v: &Variable| {
            json!(
                v.options
                    .iter()
                    .map(|id| use_of(&v.path, id))
                    .collect::<Vec<_>>()
            )
        };
        let hubs: Map<Value> = space
            .spinning
            .iter()
            .map(|(slot, vars)| {
                let m = &catalog.motion[slot];
                let spin: Map<Value> = vars.iter().map(|v| (v.path.clone(), uses(v))).collect();
                (
                    slot.clone(),
                    json!({"steer_max_rad": m.steer_max_rad, "travel_m": m.travel_m,
                           "mates": m.mates, "spinning": spin}),
                )
            })
            .collect();
        let obstacles: Map<Value> = space
            .obstacles
            .iter()
            .chain(space.spinning.values().flatten())
            .map(|v| (v.path.clone(), uses(v)))
            .collect();
        let request = json!({"fit": {"hubs": hubs, "obstacles": obstacles}});
        let sha = digest(&[digest(FIT_WORKER).as_bytes(), &encoded(&request)?].concat());
        let facts: Facts = serde_json::from_value(self.fit_worker(&request)?)?;
        Ok((facts, sha))
    }

    pub(super) fn fit_worker(&self, request: &Value) -> Result<Value> {
        let worker = tempfile::Builder::new().suffix(".mjs").tempfile()?;
        worker.as_file().write_all(FIT_WORKER)?;
        let mut child = crate::node::command()?
            .arg(worker.path())
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Start Node fit adapter")?;
        serde_json::to_writer(child.stdin.take().context("stdin")?, request)?;
        let output = child.wait_with_output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
        Ok(serde_json::from_slice(&output.stdout)?)
    }

    pub(super) fn fit_map(&self, replay: bool, write_rules: bool) -> Result<Value> {
        let mut fresh = None;
        if write_rules {
            let proposed = self.fit_map(false, false)?["proposed_rules"].clone();
            let mut catalog = self.catalog_value()?;
            ensure!(
                catalog["schema_version"] == 2,
                "Exclusion rules need catalog schema version 2"
            );
            let rules = catalog
                .as_object_mut()
                .context("Catalog is not an object")?
                .entry("rules")
                .or_insert_with(|| json!({}));
            for (name, rule) in proposed.as_object().context("Missing proposals")? {
                rules[name] = rule.clone();
            }
            self.write_catalog(&catalog)?;
            fresh = Some(serde_json::from_value::<Catalog>(catalog)?);
        }
        let catalog = match fresh {
            Some(c) => c,
            None => self.catalog()?,
        };
        let checks = self.catalog_checks(&catalog)?;
        let mut findings = Vec::new();
        let space = self.fit_space(&catalog, &mut findings)?;
        let (facts, sha) = self.fit_facts(&catalog, &space)?;
        let exclusions = exclusions(&catalog)?;
        let mut map = evaluate(&catalog.motion, &space, &facts, &exclusions, findings)?;
        if replay {
            map.replays = self.replays(&catalog, &space, &facts, &map.options)?;
            for r in &map.replays {
                if !r.agrees {
                    map.findings.push(FitFinding::ReplayDivergence {
                        hub: r.hub.clone(),
                        car: r.car.clone(),
                        predicted_mm: r.predicted_mm,
                        intersecting_pairs: r.intersecting_pairs,
                    });
                }
            }
        }
        Ok(json!(FitMap {
            catalog: checks,
            facts_sha256: sha,
            method: facts.method.clone(),
            ..map
        }))
    }

    /// Rebuild cars through the real composer and look for overlap with an unrelated
    /// method: triangle-pair intersection with the wheel posed as the game poses it.
    /// The check is one-sided: a predicted clash must show intersections at its pose,
    /// and a predicted fit must show none anywhere in the lock.
    fn replays(
        &self,
        catalog: &Catalog,
        space: &Space,
        facts: &Facts,
        options: &[OptionRow],
    ) -> Result<Vec<Replay>> {
        const TOLERANCE: f64 = 0.003;
        let mut cars: Vec<(String, Map<String>, f64, Option<f64>)> = Vec::new();
        let clearance = |hub: &str, car: &Map<String>| -> (f64, Option<f64>) {
            let mut worst = (NONE, None);
            for c in &facts.hubs[hub].clearances {
                if car.get(&c.spinning) == Some(&c.part)
                    && car.get(&c.obstacle) == Some(&c.against)
                    && c.clearance_m < worst.0
                {
                    worst = (c.clearance_m, Some(c.at.steer_rad));
                }
            }
            worst
        };
        // The base car at every hub.
        for hub in space.spinning.keys() {
            let (c, steer) = clearance(hub, &space.base);
            cars.push((hub.clone(), Map::new(), c, steer));
        }
        // The deepest clash anywhere, and the tightest fit anywhere.
        let all = facts
            .hubs
            .iter()
            .flat_map(|(h, f)| f.clearances.iter().map(move |c| (h, c)));
        if let Some((hub, c)) = all
            .clone()
            .min_by(|a, b| a.1.clearance_m.total_cmp(&b.1.clearance_m))
        {
            let mut set = Map::new();
            set.insert(c.spinning.clone(), c.part.clone());
            set.insert(c.obstacle.clone(), c.against.clone());
            cars.push((hub.clone(), set, c.clearance_m, Some(c.at.steer_rad)));
        }
        // The tightest car that fits: the witness of the spinning option with the least room.
        if let Some(row) = options
            .iter()
            .filter(|r| r.fits && space.spinning.values().flatten().any(|v| v.path == r.path))
            .filter(|r| r.best_clearance_mm.is_some_and(|c| c / 1000.0 >= TOLERANCE))
            .min_by(|a, b| {
                a.best_clearance_mm
                    .unwrap()
                    .total_cmp(&b.best_clearance_mm.unwrap())
            })
        {
            let hub = space
                .spinning
                .iter()
                .find(|(_, vs)| vs.iter().any(|v| v.path == row.path))
                .map(|(h, _)| h.clone())
                .context("Option outside any hub")?;
            let mut car = space.base.clone();
            car.extend(row.witness.clone());
            let (worst, steer) = clearance(&hub, &car);
            cars.push((hub, row.witness.clone(), worst, steer));
        }
        let mut out = Vec::new();
        for (hub, set, predicted, steer) in cars {
            let motion = &catalog.motion[&hub];
            let mut car = catalog.base.clone();
            car.extend(set.clone());
            let mut errors = Vec::new();
            let leaves = self
                .resolve_assembly(catalog, &car, &Fill::default(), false, &mut errors)?
                .leaves;
            errors.retain(|e| !matches!(e, PreflightError::ExcludedOption { .. }));
            PreflightReport::check(errors)?;
            let glb = tempfile::Builder::new().suffix(".glb").tempfile()?;
            self.worker(json!({"slots": leaves, "finish": null}), Some(glb.path()))?;
            let clash = predicted < motion.min_clearance_m - TOLERANCE;
            let fits = predicted >= motion.min_clearance_m + TOLERANCE;
            if !clash && !fits {
                continue; // too close to call either way
            }
            let lock = motion.steer_max_rad;
            let steers: Vec<f64> = if clash {
                // The predicted pose, and a little either side of it.
                let s = steer.unwrap_or(0.0);
                (-4..=4)
                    .map(|k| (s + f64::from(k) * 0.5f64.to_radians()).clamp(-lock, lock))
                    .collect()
            } else {
                vec![-lock, -lock / 2.0, 0.0, lock / 2.0, lock]
            };
            let poses: Vec<Value> = steers
                .iter()
                .flat_map(|s| (0..36).map(move |k| json!({"steer_rad": s, "spin_deg": k * 10})))
                .collect();
            let wheel: Vec<&String> = space.spinning[&hub].iter().map(|v| &v.path).collect();
            let result = self.fit_worker(&json!({"overlap": {
                "glb": glb.path(), "wheel": wheel, "pivot_m": facts.hubs[&hub].pivot_m,
                "mates": motion.mates, "poses": poses}}))?;
            let pairs = result["results"]
                .as_array()
                .context("Missing overlap results")?
                .iter()
                .map(|r| r["intersecting_pairs"].as_u64().unwrap_or(0))
                .max()
                .unwrap_or(0);
            let set = set
                .into_iter()
                .filter(|(p, c)| space.base.get(p) != Some(c))
                .collect();
            out.push(Replay {
                hub,
                car: set,
                predicted_mm: mm(predicted),
                poses: poses.len(),
                intersecting_pairs: pairs,
                agrees: if clash { pairs > 0 } else { pairs == 0 },
            });
        }
        Ok(out)
    }
}

/// One car rebuilt by the composer and checked for overlap.
#[derive(Debug, Clone, Serialize)]
pub struct Replay {
    hub: String,
    /// Choices that differ from the base car.
    car: Map<String>,
    predicted_mm: f64,
    poses: usize,
    intersecting_pairs: u64,
    agrees: bool,
}

/// Catalog rules as exclusions the count understands. Other rule shapes are refused
/// rather than ignored, so the count never silently includes a car the catalog forbids.
fn exclusions(catalog: &Catalog) -> Result<Vec<Exclusion>> {
    let mut out = Vec::new();
    for (name, rule) in &catalog.rules {
        ensure!(
            rule.requires.is_empty() && rule.when.len() == 1 && rule.excludes.len() == 1,
            "The fit map counts rules of the form one choice excludes one choice; {name} is not"
        );
        let (w, x) = rule.when.iter().next().context("when")?;
        let (p, y) = rule.excludes.iter().next().context("excludes")?;
        let spin = |path: &str| {
            catalog
                .motion
                .keys()
                .any(|s| path.starts_with(&format!("{s}__")))
        };
        let (when, excludes) = match (spin(w), spin(p)) {
            (false, true) => ((w.clone(), x.clone()), (p.clone(), y.clone())),
            (true, false) => ((p.clone(), y.clone()), (w.clone(), x.clone())),
            _ => anyhow::bail!(
                "The fit map counts exclusions between a wheel part and another part; {name} is not"
            ),
        };
        out.push(Exclusion { when, excludes });
    }
    Ok(out)
}

pub(super) const FIT_WORKER: &[u8] = include_bytes!("../geometry/fit-worker.mjs");

/// Clearance of one spinning option against one obstacle option; NONE when out of reach.
type Table = BTreeMap<(String, String, String, String, String), (f64, Pose)>;

/// A catalog rule the fit map can count with: one choice excludes one spinning option.
#[derive(Debug, Clone)]
pub(super) struct Exclusion {
    pub when: (String, String),
    pub excludes: (String, String),
}

/// Per-assignment state for one spinning occurrence.
struct Slot<'a> {
    hub: &'a str,
    var: &'a Variable,
    /// Per option: (orderable here, clearance against the assignment).
    options: Vec<(bool, f64)>,
    allowed: u128,
    /// Best clearance among orderable options, and the option a witness uses.
    top: f64,
    pick: usize,
}

/// The number of ways to pick one option at each position, or None when it
/// passes u128.
fn combinations(sizes: impl IntoIterator<Item = usize>) -> Option<u128> {
    let sizes: Vec<u128> = sizes.into_iter().map(|n| n as u128).collect();
    product(1, &sizes, None)
}

/// `first` times every count except the one at `skip`: exact, or None when
/// it passes u128. A zero count makes the product zero whatever else it holds.
fn product(first: u128, counts: &[u128], skip: Option<usize>) -> Option<u128> {
    let mut used = counts.iter().enumerate().filter(|(i, _)| Some(*i) != skip);
    if first == 0 || used.clone().any(|(_, c)| *c == 0) {
        return Some(0);
    }
    used.try_fold(first, |p, (_, c)| p.checked_mul(*c))
}

/// Car counts summed over the assignments of the obstacles that reach a
/// wheel. Every product and sum is checked, so a count is exact or refused.
struct Counts {
    orderable: u128,
    fitting: u128,
    /// Per spinning slot and option: the orderable cars with that option, and
    /// how many of them fit.
    per_option: Vec<Vec<(u128, u128)>>,
}

impl Counts {
    fn new(options: impl IntoIterator<Item = usize>) -> Counts {
        Counts {
            orderable: 0,
            fitting: 0,
            per_option: options.into_iter().map(|n| vec![(0, 0); n]).collect(),
        }
    }

    /// Add one assignment's cars. `free` is the number of ways to pick the
    /// obstacles nothing reaches; `slots[i][o]` says whether option `o` of
    /// spinning slot `i` is orderable here and whether it clears. Returns the
    /// assignment's orderable and fitting cars, or None past u128.
    fn add(&mut self, free: u128, slots: &[Vec<(bool, bool)>]) -> Option<(u128, u128)> {
        let allowed: Vec<u128> = slots
            .iter()
            .map(|s| s.iter().filter(|(ok, _)| *ok).count() as u128)
            .collect();
        let fitting: Vec<u128> = slots
            .iter()
            .map(|s| s.iter().filter(|(ok, fits)| *ok && *fits).count() as u128)
            .collect();
        let here = (
            product(free, &allowed, None)?,
            product(free, &fitting, None)?,
        );
        self.orderable = self.orderable.checked_add(here.0)?;
        self.fitting = self.fitting.checked_add(here.1)?;
        for (i, slot) in slots.iter().enumerate() {
            if allowed[i] == 0 {
                // No option here to credit, and the other slots' product can
                // pass u128 even when this assignment orders no car.
                continue;
            }
            // Both are at most here.0, since slot i has an orderable option.
            let others = product(free, &allowed, Some(i))?;
            let others_fitting = product(free, &fitting, Some(i))?;
            for (o, (ok, fits)) in slot.iter().enumerate() {
                if !*ok {
                    continue;
                }
                let cell = &mut self.per_option[i][o];
                cell.0 = cell.0.checked_add(others)?;
                if *fits {
                    cell.1 = cell.1.checked_add(others_fitting)?;
                }
            }
        }
        Some(here)
    }
}

const TOO_MANY: &str = "The catalog builds more cars than the fit map can count";

fn evaluate(
    motion: &Map<Motion>,
    space: &Space,
    facts: &Facts,
    exclusions: &[Exclusion],
    mut findings: Vec<FitFinding>,
) -> Result<FitMap> {
    let mut table: Table = BTreeMap::new();
    for (hub, h) in &facts.hubs {
        for c in &h.clearances {
            let key = (
                hub.clone(),
                c.spinning.clone(),
                c.part.clone(),
                c.obstacle.clone(),
                c.against.clone(),
            );
            table.insert(key, (c.clearance_m, c.at.clone()));
        }
    }
    let spinning: Vec<(&str, &Variable)> = space
        .spinning
        .iter()
        .flat_map(|(h, vs)| vs.iter().map(move |v| (h.as_str(), v)))
        .collect();
    let is_spinning = |p: &str| spinning.iter().any(|(_, v)| v.path == p);
    for key in table.keys() {
        ensure!(
            !is_spinning(&key.3),
            "{} reaches {}; the fit map assumes wheels do not reach each other",
            key.1,
            key.3
        );
    }
    // Obstacles that reach a wheel or carry an exclusion are enumerated together.
    let mut involved: BTreeSet<&str> = table.keys().map(|k| k.3.as_str()).collect();
    for e in exclusions {
        involved.insert(e.when.0.as_str());
    }
    let shared: Vec<&Variable> = space
        .obstacles
        .iter()
        .filter(|v| involved.contains(v.path.as_str()))
        .collect();
    let free = combinations(
        space
            .obstacles
            .iter()
            .filter(|v| !involved.contains(v.path.as_str()))
            .map(|v| v.options.len()),
    )
    .context(TOO_MANY)?;
    let assignments = combinations(shared.iter().map(|v| v.options.len())).context(TOO_MANY)?;
    ensure!(
        assignments <= 1_000_000,
        "{assignments} combinations of parts reach the wheels; the fit map stops at a million"
    );

    let clearance = |hub: &str, path: &str, part: &str, a: &BTreeMap<&str, &str>| -> f64 {
        a.iter()
            .filter_map(|(o, x)| {
                table
                    .get(&(
                        hub.into(),
                        path.into(),
                        part.into(),
                        (*o).into(),
                        (*x).into(),
                    ))
                    .map(|(c, _)| *c)
            })
            .fold(NONE, f64::min)
    };
    let allowed = |path: &str, part: &str, a: &BTreeMap<&str, &str>| {
        !exclusions.iter().any(|e| {
            e.excludes.0 == path
                && e.excludes.1 == part
                && a.get(e.when.0.as_str()) == Some(&e.when.1.as_str())
        })
    };

    let mut counts = Counts::new(spinning.iter().map(|(_, v)| v.options.len()));
    let mut opt_orderable: BTreeMap<(String, String), u128> = BTreeMap::new();
    let mut opt_cars: BTreeMap<(String, String), u128> = BTreeMap::new();
    let mut opt_best: BTreeMap<(String, String), (f64, Map<String>)> = BTreeMap::new();
    let mut global: (f64, Map<String>) = (f64::NEG_INFINITY, Map::new());
    let mut consider = |key: (String, String), value: f64, car: &Map<String>| {
        let e = opt_best
            .entry(key)
            .or_insert((f64::NEG_INFINITY, Map::new()));
        if value > e.0 {
            *e = (value, car.clone());
        }
    };

    let mut index = vec![0usize; shared.len()];
    loop {
        let a: BTreeMap<&str, &str> = shared
            .iter()
            .zip(&index)
            .map(|(v, &i)| (v.path.as_str(), v.options[i].as_str()))
            .collect();
        let slots: Vec<Slot> = spinning
            .iter()
            .map(|(hub, var)| {
                let limit = motion[*hub].min_clearance_m;
                let options: Vec<(bool, f64)> = var
                    .options
                    .iter()
                    .map(|o| (allowed(&var.path, o, &a), clearance(hub, &var.path, o, &a)))
                    .collect();
                let base = var.options.iter().position(|o| *o == space.base[&var.path]);
                let mut top = f64::NEG_INFINITY;
                let mut best = 0;
                for (i, (ok, c)) in options.iter().enumerate() {
                    if *ok && *c > top {
                        top = *c;
                        best = i;
                    }
                }
                // Witnesses keep the base choice where it is orderable and fits.
                let pick = match base {
                    Some(i) if options[i].0 && options[i].1 >= limit => i,
                    _ => best,
                };
                Slot {
                    hub,
                    var,
                    allowed: options.iter().filter(|(ok, _)| *ok).count() as u128,
                    options,
                    top,
                    pick,
                }
            })
            .collect();
        let bits: Vec<Vec<(bool, bool)>> = slots
            .iter()
            .map(|s| {
                let limit = motion[s.hub].min_clearance_m;
                s.options.iter().map(|(ok, c)| (*ok, *c >= limit)).collect()
            })
            .collect();
        let (here_orderable, here_fitting) = counts.add(free, &bits).context(TOO_MANY)?;
        let witness = |swap: Option<(usize, usize)>| -> Map<String> {
            let mut car: Map<String> = a.iter().map(|(p, c)| ((*p).into(), (*c).into())).collect();
            for (i, s) in slots.iter().enumerate() {
                let pick = match swap {
                    Some((j, o)) if j == i => o,
                    _ => s.pick,
                };
                car.insert(s.var.path.clone(), s.var.options[pick].clone());
            }
            car
        };
        if here_orderable > 0 {
            let bottleneck = slots.iter().map(|s| s.top).fold(NONE, f64::min);
            let car = witness(None);
            if bottleneck > global.0 {
                global = (bottleneck, car.clone());
            }
            for (p, c) in &a {
                let key: (String, String) = ((*p).into(), (*c).into());
                let ordered = opt_orderable.entry(key.clone()).or_default();
                *ordered = ordered.checked_add(here_orderable).context(TOO_MANY)?;
                let cars = opt_cars.entry(key.clone()).or_default();
                *cars = cars.checked_add(here_fitting).context(TOO_MANY)?;
                consider(key, bottleneck, &car);
            }
        }
        for (i, s) in slots.iter().enumerate() {
            let others: Vec<u128> = slots.iter().map(|t| t.allowed).collect();
            if product(free, &others, Some(i)) == Some(0) {
                continue;
            }
            let rest = slots
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, t)| t.top)
                .fold(NONE, f64::min);
            for (o, (ok, c)) in s.options.iter().enumerate() {
                if !ok {
                    continue;
                }
                let key = (s.var.path.clone(), s.var.options[o].clone());
                consider(key, c.min(rest), &witness(Some((i, o))));
            }
        }
        let mut k = 0;
        while k < index.len() {
            index[k] += 1;
            if index[k] < shared[k].options.len() {
                break;
            }
            index[k] = 0;
            k += 1;
        }
        if k == index.len() {
            break;
        }
    }

    for (i, (_, var)) in spinning.iter().enumerate() {
        for (o, part) in var.options.iter().enumerate() {
            let (ordered, cars) = counts.per_option[i][o];
            let key = (var.path.clone(), part.clone());
            if ordered > 0 {
                opt_orderable.insert(key.clone(), ordered);
                opt_cars.insert(key, cars);
            }
        }
    }
    let (orderable, fitting) = (counts.orderable, counts.fitting);

    // The base car, geometrically.
    let base_a: BTreeMap<&str, &str> = shared
        .iter()
        .map(|v| (v.path.as_str(), space.base[&v.path].as_str()))
        .collect();
    let mut base_fits = true;
    for (hub, v) in &spinning {
        let part = &space.base[&v.path];
        let c = clearance(hub, &v.path, part, &base_a);
        if c < motion[*hub].min_clearance_m {
            base_fits = false;
            let against = table
                .iter()
                .filter(|((h, p, y, o, x), _)| {
                    h == hub
                        && *p == v.path
                        && y == part
                        && base_a.get(o.as_str()) == Some(&x.as_str())
                })
                .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
                .map(|(k, _)| k.4.clone())
                .unwrap_or_default();
            findings.push(FitFinding::BaseClash {
                hub: (*hub).into(),
                path: v.path.clone(),
                part: part.clone(),
                against,
                clearance_mm: mm(c),
            });
        }
    }

    // Every overlapping pair, worst first, and an exclusion for each one not yet excluded.
    let mut clashes: Vec<_> = table
        .iter()
        .filter(|(k, (c, _))| *c < motion[&k.0].min_clearance_m)
        .collect();
    clashes.sort_by(|a, b| a.1.0.total_cmp(&b.1.0).then(a.0.cmp(b.0)));
    let mut proposed: Map<Value> = Map::new();
    for ((hub, path, part, obstacle, against), (c, at)) in &clashes {
        let covered = exclusions.iter().any(|e| {
            e.when == (obstacle.clone(), against.clone())
                && e.excludes == (path.clone(), part.clone())
        });
        findings.push(FitFinding::Clash {
            hub: hub.clone(),
            path: path.clone(),
            part: part.clone(),
            obstacle: obstacle.clone(),
            against: against.clone(),
            clearance_mm: mm(*c),
            steer_deg: (at.steer_rad.to_degrees() * 10.0).round() / 10.0,
            travel_mm: mm(at.travel_m),
            lateral_mm: mm(at.lateral_m),
        });
        if !covered {
            let name = format!("no-{part}-at-{path}-with-{against}");
            proposed.insert(
                name,
                json!({"when": {obstacle: against}, "excludes": {path: part}}),
            );
        }
    }

    let mut options = Vec::new();
    for v in space
        .obstacles
        .iter()
        .chain(spinning.iter().map(|(_, v)| *v))
    {
        let pooled = !involved.contains(v.path.as_str()) && !is_spinning(&v.path);
        for o in &v.options {
            let key = (v.path.clone(), o.clone());
            let (ordered, cars, best, witness) = if pooled {
                let n = v.options.len() as u128;
                let mut w = global.1.clone();
                w.insert(v.path.clone(), o.clone());
                (orderable / n, fitting / n, global.0, w)
            } else {
                let (best, w) = opt_best.get(&key).cloned().unwrap_or((NONE, Map::new()));
                (
                    opt_orderable.get(&key).copied().unwrap_or(0),
                    opt_cars.get(&key).copied().unwrap_or(0),
                    best,
                    w,
                )
            };
            let witness = witness
                .into_iter()
                .filter(|(p, c)| space.base.get(p) != Some(c))
                .collect();
            if ordered > 0 && cars == 0 {
                findings.push(FitFinding::DeadOption {
                    path: v.path.clone(),
                    part: o.clone(),
                    best_clearance_mm: mm(best),
                });
            }
            options.push(OptionRow {
                path: v.path.clone(),
                part: o.clone(),
                fits: cars > 0,
                orderable: ordered.to_string(),
                cars: cars.to_string(),
                best_clearance_mm: (ordered > 0 && best.is_finite()).then(|| mm(best)),
                witness,
            });
        }
    }
    Ok(FitMap {
        motion: motion.clone(),
        method: Value::Null,
        facts_sha256: String::new(),
        orderable: orderable.to_string(),
        fitting: fitting.to_string(),
        base_fits,
        catalog: Vec::new(),
        findings,
        options,
        proposed_rules: proposed,
        replays: Vec::new(),
    })
}

fn mm(m: f64) -> f64 {
    (m * 10_000.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small deterministic generator, so the cross-check needs no extra crate.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) as f64) / ((1u64 << 31) as f64)
        }
    }

    fn var(path: &str, n: usize) -> Variable {
        Variable {
            path: path.into(),
            options: (0..n).map(|i| format!("{path}-{i}")).collect(),
        }
    }

    /// The sum-of-products count, per-option counts and best clearances match brute force.
    #[test]
    fn counts_match_enumeration() {
        for seed in 1..40u64 {
            let mut rng = Lcg(seed);
            let hubs = ["WheelFL", "WheelRL"];
            let mut spinning: Map<Vec<Variable>> = Map::new();
            for hub in hubs {
                spinning.insert(
                    hub.into(),
                    vec![
                        var(&format!("{hub}__Rim"), 2),
                        var(&format!("{hub}__Tire"), 3),
                    ],
                );
            }
            let obstacles = vec![var("Body", 1), var("Front", 3), var("Lamp", 2)];
            let mut base = Map::new();
            for v in obstacles.iter().chain(spinning.values().flatten()) {
                base.insert(v.path.clone(), v.options[0].clone());
            }
            let pose = || Pose {
                lateral_m: 0.0,
                steer_rad: 0.0,
                travel_m: 0.0,
                point_m: [0.0; 3],
            };
            let mut clearances: Map<Vec<Clearance>> = Map::new();
            for hub in hubs {
                let list = clearances.entry(hub.into()).or_default();
                for s in &spinning[hub] {
                    for o in ["Body", "Front"] {
                        let ov = obstacles.iter().find(|v| v.path == o).unwrap();
                        for y in &s.options {
                            for x in &ov.options {
                                if rng.next() < 0.7 {
                                    list.push(Clearance {
                                        spinning: s.path.clone(),
                                        part: y.clone(),
                                        obstacle: o.into(),
                                        against: x.clone(),
                                        clearance_m: rng.next() * 0.1 - 0.04,
                                        at: pose(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            let facts = Facts {
                method: Value::Null,
                hubs: clearances
                    .into_iter()
                    .map(|(h, c)| {
                        (
                            h,
                            HubFacts {
                                pivot_m: [0.0; 3],
                                clearances: c,
                            },
                        )
                    })
                    .collect(),
            };
            let motion: Map<Motion> = hubs
                .iter()
                .map(|h| {
                    (
                        h.to_string(),
                        Motion {
                            steer_max_rad: 0.3,
                            travel_m: 0.0,
                            min_clearance_m: 0.0,
                            mates: BTreeSet::new(),
                            basis: "test".into(),
                        },
                    )
                })
                .collect();
            let space = Space {
                base,
                spinning: spinning.clone(),
                obstacles: obstacles.clone(),
                leaves: Map::new(),
            };
            let mut exclusions = Vec::new();
            for hub in hubs {
                for s in &spinning[hub] {
                    for y in &s.options {
                        for o in ["Front", "Lamp"] {
                            let ov = obstacles.iter().find(|v| v.path == o).unwrap();
                            for x in &ov.options {
                                if rng.next() < 0.08 {
                                    exclusions.push(Exclusion {
                                        when: (o.into(), x.clone()),
                                        excludes: (s.path.clone(), y.clone()),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            let map = evaluate(&motion, &space, &facts, &exclusions, Vec::new()).unwrap();

            // Brute force over every car.
            let vars: Vec<&Variable> = obstacles
                .iter()
                .chain(spinning.values().flatten())
                .collect();
            let lookup = |hub: &str, path: &str, y: &str, o: &str, x: &str| {
                facts.hubs[hub]
                    .clearances
                    .iter()
                    .find(|c| {
                        c.spinning == path && c.part == y && c.obstacle == o && c.against == x
                    })
                    .map(|c| c.clearance_m)
                    .unwrap_or(NONE)
            };
            let mut total = 0u128;
            let mut ordered = 0u128;
            let mut per: BTreeMap<(String, String), u128> = BTreeMap::new();
            let mut per_ordered: BTreeMap<(String, String), u128> = BTreeMap::new();
            let mut best: BTreeMap<(String, String), f64> = BTreeMap::new();
            let mut idx = vec![0usize; vars.len()];
            loop {
                let car: Map<String> = vars
                    .iter()
                    .zip(&idx)
                    .map(|(v, &i)| (v.path.clone(), v.options[i].clone()))
                    .collect();
                let mut worst = NONE;
                for hub in hubs {
                    for s in &spinning[hub] {
                        for o in ["Body", "Front", "Lamp"] {
                            worst = worst.min(lookup(hub, &s.path, &car[&s.path], o, &car[o]));
                        }
                    }
                }
                let ok = !exclusions
                    .iter()
                    .any(|e| car[&e.when.0] == e.when.1 && car[&e.excludes.0] == e.excludes.1);
                let fits = ok && worst >= 0.0;
                ordered += u128::from(ok);
                total += u128::from(fits);
                for (p, c) in &car {
                    if !ok {
                        continue;
                    }
                    *per_ordered.entry((p.clone(), c.clone())).or_default() += 1;
                    if fits {
                        *per.entry((p.clone(), c.clone())).or_default() += 1;
                    }
                    let b = best
                        .entry((p.clone(), c.clone()))
                        .or_insert(f64::NEG_INFINITY);
                    *b = b.max(worst);
                }
                let mut k = 0;
                while k < idx.len() {
                    idx[k] += 1;
                    if idx[k] < vars[k].options.len() {
                        break;
                    }
                    idx[k] = 0;
                    k += 1;
                }
                if k == idx.len() {
                    break;
                }
            }
            assert_eq!(map.fitting, total.to_string(), "seed {seed}");
            assert_eq!(map.orderable, ordered.to_string(), "seed {seed}");
            for row in &map.options {
                let key = (row.path.clone(), row.part.clone());
                let n = |m: &BTreeMap<(String, String), u128>| {
                    m.get(&key).copied().unwrap_or(0).to_string()
                };
                assert_eq!(row.cars, n(&per), "seed {seed} {key:?}");
                assert_eq!(row.orderable, n(&per_ordered), "seed {seed} {key:?}");
                let b = best.get(&key).copied().unwrap_or(NONE);
                assert_eq!(
                    row.best_clearance_mm,
                    b.is_finite().then(|| mm(b)),
                    "seed {seed} {key:?}"
                );
            }
        }
    }

    #[test]
    fn duplicate_placement_is_found() {
        let leaf = |file: &str, t: [f64; 3]| {
            json!({"id": file, "mount_m": null,
                   "part": {"kind": "rim", "source": {"type": "whole", "file": file}},
                   "frames": [{"translation_m": t, "rotation_xyzw": [0, 0, 0, 1]}]})
        };
        let mut leaves = Map::new();
        leaves.insert("WheelFL__Rim".into(), leaf("a.glb", [-0.86, 0.42, 1.27]));
        leaves.insert("WheelRL__Rim".into(), leaf("b.glb", [-0.86, 0.42, 1.27]));
        leaves.insert("WheelRR__Rim".into(), leaf("a.glb", [0.86, 0.42, 1.27]));
        assert_eq!(
            duplicate_placements(&leaves),
            vec![("WheelRL__Rim".to_string(), "WheelFL__Rim".to_string())]
        );
    }

    /// One hub with a one-option tire, `free` obstacles nothing reaches and
    /// `reached` obstacles the tire reaches, each with `n` options.
    fn wide_catalog(free: usize, reached: usize, n: usize) -> Result<FitMap> {
        let tire = var("H__T", 1);
        let mut obstacles = Vec::new();
        let mut clearances = Vec::new();
        for i in 0..free {
            obstacles.push(var(&format!("F{i}"), n));
        }
        for i in 0..reached {
            let v = var(&format!("R{i}"), n);
            clearances.push(Clearance {
                spinning: tire.path.clone(),
                part: tire.options[0].clone(),
                obstacle: v.path.clone(),
                against: v.options[0].clone(),
                clearance_m: 0.05,
                at: Pose {
                    lateral_m: 0.0,
                    steer_rad: 0.0,
                    travel_m: 0.0,
                    point_m: [0.0; 3],
                },
            });
            obstacles.push(v);
        }
        let mut base = Map::new();
        for v in obstacles.iter().chain([&tire]) {
            base.insert(v.path.clone(), v.options[0].clone());
        }
        let mut spinning = Map::new();
        spinning.insert("H".to_string(), vec![tire]);
        let mut hubs = Map::new();
        hubs.insert(
            "H".to_string(),
            HubFacts {
                pivot_m: [0.0; 3],
                clearances,
            },
        );
        let mut motion = Map::new();
        motion.insert(
            "H".to_string(),
            Motion {
                steer_max_rad: 0.3,
                travel_m: 0.0,
                min_clearance_m: 0.0,
                mates: BTreeSet::new(),
                basis: "t".into(),
            },
        );
        let space = Space {
            base,
            spinning,
            obstacles,
            leaves: Map::new(),
        };
        let facts = Facts {
            method: Value::Null,
            hubs,
        };
        evaluate(&motion, &space, &facts, &[], Vec::new())
    }

    /// 39 positions nothing reaches, with 10 parts each: 10^39 cars, more
    /// than a u128 holds.
    #[test]
    fn cars_past_u128_are_refused() {
        let err = wide_catalog(39, 0, 10).unwrap_err();
        assert_eq!(
            err.to_string(),
            "The catalog builds more cars than the fit map can count"
        );
    }

    /// 32 positions the tire reaches, with 16 parts each: 16^32 = 2^128
    /// combinations, refused before any is enumerated.
    #[test]
    fn combinations_past_u128_are_refused() {
        let started = std::time::Instant::now();
        let handle = std::thread::spawn(|| wide_catalog(0, 32, 16).map_err(|e| e.to_string()));
        while !handle.is_finished() && started.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(handle.is_finished(), "still enumerating after 10 s");
        assert_eq!(
            handle.join().unwrap().unwrap_err(),
            "The catalog builds more cars than the fit map can count"
        );
    }

    /// Kani's first counterexample to the checked count: an assignment with
    /// a slot that has no orderable option orders no car, even when the
    /// other slots' product passes u128.
    #[test]
    fn a_slot_with_no_orderable_option_counts_zero() {
        let mut counts = Counts::new([2; 3]);
        let none = vec![(false, false); 2];
        let all = vec![(true, true); 2];
        assert_eq!(
            counts.add(u128::MAX / 2, &[none, all.clone(), all]),
            Some((0, 0))
        );
    }
}

/// Kani checks the car counts on the shipped integer code. `python3
/// tools/verify.py code` runs these harnesses.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// Feed `A` assignments of 2 spinning slots with `O` options each to
    /// `Counts`, with `FREE` ways to pick the obstacles nothing reaches, and
    /// compare every total with a car-by-car count.
    fn matches_enumeration<const A: usize, const O: usize, const FREE: usize>() {
        const S: usize = 2;
        let bits: [[[(bool, bool); O]; S]; A] = kani::any();
        let mut counts = Counts::new([O; S]);
        let mut here = [(0u128, 0u128); A];
        for a in 0..A {
            let slots: Vec<Vec<(bool, bool)>> = bits[a].iter().map(|s| s.to_vec()).collect();
            here[a] = counts.add(FREE as u128, &slots).unwrap();
        }
        let (mut orderable, mut fitting) = (0u32, 0u32);
        let mut per = [[(0u32, 0u32); O]; S];
        for a in 0..A {
            let mut cars = (0u32, 0u32);
            for c0 in 0..O {
                for c1 in 0..O {
                    for _ in 0..FREE {
                        let ok = bits[a][0][c0].0 && bits[a][1][c1].0;
                        let fits = ok && bits[a][0][c0].1 && bits[a][1][c1].1;
                        orderable += ok as u32;
                        fitting += fits as u32;
                        cars.0 += ok as u32;
                        cars.1 += fits as u32;
                        per[0][c0].0 += ok as u32;
                        per[0][c0].1 += fits as u32;
                        per[1][c1].0 += ok as u32;
                        per[1][c1].1 += fits as u32;
                    }
                }
            }
            assert!(here[a] == (cars.0 as u128, cars.1 as u128));
        }
        assert!(counts.orderable == orderable as u128 && counts.fitting == fitting as u128);
        for i in 0..S {
            for o in 0..O {
                assert!(counts.per_option[i][o] == (per[i][o].0 as u128, per[i][o].1 as u128));
            }
        }
    }

    /// The counts equal a car-by-car count for every pattern of orderable
    /// and fitting options over 2 assignments of the obstacles that reach a
    /// wheel, 2 spinning slots of 2 options each and 2 ways to pick the rest.
    #[kani::proof]
    #[kani::unwind(3)]
    fn counts_match_enumeration() {
        matches_enumeration::<2, 2, 2>();
    }

    /// The same over 3 assignments and 2 slots of 3 options: 2^36 patterns.
    #[kani::proof]
    #[kani::unwind(4)]
    fn counts_match_enumeration_wide() {
        matches_enumeration::<3, 3, 1>();
    }

    /// A count is exact or refused, never wrapped. For every u128 number of
    /// ways to pick the free obstacles and every pattern over 3 slots of 2
    /// options, an assignment's orderable cars are that number times each
    /// slot's orderable options, refused only when the product passes u128,
    /// and a second assignment adds to the total exactly, refused only when
    /// the total passes u128.
    #[kani::proof]
    #[kani::unwind(5)]
    fn counts_refuse_rather_than_wrap() {
        let free: u128 = kani::any();
        let bits: [[(bool, bool); 2]; 3] = kani::any();
        let slots: Vec<Vec<(bool, bool)>> = bits.iter().map(|s| s.to_vec()).collect();
        let allowed: u128 = bits
            .iter()
            .map(|s| s.iter().filter(|(ok, _)| *ok).count() as u128)
            .product();
        let mut counts = Counts::new([2; 3]);
        let first = counts.add(free, &slots);
        assert!(first.map(|h| h.0) == free.checked_mul(allowed));
        let second = counts.add(free, &slots);
        match (first, second) {
            (Some(a), Some(b)) => assert!(counts.orderable == a.0 + b.0),
            (Some(a), None) => assert!(a.0.checked_add(a.0).is_none()),
            (None, second) => assert!(second.is_none()),
        }
    }
}
