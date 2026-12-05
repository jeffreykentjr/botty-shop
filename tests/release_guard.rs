use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
    sync::OnceLock,
};

/// A keys directory outside every project, shared by the tests, with a key
/// for each signer they use.
fn keys() -> &'static Path {
    static KEYS: OnceLock<tempfile::TempDir> = OnceLock::new();
    KEYS.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let made = Command::new(env!("CARGO_BIN_EXE_botty-shop"))
            .env("BOTTY_SHOP_KEYS", dir.path())
            .args(["key", "new", "maker", "inspector", "reviewer"])
            .output()
            .unwrap();
        assert!(made.status.success());
        dir
    })
    .path()
}

/// Run one command. Commands without an author sign as `maker`.
fn run(project: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_botty-shop"))
        .env("BOTTY_SHOP_KEYS", keys())
        .env("BOTTY_SHOP_SIGNER", "maker")
        .arg("--project")
        .arg(project)
        .arg("--json")
        .args(args)
        .output()
        .unwrap()
}

/// A refused operation's error object, after checking its code.
fn fail(project: &Path, args: &[&str], code: &str) -> Value {
    let out = run(project, args);
    assert!(!out.status.success(), "{args:?} succeeded");
    let error: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(error["code"], code, "{args:?}: {error}");
    error
}

/// The requirements a release-blocked error names: open decisions' scopes and
/// missing requirements.
fn blocked_scopes(error: &Value) -> BTreeSet<String> {
    let mut scopes: BTreeSet<String> = error["missing"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect();
    for b in error["blocking"].as_array().unwrap() {
        scopes.insert(b["scope"].as_str().unwrap().to_owned());
    }
    scopes
}

fn ok(project: &Path, args: &[&str]) -> Value {
    let out = run(project, args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Install the starter kit, signed by `maker`, and trust the inspector and
/// reviewer.
fn init(project: &Path) {
    ok(project, &["init"]);
    ok(project, &["trust", "inspector", "--role", "inspector"]);
    ok(project, &["trust", "reviewer", "--role", "reviewer"]);
}

fn propose(project: &Path) -> String {
    init(project);
    ok(project, &["propose", "street"])["candidate"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Record one accepted observation for a scope and return the observation ID.
fn accept(project: &Path, candidate: &str, scope: &str) -> String {
    let observation = ok(
        project,
        &["evidence", candidate, scope, "inspector", "Inspected"],
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        project,
        &[
            "decide",
            candidate,
            scope,
            "reviewer",
            "accept",
            "Meets the requirement",
            "--support",
            &observation,
        ],
    );
    observation
}

/// Every inspection the starter policy requires, read from the installed catalog.
fn required_scopes(project: &Path) -> BTreeSet<String> {
    let catalog: Value =
        serde_json::from_slice(&std::fs::read(project.join("botty.json")).unwrap()).unwrap();
    let policy = &catalog["policy"];
    let mut scopes: BTreeSet<String> = policy["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect();
    if let Some(requirements) = policy["requirements"].as_object() {
        scopes.extend(requirements.keys().cloned());
    }
    scopes
}

#[test]
fn missing_required_inspection_refutes_publication() {
    let project = tempfile::tempdir().unwrap();
    let candidate = propose(project.path());
    let early = fail(
        project.path(),
        &["publish", &candidate, "street-v1"],
        "release-blocked",
    );
    assert!(blocked_scopes(&early).contains("WheelFL.fit"), "{early}");
    assert!(
        !project
            .path()
            .join(".botty-shop/exports/street-v1.glb")
            .exists()
    );
}

/// Each requirement must matter on its own: withholding or withdrawing just its
/// accepted evidence refuses publication and names that requirement alone.
#[test]
fn every_required_inspection_bites() {
    let probe = tempfile::tempdir().unwrap();
    propose(probe.path());
    let scopes = required_scopes(probe.path());
    assert!(scopes.len() >= 2, "{scopes:?}");

    for withheld in &scopes {
        for withdraw in [false, true] {
            let project = tempfile::tempdir().unwrap();
            let p = project.path();
            let candidate = propose(p);
            for scope in &scopes {
                if scope != withheld {
                    accept(p, &candidate, scope);
                } else if withdraw {
                    let observation = accept(p, &candidate, scope);
                    ok(
                        p,
                        &["withdraw", &observation, "inspector", "Setup was wrong"],
                    );
                }
            }
            let refused = fail(p, &["publish", &candidate, "street-v1"], "release-blocked");
            let named = blocked_scopes(&refused);
            assert_eq!(
                named,
                BTreeSet::from([withheld.to_owned()]),
                "withdraw={withdraw}: {refused}"
            );
            assert!(!p.join(".botty-shop/exports/street-v1.glb").exists());
        }
    }

    // The control: the same evidence for every requirement publishes.
    let project = tempfile::tempdir().unwrap();
    let candidate = propose(project.path());
    for scope in &scopes {
        accept(project.path(), &candidate, scope);
    }
    let release = ok(project.path(), &["publish", &candidate, "street-v1"]);
    assert_eq!(release["edition"], "street-v1");
}

fn codes(report: &Value) -> Vec<(String, String)> {
    report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["code"].as_str().unwrap().to_owned(),
                v["path"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn preflight_reports_every_violation_with_codes() {
    let project = tempfile::tempdir().unwrap();
    let p = project.path();
    init(p);
    let args = [
        "check",
        "rally",
        "--set",
        "Front=wheel.fl@1",
        "--set",
        "WheelRR=missing@1",
        "--set",
        "no-separator",
        "--mount",
        "Spoiler=0,0,0",
        "--mount",
        "WheelFL=0,NaN,0",
        "--finish",
        "chrome",
        "--preserve",
        "Body",
    ];
    let out = run(p, &args);
    assert_eq!(out.status.code(), Some(1));
    let expected = [
        ("malformed-argument", "--set no-separator"),
        ("unknown-part", "WheelRR"),
        ("kind-mismatch", "Front"),
        ("unknown-mount", "Spoiler"),
        ("non-finite", "WheelFL"),
        ("unknown-finish", "finishes.chrome"),
        ("preserve-without-baseline", "--preserve"),
    ]
    .map(|(c, p)| (c.to_owned(), p.to_owned()));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        codes(&report).into_iter().collect::<BTreeSet<_>>(),
        expected.iter().cloned().collect()
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    for (code, path) in &expected {
        assert!(stderr.contains(&format!("[{code}] {path}")), "{stderr}");
    }

    // The stdio tools return the same report as structured content.
    let mut arguments = json!({"trim":"rally","set":["Front=wheel.fl@1","WheelRR=missing@1","no-separator"],
        "mount":["Spoiler=0,0,0","WheelFL=0,NaN,0"],"finish":"chrome","preserve":["Body"]});
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":"check","arguments":arguments.take()}});
    let mut child = Command::new(env!("CARGO_BIN_EXE_botty-shop"))
        .arg("--project")
        .arg(p)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let reply: Value = serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap();
    let result = &reply["result"];
    assert_eq!(result["isError"], true);
    assert_eq!(codes(&result["structuredContent"]), codes(&report));

    // A stale source pin and an unsupported schema are reported by code as well.
    let catalog_path = p.join("botty.json");
    let original = std::fs::read(&catalog_path).unwrap();
    let mut catalog: Value = serde_json::from_slice(&original).unwrap();
    catalog["pins"]["parts/street-v1.glb"] = json!("0".repeat(64));
    std::fs::write(&catalog_path, catalog.to_string()).unwrap();
    let stale: Value = serde_json::from_slice(&run(p, &["check", "street"]).stdout).unwrap();
    assert_eq!(
        codes(&stale),
        [(
            "stale-pin".to_owned(),
            "pins.parts/street-v1.glb".to_owned()
        )]
    );
    catalog["schema_version"] = json!(9);
    std::fs::write(&catalog_path, catalog.to_string()).unwrap();
    let version: Value = serde_json::from_slice(&run(p, &["check", "street"]).stdout).unwrap();
    assert_eq!(
        codes(&version),
        [("unsupported-schema".to_owned(), "botty.json".to_owned())]
    );
    std::fs::write(&catalog_path, original).unwrap();
    ok(p, &["check", "street"]);
}

fn set(value: &Value) -> BTreeSet<String> {
    value["set"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g.as_str().unwrap().to_owned())
        .collect()
}

/// `Allowed` from models/Release.tla, read from one trace state.
fn allowed(state: &Value) -> bool {
    let cited = set(&state["cited"]);
    let live = !cited.is_subset(&set(&state["withdrawn"]));
    let ruling = state["ruling"].as_str().unwrap();
    ruling != "reject"
        && (cited.is_empty() || live)
        && (state["required"] == false || (ruling == "accept" && live))
}

/// The model's `Policy` action: require car.engine, or nothing.
fn set_policy(project: &Path, required: bool) {
    let engine = if required { "--require" } else { "--unrequire" };
    let policy = ok(
        project,
        &["policy", engine, "car.engine", "--unrequire", "WheelFL.fit"],
    );
    let expected: &[&str] = if required { &["car.engine"] } else { &[] };
    assert_eq!(policy["required"], json!(expected));
}

/// Replay the weakened model's counterexample against the real service. Each
/// TLA+ action becomes the CLI call it abstracts; the one requirement is
/// `car.engine` and grounds become observations of it. Every Publish must
/// succeed exactly when `Allowed` holds, so the step that broke `Safe` in the
/// weakened model is refused here.
#[test]
fn weakened_model_counterexample_is_refused() {
    let design: Value = serde_json::from_slice(
        &std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("evidence/verification/design.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let receipt = &design["Release"]["without_guard"];
    assert_eq!(receipt["verdict"], "fails");
    assert_eq!(receipt["trace"]["ending"]["name"], "Safe");
    let states = receipt["trace"]["states"].as_array().unwrap();
    let project = tempfile::tempdir().unwrap();
    let p = project.path();
    init(p);
    set_policy(p, states[0]["values"]["required"] == true);

    let mut candidate = String::new();
    let mut grounds = std::collections::BTreeMap::<String, String>::new();
    let mut ruling: Option<String> = None;
    let mut refusals = 0;
    for (step, pair) in states.windows(2).enumerate() {
        let (before, after) = (&pair[0]["values"], &pair[1]["values"]);
        let action = pair[1]["action"]["name"].as_str().unwrap();
        match action {
            "Propose" => {
                candidate = ok(p, &["propose", "street"])["candidate"]
                    .as_str()
                    .unwrap()
                    .to_owned();
            }
            "Inspect" => {
                for g in set(&after["observed"]).difference(&set(&before["observed"])) {
                    let id = ok(p, &["evidence", &candidate, "car.engine", "inspector", g])["id"]
                        .as_str()
                        .unwrap()
                        .to_owned();
                    grounds.insert(g.clone(), id);
                }
            }
            "Decide" => {
                let mut args = vec![
                    "decide".to_owned(),
                    candidate.clone(),
                    "car.engine".into(),
                    "reviewer".into(),
                    after["ruling"].as_str().unwrap().into(),
                    "Replayed decision".into(),
                ];
                for g in set(&after["cited"]) {
                    args.extend(["--support".into(), grounds[&g].clone()]);
                }
                if let Some(old) = &ruling {
                    args.extend(["--supersedes".into(), old.clone()]);
                }
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                ruling = Some(ok(p, &args)["id"].as_str().unwrap().to_owned());
            }
            "Withdraw" => {
                for g in set(&after["withdrawn"]).difference(&set(&before["withdrawn"])) {
                    ok(p, &["withdraw", &grounds[g], "inspector", "Replayed"]);
                }
            }
            "Reopen" => {
                if let Some(old) = ruling.take() {
                    ok(p, &["withdraw", &old, "reviewer", "Reopened"]);
                }
            }
            "Policy" => set_policy(p, after["required"] == true),
            "Publish" => {
                let edition = format!("replay-{step}");
                let out = run(p, &["publish", &candidate, &edition]);
                let result: Value = serde_json::from_slice(&out.stdout).unwrap();
                assert_eq!(
                    out.status.success(),
                    allowed(before),
                    "step {step}: {result}"
                );
                if !out.status.success() {
                    refusals += 1;
                    assert_eq!(result["code"], "release-blocked");
                    assert!(blocked_scopes(&result).contains("car.engine"), "{result}");
                    let glb = format!(".botty-shop/exports/{edition}.glb");
                    assert!(!p.join(glb).exists());
                }
            }
            other => panic!("unmapped model action {other}"),
        }
    }
    let last = &states.last().unwrap()["action"]["name"];
    assert_eq!(last, "Publish");
    assert_eq!(refusals, 1);
}

/// With two cited observations, withdrawing either one leaves the decision
/// standing; once one is gone, the survivor is the one that would flip it.
#[test]
fn why_reports_live_support_and_what_a_withdrawal_flips() {
    let project = tempfile::tempdir().unwrap();
    let p = project.path();
    let candidate = propose(p);
    set_policy(p, true);
    let mut seen = Vec::new();
    for note in ["First capture", "Second capture"] {
        seen.push(
            ok(
                p,
                &["evidence", &candidate, "car.engine", "inspector", note],
            )["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    ok(
        p,
        &[
            "decide",
            &candidate,
            "car.engine",
            "reviewer",
            "accept",
            "Both captures run",
            "--support",
            &seen[0],
            "--support",
            &seen[1],
        ],
    );
    let why = ok(p, &["why", &candidate, "car.engine"]);
    assert_eq!(why["covered"], true);
    assert_eq!(why["evidence_gate_open"], true);
    let decision = &why["decisions"][0];
    assert_eq!(decision["live_support"].as_array().unwrap().len(), 2);
    for cited in decision["cited"].as_array().unwrap() {
        assert_eq!(cited["if_withdrawn"]["decisions"], json!([]));
        assert_eq!(cited["if_withdrawn"]["evidence_gate_open"], true);
    }

    ok(p, &["withdraw", &seen[0], "inspector", "Wrong build"]);
    let why = ok(p, &["why", &candidate, "car.engine"]);
    let decision = &why["decisions"][0];
    assert_eq!(decision["status"], "accept");
    assert_eq!(decision["live_support"], json!([seen[1]]));
    let survivor = &decision["cited"][1];
    assert_eq!(
        survivor["if_withdrawn"]["decisions"][0]["to"],
        "needs-review"
    );
    assert_eq!(survivor["if_withdrawn"]["evidence_gate_open"], false);
    assert_eq!(decision["cited"][0]["if_withdrawn"], Value::Null);
}

/// `trace` exports the ledger as steps of models/Release.tla: a superseding
/// decision is a second `Decide`, the release a `Publish` that freezes the
/// accepted live evidence, a withdrawn decision `Reopen`, and a withdrawal
/// that reaches an interpreted observation one `Withdraw` per ground.
#[test]
fn trace_exports_each_recorded_action() {
    let project = tempfile::tempdir().unwrap();
    let p = project.path();
    let candidate = propose(p);
    set_policy(p, true);
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let engine = |args: &[&str]| {
        let mut all = vec![args[0], candidate.as_str(), "car.engine"];
        all.extend(&args[1..]);
        id(ok(p, &all))
    };
    let capture = engine(&["evidence", "inspector", "Bench capture"]);
    let reading = engine(&[
        "evidence",
        "inspector",
        "Idle reading",
        "--source-observation",
        &capture,
    ]);
    let early = engine(&[
        "decide",
        "reviewer",
        "reject",
        "Too early",
        "--support",
        &capture,
    ]);
    let accepted = engine(&[
        "decide",
        "reviewer",
        "accept",
        "Runs",
        "--support",
        &reading,
        "--supersedes",
        &early,
    ]);
    ok(p, &["publish", &candidate, "street-v1"]);
    ok(p, &["withdraw", &accepted, "reviewer", "Reopened"]);
    ok(p, &["withdraw", &capture, "inspector", "Wrong build"]);

    let trace = ok(p, &["trace", &candidate, "car.engine"]);
    let states = trace["states"].as_array().unwrap();
    let actions: Vec<_> = states[1..]
        .iter()
        .map(|s| s["action"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        actions,
        [
            "Propose", "Inspect", "Inspect", "Decide", "Decide", "Publish", "Reopen", "Withdraw",
            "Withdraw"
        ]
    );
    assert!(allowed(&states[5]["values"]));
    assert_eq!(
        states[6]["values"]["frozen"]["record"],
        json!({"claimed": true, "decision": "accept", "evidence": true, "policy": true})
    );
    assert_eq!(
        set(&states[8]["values"]["withdrawn"]),
        ["a".to_owned()].into()
    );
    assert_eq!(set(&states[9]["values"]["withdrawn"]).len(), 2);

    // A requirement the policy does not gate starts by dropping it.
    let ungated = ok(p, &["trace", &candidate, "WheelFL.fit"]);
    let actions: Vec<_> = ungated["states"].as_array().unwrap()[1..]
        .iter()
        .map(|s| s["action"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["Policy", "Propose", "Publish"]);

    // tools/verify.py validates both traces with `dive validate-trace`.
    if let Some(directory) = std::env::var_os("BOTTY_SHOP_TRACES") {
        let directory = Path::new(&directory);
        for (requirement, trace) in [("car.engine", &trace), ("WheelFL.fit", &ungated)] {
            let path = directory.join(format!("{requirement}.json"));
            std::fs::write(path, trace.to_string()).unwrap();
        }
    }
}
