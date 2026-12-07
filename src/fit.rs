//! Dimensional inspection against a versioned chassis plan, in meters.
use super::*;

const METHOD: &str = "chassis-cylinder-v2";
const GAUGE: &[u8] = include_bytes!("../kit/inspection/metre.glb");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    revision: String,
    scope: String,
    checks: Vec<Check>,
}

#[derive(Deserialize)]
#[serde(tag = "measure", rename_all = "kebab-case", deny_unknown_fields)]
enum Quantity {
    InterfaceRange {
        role: String,
        field: String,
        mate: String,
        minimum: String,
        maximum: String,
    },
    LateralExtent {
        role: String,
    },
    InterfaceDifference {
        role: String,
        field: String,
        mate: String,
        mate_field: String,
    },
    RollingRadius {
        role: String,
    },
    MountDistance {
        role: String,
        datum_m: [f64; 3],
    },
    AxleSpan {
        left: String,
        right: String,
    },
    GroundClearance {
        wheel: String,
        body: String,
    },
    ArchClearance {
        wheel: String,
        body: String,
    },
    AxisError {
        role: String,
        axis: [f64; 3],
    },
    SweptHalfWidth {
        role: String,
        steer_deg: f64,
    },
    SweptHeight {
        role: String,
        travel_m: f64,
    },
}

#[derive(Deserialize)]
struct Check {
    characteristic: String,
    #[serde(flatten)]
    quantity: Quantity,
    min: f64,
    max: f64,
}

#[derive(Deserialize)]
struct Size {
    pivot_m: [f64; 3],
    min_m: [f64; 3],
    max_m: [f64; 3],
    axis: [f64; 3],
    half_width_m: f64,
    radius_m: f64,
    /// Radius the surface sweeps about the axis in the plane through the pivot.
    #[serde(default)]
    swept_m: Option<f64>,
    /// Lowest surface of each other occurrence directly above the pivot.
    #[serde(default)]
    overhead_m: Map<f64>,
}

impl Quantity {
    fn roles(&self) -> Vec<&str> {
        match self {
            Self::InterfaceDifference { role, mate, .. }
            | Self::InterfaceRange { role, mate, .. } => vec![role, mate],
            Self::LateralExtent { role }
            | Self::RollingRadius { role }
            | Self::MountDistance { role, .. }
            | Self::AxisError { role, .. }
            | Self::SweptHalfWidth { role, .. }
            | Self::SweptHeight { role, .. } => vec![role],
            Self::AxleSpan { left, right } => vec![left, right],
            Self::GroundClearance { wheel, body } | Self::ArchClearance { wheel, body } => {
                vec![wheel, body]
            }
        }
    }

    fn value(&self, raw: &Map<Size>, slots: &Value) -> Result<Option<f64>> {
        if self.roles().iter().any(|r| !raw.contains_key(*r)) {
            return Ok(None);
        }
        let v = match self {
            Self::LateralExtent { role } => raw[role].max_m[0] - raw[role].min_m[0],
            Self::InterfaceRange {
                role,
                field,
                mate,
                minimum,
                maximum,
            } => {
                let size = slots[role]["part"]["interface_m"][field].as_f64();
                let limits = &slots[mate]["part"]["interface_m"];
                if let (Some(x), Some(lo), Some(hi)) =
                    (size, limits[minimum].as_f64(), limits[maximum].as_f64())
                {
                    ensure!(lo <= hi, "Inverted supplier interface limits");
                    (x - lo).min(hi - x)
                } else {
                    return Ok(None);
                }
            }
            Self::InterfaceDifference {
                role,
                field,
                mate,
                mate_field,
            } => {
                let a = slots[role]["part"]["interface_m"][field].as_f64();
                let b = slots[mate]["part"]["interface_m"][mate_field].as_f64();
                return Ok(a.zip(b).map(|(x, y)| (x - y).abs()));
            }
            Self::RollingRadius { role } => raw[role].radius_m,
            Self::MountDistance { role, datum_m } => distance(raw[role].pivot_m, *datum_m),
            Self::AxleSpan { left, right } => distance(raw[left].pivot_m, raw[right].pivot_m),
            Self::GroundClearance { wheel, body } => {
                raw[body].min_m[1] - raw[wheel].pivot_m[1] + raw[wheel].radius_m
            }
            // Gap between the top of the rotating tire and the arch directly above its hub;
            // negative where they overlap.
            Self::ArchClearance { wheel, body } => {
                let tire = &raw[wheel];
                match (tire.swept_m, tire.overhead_m.get(body)) {
                    (Some(radius), Some(arch)) => arch - tire.pivot_m[1] - radius,
                    _ => return Ok(None),
                }
            }
            Self::AxisError { role, axis } => {
                let norm = axis.iter().map(|x| x * x).sum::<f64>().sqrt();
                ensure!(norm > 0.0, "Expected a nonzero reference axis");
                let dot = raw[role]
                    .axis
                    .iter()
                    .zip(axis)
                    .map(|(x, y)| x * y)
                    .sum::<f64>()
                    / norm;
                dot.abs().min(1.0).acos().to_degrees()
            }
            Self::SweptHalfWidth { role, steer_deg } => {
                ensure!(
                    (0.0..=90.0).contains(steer_deg),
                    "Steering lock must be between 0 and 90 degrees"
                );
                let wheel = &raw[role];
                let theta = steer_deg
                    .to_radians()
                    .min(wheel.radius_m.atan2(wheel.half_width_m));
                wheel.half_width_m * theta.cos() + wheel.radius_m * theta.sin()
            }
            Self::SweptHeight { role, travel_m } => {
                ensure!(*travel_m >= 0.0, "Expected nonnegative suspension travel");
                raw[role].radius_m + travel_m
            }
        };
        Ok(Some(v))
    }
}
fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        .sqrt()
}

impl Session {
    pub(super) fn inspect_fit(
        &self,
        candidate: &str,
        file: &str,
        reuse: Option<&str>,
    ) -> Result<Value> {
        let bom = self.candidate(candidate)?;
        let plan_json = read_json(&self.local(file)?)?;
        let plan: Plan = serde_json::from_value(plan_json.clone())?;
        self.scope(candidate, &plan.scope)?;
        ensure!(
            !plan.checks.is_empty() && !plan.revision.trim().is_empty(),
            "Missing checks or revision"
        );
        let tool = digest(include_bytes!("../geometry/worker.mjs"));
        let sample = if let Some(id) = reuse {
            let old = self.record("fit-samples", id)?;
            ensure!(
                digest(&encoded(&old)?) == id && old["tool"] == tool && old["method"] == METHOD,
                "Measurement method changed"
            );
            let original =
                self.candidate(old["source"].as_str().context("Missing sample source")?)?;
            for check in &plan.checks {
                for role in check.quantity.roles() {
                    let mount = format!("mount:{role}");
                    crate::refusal::refuse_unless!(
                        old["signatures"][&mount] == bom["file"]["signatures"][&mount],
                        "new-measurement-required",
                        json!({"input": mount}),
                        "New measurement required for {mount}"
                    );
                    let local = format!("part:{role}");
                    let binding = |car: &Value| {
                        car["slots"][role]["id"]
                            .as_str()
                            .map(|id| car["file"]["part_bindings"][id].clone())
                    };
                    // Finishes affect materials only. Identical bound source bytes and
                    // frame preserve the measured vertices even when the swatch changes.
                    crate::refusal::refuse_unless!(
                        old["signatures"][&local] == bom["file"]["signatures"][&local]
                            || binding(&original)
                                .is_some_and(|b| !b.is_null() && Some(b) == binding(&bom)),
                        "new-measurement-required",
                        json!({"input": local}),
                        "New measurement required for {local}"
                    );
                }
            }
            old
        } else {
            self.measure(candidate)?
        };
        let sample_id = digest(&encoded(&sample)?);
        self.save("fit-samples", &sample_id, sample.clone())?;
        let raw: Map<Size> = serde_json::from_value(sample["geometry"]["occurrences"].clone())?;
        let mut findings = Vec::new();
        let mut names = BTreeSet::new();
        for check in &plan.checks {
            ensure!(
                check.min <= check.max
                    && !check.characteristic.is_empty()
                    && names.insert(&check.characteristic),
                "Invalid characteristic or limits"
            );
            let value = check.quantity.value(&raw, &bom["slots"])?;
            let status = match value {
                None => "unmeasured",
                Some(x) if x >= check.min && x <= check.max => "pass",
                Some(_) => "fail",
            };
            findings.push(json!({"characteristic":check.characteristic,"roles":check.quantity.roles(),"value":value,"min":check.min,"max":check.max,"status":status}));
        }
        let status = if findings.iter().any(|x| x["status"] == "fail") {
            "fail"
        } else if findings.iter().any(|x| x["status"] == "unmeasured") {
            "unmeasured"
        } else {
            "pass"
        };
        let plan_id = digest(&encoded(&plan_json)?);
        self.save("fit-plans", &plan_id, plan_json)?;
        let report = json!({"candidate":candidate,"scope":plan.scope,"revision":plan.revision,"plan":plan_id,"sample":sample_id,"status":status,"findings":findings});
        let id = digest(&encoded(&report)?);
        self.save("fit-reports", &id, report.clone())?;
        Ok(json!({"id":id,"report":report,"reused":reuse.is_some()}))
    }
}

impl Session {
    /// Calibrate against the metre gauge, then measure the candidate's GLB.
    pub(super) fn measure(&self, candidate: &str) -> Result<Value> {
        let bom = self.candidate(candidate)?;
        let tool = digest(include_bytes!("../geometry/worker.mjs"));
        let gauge = file_for_gauge()?;
        let control = self.worker_as(
            format!("gauge {}", digest(GAUGE)),
            json!({"measure":gauge.path()}),
            None,
        )?;
        let sizes: Map<Size> = serde_json::from_value(control["occurrences"].clone())?;
        let measured = sizes.get("Gauge").context("Missing calibration gauge")?;
        ensure!(
            (measured.radius_m - 1.0).abs() < 1e-6 && (measured.half_width_m - 1.0).abs() < 1e-6,
            "Metre calibration failed"
        );
        let sha = bom["file"]["sha256"].as_str().context("Missing export")?;
        self.object(sha, &format!("candidate {}", self.display(candidate)))?;
        let raw = self.worker(
            json!({"measure":self.store().join("objects").join(sha)}),
            None,
        )?;
        ensure!(raw["sha256"] == sha, "Measured export digest differs");
        Ok(
            json!({"method":METHOD,"tool":tool,"source":candidate,"calibration":control,"geometry":raw,"signatures":bom["file"]["signatures"]}),
        )
    }
}

fn file_for_gauge() -> Result<tempfile::NamedTempFile> {
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(GAUGE)?;
    Ok(file)
}
