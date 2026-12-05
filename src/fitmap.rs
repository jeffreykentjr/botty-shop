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
    /// Cars with this option that fit.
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
    findings: Vec<FitFinding>,
    options: Vec<OptionRow>,
    /// Exclusions that would make every orderable car fit.
    proposed_exclusions: Vec<Value>,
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
    fn fit_space(&self, catalog: &Catalog, found: &mut Vec<FitFinding>) -> Result<Space> {
        let mut errors = Vec::new();
        let base = self.resolve_assembly(catalog, &catalog.base, false, &mut errors)?;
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
                let alt = self.resolve_assembly(catalog, &selected, false, &mut errors)?;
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
        let mut child = Command::new("node")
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

    pub(super) fn fit_map(&self) -> Result<Value> {
        let catalog = self.catalog()?;
        let mut findings = Vec::new();
        let space = self.fit_space(&catalog, &mut findings)?;
        let (facts, sha) = self.fit_facts(&catalog, &space)?;
        let map = evaluate(&catalog.motion, &space, &facts, findings)?;
        Ok(json!(FitMap {
            facts_sha256: sha,
            method: facts.method.clone(),
            ..map
        }))
    }
}

pub(super) const FIT_WORKER: &[u8] = include_bytes!("../geometry/fit-worker.mjs");

/// Clearance of one spinning option against one obstacle option; NONE when out of reach.
type Table = BTreeMap<(String, String, String, String, String), (f64, Pose)>;

fn evaluate(
    motion: &Map<Motion>,
    space: &Space,
    facts: &Facts,
    mut findings: Vec<FitFinding>,
) -> Result<FitMap> {
    let mut table: Table = BTreeMap::new();
    for (hub, h) in &facts.hubs {
        let _ = h.pivot_m;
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
    // Obstacles that reach any wheel are enumerated together; the rest multiply.
    let reaching: BTreeSet<&str> = table.keys().map(|k| k.3.as_str()).collect();
    let shared: Vec<&Variable> = space
        .obstacles
        .iter()
        .chain(space.spinning.values().flatten())
        .filter(|v| reaching.contains(v.path.as_str()))
        .collect();
    let free: u128 = space
        .obstacles
        .iter()
        .filter(|v| !reaching.contains(v.path.as_str()))
        .map(|v| v.options.len() as u128)
        .product();
    let assignments: u128 = shared.iter().map(|v| v.options.len() as u128).product();
    ensure!(
        assignments <= 1_000_000,
        "{assignments} combinations of parts reach the wheels; the fit map stops at a million"
    );
    let orderable: u128 = space
        .obstacles
        .iter()
        .chain(space.spinning.values().flatten())
        .map(|v| v.options.len() as u128)
        .product();

    // clearance of spinning option y at (hub, path) against an assignment of shared obstacles
    let against = |hub: &str, path: &str, part: &str, a: &BTreeMap<&str, &str>| -> f64 {
        let mut best = NONE;
        for (obstacle, choice) in a {
            if obstacle.starts_with(&format!("{hub}__")) {
                continue;
            }
            if let Some((c, _)) = table.get(&(
                hub.into(),
                path.into(),
                part.into(),
                (*obstacle).into(),
                (*choice).into(),
            )) {
                best = best.min(*c);
            }
        }
        best
    };

    let mut fitting: u128 = 0;
    let mut option_cars: BTreeMap<(String, String), u128> = BTreeMap::new();
    let mut option_best: BTreeMap<(String, String), (f64, Map<String>)> = BTreeMap::new();
    let mut global: (f64, Map<String>) = (f64::NEG_INFINITY, Map::new());
    let mut index = vec![0usize; shared.len()];
    loop {
        let a: BTreeMap<&str, &str> = shared
            .iter()
            .zip(&index)
            .map(|(v, &i)| (v.path.as_str(), v.options[i].as_str()))
            .collect();
        // A shared variable that is itself a spinning occurrence is fixed by the assignment.
        let mut hub_counts: Map<u128> = Map::new();
        let mut per_path: BTreeMap<(String, String), (u128, f64, String)> = BTreeMap::new();
        let mut bottleneck = NONE;
        let mut best_choice: Map<String> = Map::new();
        for (hub, vars) in &space.spinning {
            let limit = motion[hub].min_clearance_m;
            let mut count: u128 = 1;
            for v in vars {
                let candidates: Vec<&String> = match a.get(v.path.as_str()) {
                    Some(fixed) => v.options.iter().filter(|o| o.as_str() == *fixed).collect(),
                    None => v.options.iter().collect(),
                };
                let mut n = 0u128;
                let (mut top, mut top_part) = (f64::NEG_INFINITY, String::new());
                for o in candidates {
                    let c = against(hub, &v.path, o, &a);
                    if c >= limit {
                        n += 1;
                    }
                    if c > top {
                        top = c;
                        top_part = o.clone();
                    }
                }
                count *= n;
                per_path.insert((hub.clone(), v.path.clone()), (n, top, top_part.clone()));
                bottleneck = bottleneck.min(top);
                // Witnesses stay as close to the base car as they can.
                let base = &space.base[&v.path];
                let keep = a.get(v.path.as_str()).is_none_or(|f| f == base)
                    && against(hub, &v.path, base, &a) >= limit;
                best_choice.insert(v.path.clone(), if keep { base.clone() } else { top_part });
            }
            hub_counts.insert(hub.clone(), count);
        }
        let cars: u128 = hub_counts.values().product::<u128>() * free;
        fitting += cars;
        for (path, choice) in &a {
            *option_cars
                .entry(((*path).into(), (*choice).into()))
                .or_default() += cars;
        }
        // Spinning options: fix one, the rest of the car varies freely.
        for (hub, vars) in &space.spinning {
            let limit = motion[hub].min_clearance_m;
            for v in vars {
                if a.contains_key(v.path.as_str()) {
                    continue;
                }
                let others: u128 = hub_counts
                    .iter()
                    .filter(|(h, _)| *h != hub)
                    .map(|(_, c)| *c)
                    .product::<u128>()
                    * vars
                        .iter()
                        .filter(|w| w.path != v.path)
                        .map(|w| per_path[&(hub.clone(), w.path.clone())].0)
                        .product::<u128>()
                    * free;
                for o in &v.options {
                    let c = against(hub, &v.path, o, &a);
                    if c >= limit {
                        *option_cars.entry((v.path.clone(), o.clone())).or_default() += others;
                    }
                    // Best car with this option: everything else at its best.
                    let rest = space
                        .spinning
                        .iter()
                        .flat_map(|(h, ws)| ws.iter().map(move |w| (h, w)))
                        .filter(|(_, w)| w.path != v.path)
                        .map(|(h, w)| per_path[&(h.clone(), w.path.clone())].1)
                        .fold(NONE, f64::min);
                    let value = c.min(rest);
                    let entry = option_best
                        .entry((v.path.clone(), o.clone()))
                        .or_insert((f64::NEG_INFINITY, Map::new()));
                    if value > entry.0 {
                        let mut w = best_choice.clone();
                        w.insert(v.path.clone(), o.clone());
                        for (p, c) in &a {
                            w.insert((*p).into(), (*c).into());
                        }
                        *entry = (value, w);
                    }
                }
            }
        }
        if bottleneck > global.0 {
            let mut w = best_choice.clone();
            for (p, c) in &a {
                w.insert((*p).into(), (*c).into());
            }
            global = (bottleneck, w);
        }
        for (path, choice) in &a {
            let entry = option_best
                .entry(((*path).into(), (*choice).into()))
                .or_insert((f64::NEG_INFINITY, Map::new()));
            if bottleneck > entry.0 {
                let mut w = best_choice.clone();
                for (p, c) in &a {
                    w.insert((*p).into(), (*c).into());
                }
                *entry = (bottleneck, w);
            }
        }
        // next assignment
        let mut k = 0;
        loop {
            if k == index.len() {
                break;
            }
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

    // Base car.
    let base_a: BTreeMap<&str, &str> = shared
        .iter()
        .map(|v| (v.path.as_str(), space.base[&v.path].as_str()))
        .collect();
    let mut base_fits = true;
    for (hub, vars) in &space.spinning {
        for v in vars {
            let part = &space.base[&v.path];
            let c = against(hub, &v.path, part, &base_a);
            if c < motion[hub].min_clearance_m {
                base_fits = false;
                let worst = table
                    .iter()
                    .filter(|((h, p, y, o, x), _)| {
                        h == hub
                            && p == &v.path
                            && y == part
                            && base_a.get(o.as_str()) == Some(&x.as_str())
                    })
                    .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
                    .map(|(k, _)| k.4.clone())
                    .unwrap_or_default();
                findings.push(FitFinding::BaseClash {
                    hub: hub.clone(),
                    path: v.path.clone(),
                    part: part.clone(),
                    against: worst,
                    clearance_mm: mm(c),
                });
            }
        }
    }

    // Every overlapping pair, worst first.
    let mut clashes: Vec<_> = table
        .iter()
        .filter(|(k, (c, _))| *c < motion[&k.0].min_clearance_m)
        .collect();
    clashes.sort_by(|a, b| a.1.0.total_cmp(&b.1.0).then(a.0.cmp(b.0)));
    let mut proposed = Vec::new();
    for ((hub, path, part, obstacle, against), (c, at)) in &clashes {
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
        proposed.push(json!({"when": {obstacle: against}, "excludes": {path: part}}));
    }
    proposed.sort_by_key(|v| v.to_string());
    proposed.dedup();

    let mut options = Vec::new();
    for v in space
        .obstacles
        .iter()
        .chain(space.spinning.values().flatten())
    {
        for o in &v.options {
            let key = (v.path.clone(), o.clone());
            let cars = if reaching.contains(v.path.as_str())
                || space.spinning.values().flatten().any(|w| w.path == v.path)
            {
                option_cars.get(&key).copied().unwrap_or(0)
            } else {
                fitting / v.options.len() as u128
            };
            let (best, witness) = option_best.get(&key).cloned().unwrap_or_else(|| {
                // Options that never reach a wheel ride along with the best car.
                let mut w = global.1.clone();
                w.insert(v.path.clone(), o.clone());
                (global.0, w)
            });
            let witness = witness
                .into_iter()
                .filter(|(p, c)| space.base.get(p) != Some(c))
                .collect();
            let row = OptionRow {
                path: v.path.clone(),
                part: o.clone(),
                fits: cars > 0,
                cars: cars.to_string(),
                best_clearance_mm: best.is_finite().then(|| mm(best)),
                witness,
            };
            if cars == 0 {
                findings.push(FitFinding::DeadOption {
                    path: row.path.clone(),
                    part: row.part.clone(),
                    best_clearance_mm: mm(best),
                });
            }
            options.push(row);
        }
    }
    Ok(FitMap {
        motion: motion.clone(),
        method: Value::Null,
        facts_sha256: String::new(),
        orderable: orderable.to_string(),
        fitting: fitting.to_string(),
        base_fits,
        findings,
        options,
        proposed_exclusions: proposed,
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
            let map = evaluate(&motion, &space, &facts, Vec::new()).unwrap();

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
            let mut per: BTreeMap<(String, String), u128> = BTreeMap::new();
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
                let fits = worst >= 0.0;
                if fits {
                    total += 1;
                }
                for (p, c) in &car {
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
            for row in &map.options {
                let key = (row.path.clone(), row.part.clone());
                assert_eq!(
                    row.cars,
                    per.get(&key).copied().unwrap_or(0).to_string(),
                    "seed {seed} {key:?}"
                );
                let b = best[&key];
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
}
