//! The command-line and MCP surface: help text, tool schemas and the typed
//! refusals a newcomer meets first (no project, no catalog, no Node, an
//! unknown tool, a clone without stored objects or LFS files).
use botty_shop::{Action, WRITES};
use clap::Subcommand;
use serde_json::{Value, json};
use std::{
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_botty-shop"))
}

/// Run the CLI on `project` with `--json` and these arguments.
fn cli(keys: &Path, project: &Path, args: &[&str]) -> Output {
    bin()
        .env("BOTTY_SHOP_KEYS", keys)
        .env("BOTTY_SHOP_SIGNER", "maker")
        .arg("--project")
        .arg(project)
        .arg("--json")
        .args(args)
        .output()
        .unwrap()
}

/// The failure object `--json` printed, after requiring the command failed.
fn refused(out: &Output) -> Value {
    assert!(!out.status.success(), "succeeded");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Send JSON-RPC messages to `mcp` on `project` and return its replies and stderr.
fn mcp(project: &Path, messages: &[Value]) -> (Vec<Value>, String) {
    let mut child = bin()
        .arg("--project")
        .arg(project)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for message in messages {
        writeln!(stdin, "{message}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let replies = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    (replies, String::from_utf8(out.stderr).unwrap())
}

fn call(id: u64, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
        "params":{"name":name,"arguments":arguments}})
}

fn entries(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn tools_list_stays_small_and_self_contained() {
    let dir = tempfile::tempdir().unwrap();
    let (replies, _) = mcp(
        dir.path(),
        &[json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})],
    );
    let bytes = replies[0].to_string().len();
    assert!(bytes < 64 * 1024, "tools/list is {bytes} bytes");
    let tools = replies[0]["result"]["tools"].as_array().unwrap();
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let input = &tool["inputSchema"];
        // Every reference resolves inside the tool's own schema.
        let text = input.to_string();
        for reference in text.split("\"$ref\":\"").skip(1) {
            let target = &reference[..reference.find('"').unwrap()];
            assert!(
                input.pointer(target.trim_start_matches('#')).is_some(),
                "{name}: {target} does not resolve"
            );
        }
        // Every input says what it takes.
        for (field, schema) in input["properties"].as_object().unwrap() {
            assert!(
                schema["description"]
                    .as_str()
                    .is_some_and(|d| !d.is_empty()),
                "{name}.{field} has no description"
            );
        }
        let annotations = &tool["annotations"];
        if WRITES.contains(&name) {
            assert_eq!(annotations["readOnlyHint"], false, "{name}");
            assert_eq!(annotations["destructiveHint"], false, "{name}");
        } else {
            assert_eq!(annotations["readOnlyHint"], true, "{name}");
        }
    }
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    for write in WRITES {
        assert!(names.contains(write), "{write} is not a tool");
    }
    for read in ["list", "show", "why", "check", "verify", "schema"] {
        assert!(!WRITES.contains(&read), "{read}");
    }
}

#[test]
fn initialize_explains_the_workflow_and_signing() {
    let dir = tempfile::tempdir().unwrap();
    let (replies, _) = mcp(
        dir.path(),
        &[json!({"jsonrpc":"2.0","id":1,"method":"initialize",
            "params":{"protocolVersion":"2025-06-18"}})],
    );
    let instructions = replies[0]["result"]["instructions"].as_str().unwrap();
    for needle in [
        "propose",
        "publish",
        "CANDIDATE/LABEL",
        "BOTTY_SHOP_SIGNER",
        "botty-shop key new NAME",
        "trust",
    ] {
        assert!(instructions.contains(needle), "missing {needle}");
    }
}

#[test]
fn unknown_tools_and_bad_arguments_name_the_problem() {
    let dir = tempfile::tempdir().unwrap();
    let (replies, _) = mcp(
        dir.path(),
        &[
            call(1, "chek", json!({})),
            call(2, "check", json!({"trimm": "rally"})),
            call(3, "show", json!({"handle": "x", "fields": "oops"})),
        ],
    );
    assert_eq!(replies[0]["error"]["code"], -32602);
    assert_eq!(
        replies[0]["error"]["message"],
        "Unknown tool: chek; did you mean check?"
    );
    assert_eq!(replies[1]["error"]["code"], -32602);
    let message = replies[1]["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("Invalid arguments for check: unknown field `trimm`"),
        "{message}"
    );
    let message = replies[2]["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("Invalid arguments for show:"),
        "{message}"
    );
}

#[test]
fn a_read_without_a_catalog_is_refused_and_leaves_the_directory_empty() {
    let keys = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    for args in [
        &["list", "candidates"][..],
        &["log"],
        &["verify"],
        &["propose", "street"],
    ] {
        let failure = refused(&cli(keys.path(), dir.path(), args));
        assert_eq!(failure["code"], "no-catalog", "{args:?}");
    }
    assert!(entries(dir.path()).is_empty(), "{:?}", entries(dir.path()));

    // The MCP server says so once on startup, still serves, and refuses
    // each call the same way.
    let (replies, stderr) = mcp(dir.path(), &[call(1, "log", json!({}))]);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.contains("no botty.json"), "{stderr}");
    assert_eq!(replies[0]["result"]["isError"], true);
    assert_eq!(
        replies[0]["result"]["structuredContent"]["code"],
        "no-catalog"
    );
    assert!(entries(dir.path()).is_empty(), "{:?}", entries(dir.path()));

    // schema needs no project.
    assert!(cli(keys.path(), dir.path(), &["schema"]).status.success());
    assert!(entries(dir.path()).is_empty(), "{:?}", entries(dir.path()));
}

#[test]
fn a_missing_project_directory_is_refused_and_not_created() {
    let keys = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("my-garage");
    let failure = refused(&cli(keys.path(), &missing, &["list", "candidates"]));
    assert_eq!(failure["code"], "project-not-found");
    assert!(!missing.exists());

    // init is the one command that creates it.
    assert!(
        cli(keys.path(), dir.path(), &["key", "new", "maker"])
            .status
            .success()
    );
    let out = cli(keys.path(), &missing, &["init"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(missing.join("botty.json").is_file());
}

/// A directory whose only `node` prints `version`, or an empty one.
fn fake_node(dir: &Path, version: Option<&str>) -> std::path::PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    if let Some(version) = version {
        let node = bin.join("node");
        std::fs::write(&node, format!("#!/bin/sh\necho {version}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    bin
}

#[test]
fn composing_without_a_supported_node_is_refused() {
    let keys = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("shop");
    assert!(
        cli(keys.path(), dir.path(), &["key", "new", "maker"])
            .status
            .success()
    );
    assert!(cli(keys.path(), &project, &["init"]).status.success());
    let with_path = |path: &Path, args: &[&str]| {
        bin()
            .env("BOTTY_SHOP_KEYS", keys.path())
            .env("BOTTY_SHOP_SIGNER", "maker")
            .env("PATH", path)
            .arg("--project")
            .arg(&project)
            .arg("--json")
            .args(args)
            .output()
            .unwrap()
    };

    let none = fake_node(&dir.path().join("none"), None);
    for args in [&["check", "street"][..], &["propose", "street"]] {
        let failure = refused(&with_path(&none, args));
        assert_eq!(failure["code"], "node-not-found", "{args:?}");
    }

    let old = fake_node(&dir.path().join("old"), Some("v22.11.0"));
    let failure = refused(&with_path(&old, &["check", "street"]));
    assert_eq!(failure["code"], "node-too-old");
    assert_eq!(failure["found"], "v22.11.0");
    assert_eq!(failure["required"], "22.12");

    // Nothing was proposed.
    let listed = cli(keys.path(), &project, &["list", "candidates"]);
    let rows: Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(rows, json!([]));
}

/// A copy of a project without its stored objects, as a clone that never
/// committed `.botty-shop/objects` holds it, and one whose part files are
/// unfetched Git LFS pointers.
#[test]
fn missing_objects_and_lfs_pointers_are_refused_by_name() {
    let keys = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("shop");
    assert!(
        cli(keys.path(), dir.path(), &["key", "new", "maker"])
            .status
            .success()
    );
    assert!(cli(keys.path(), &project, &["init"]).status.success());
    let out = cli(keys.path(), &project, &["propose", "street", "--name", "s"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let proposed: Value = serde_json::from_slice(&out.stdout).unwrap();
    let sha = proposed["bom"]["file"]["sha256"]
        .as_str()
        .unwrap()
        .to_owned();

    let objects = project.join(".botty-shop").join("objects");
    std::fs::remove_dir_all(&objects).unwrap();
    let failure = refused(&cli(keys.path(), &project, &["stage", "s"]));
    assert_eq!(failure["code"], "missing-object");
    assert_eq!(failure["sha256"], sha.as_str());
    assert_eq!(failure["record"], "candidate s");
    assert_eq!(failure["path"], format!(".botty-shop/objects/{sha}"));
    let (replies, _) = mcp(&project, &[call(1, "stage", json!({"candidate": "s"}))]);
    assert_eq!(
        replies[0]["result"]["structuredContent"]["code"],
        "missing-object"
    );

    let part = project.join("parts").join("street-v1.glb");
    std::fs::write(
        &part,
        "version https://git-lfs.github.com/spec/v1\n\
         oid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\n\
         size 12345\n",
    )
    .unwrap();
    for args in [
        &["check", "street"][..],
        &["propose", "street"],
        &["fit-map"],
    ] {
        let failure = refused(&cli(keys.path(), &project, args));
        assert_eq!(failure["code"], "lfs-pointer", "{args:?}");
        assert_eq!(failure["file"], "parts/street-v1.glb", "{args:?}");
        assert!(
            failure["message"]
                .as_str()
                .unwrap()
                .contains("git lfs pull"),
            "{failure}"
        );
    }
    let (replies, _) = mcp(&project, &[call(1, "check", json!({"trim": "street"}))]);
    assert_eq!(
        replies[0]["result"]["structuredContent"]["code"],
        "lfs-pointer"
    );
}

#[test]
fn every_argument_has_help() {
    let command = Action::augment_subcommands(clap::Command::new("botty-shop"));
    for sub in command.get_subcommands() {
        assert!(sub.get_about().is_some(), "{} has no about", sub.get_name());
        for arg in sub.get_arguments() {
            let id = arg.get_id().as_str();
            if id == "help" || id == "version" {
                continue;
            }
            assert!(
                arg.get_help().is_some(),
                "{} {id} has no help",
                sub.get_name()
            );
        }
    }
}

#[test]
fn top_level_help_starts_a_newcomer() {
    let out = bin().arg("--help").output().unwrap();
    let help = String::from_utf8(out.stdout).unwrap();
    for needle in [
        "Global options:",
        "Quickstart:",
        "botty-shop key new maker",
        "init",
        "https://jeffreykent.dev/docs/botty-shop/",
        "mcp",
    ] {
        assert!(help.contains(needle), "missing {needle}");
    }
    let commands = &help[help.find("Commands:").unwrap()..];
    let position = |name: &str| commands.find(&format!("\n  {name} ")).unwrap();
    assert!(position("key") < position("init"));
    assert!(position("init") < position("check"));
    assert!(position("propose") < position("verify"));
}
