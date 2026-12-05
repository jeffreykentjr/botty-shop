use anyhow::{Context, Result};
use botty_shop::refusal::{error_object, error_text};
use botty_shop::view::Pick;
use botty_shop::{Action, Channel, Shop};
use botty_shop::{provenance, signing};
use clap::{Parser, Subcommand};
use schemars::schema_for;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
};

#[derive(Parser)]
#[command(version, about = "Compose and release a rigid game car")]
struct Cli {
    /// Workspace containing botty.json and the asset files.
    #[arg(long, global = true, default_value = ".")]
    project: PathBuf,
    /// Print the result, or the failure with its code, as JSON.
    #[arg(long, global = true)]
    json: bool,
    /// Keep only these fields: top-level keys or dotted paths into the result, such as release.bom.slots, or dotted paths into each row of its table.
    #[arg(long, global = true, value_delimiter = ',')]
    fields: Vec<String>,
    /// Keep only rows with this status; `unreleased` keeps every status except released.
    #[arg(long, global = true)]
    status: Option<String>,
    /// Sign writes with this key. Commands that record an author or observer sign as that
    /// name; others fall back to BOTTY_SHOP_SIGNER.
    #[arg(long, global = true)]
    signer: Option<String>,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    Shop(Box<Action>),
    /// Serve the same operations over newline-delimited MCP on stdio.
    Mcp,
    /// Create or show signing keys in BOTTY_SHOP_KEYS, by default botty-shop/keys in the user's config directory.
    #[command(subcommand)]
    Key(KeyCommand),
}
#[derive(Subcommand)]
enum KeyCommand {
    /// Create a signing key for each name and print its public key.
    New {
        #[arg(required = true)]
        names: Vec<String>,
    },
    /// Print the public key of each named key.
    Show {
        #[arg(required = true)]
        names: Vec<String>,
    },
    /// Sign a file with the named key and print the DSSE envelope, as a packager signs load.json.
    Sign {
        name: String,
        file: PathBuf,
        /// The envelope's payload type, such as application/vnd.botty-shop.load+json.
        #[arg(long = "type")]
        payload_type: String,
    },
}

/// Create or read keys and print each public key.
fn keys(command: KeyCommand, as_json: bool) -> Result<()> {
    let dir = signing::keys_dir()?;
    let (names, create) = match command {
        KeyCommand::New { names } => (names, true),
        KeyCommand::Show { names } => (names, false),
        KeyCommand::Sign {
            name,
            file,
            payload_type,
        } => {
            let signed = signing::load(&dir, &name).and_then(|key| {
                let payload =
                    std::fs::read(&file).with_context(|| format!("Read {}", file.display()))?;
                Ok(provenance::seal(&key, &payload_type, &payload))
            });
            return match signed {
                Ok(envelope) => {
                    println!("{envelope}");
                    Ok(())
                }
                Err(e) => {
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&error_object(&e))?);
                    }
                    eprintln!("Error: {}", error_text(&e));
                    std::process::exit(1);
                }
            };
        }
    };
    let mut rows = Vec::new();
    for name in names {
        let public_key = if create {
            signing::create(&dir, &name)
        } else {
            signing::load(&dir, &name).map(|k| k.public_key())
        };
        match public_key {
            Ok(public_key) => rows.push(json!({"name": name, "public_key": public_key})),
            Err(e) => {
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&error_object(&e))?);
                }
                eprintln!("Error: {}", error_text(&e));
                std::process::exit(1);
            }
        }
    }
    if as_json {
        println!("{}", serde_json::to_string_pretty(&rows)?);
    } else {
        for row in rows {
            println!(
                "{}  {}",
                row["public_key"].as_str().unwrap_or(""),
                row["name"].as_str().unwrap_or("")
            );
        }
    }
    Ok(())
}

/// Tools whose result is a table. MCP's `structuredContent` must be an
/// object, so their rows arrive as `{"rows": [...]}`; `--json` prints the
/// array itself.
const TABLES: &[&str] = &[
    "list",
    "loads",
    "holds",
    "orders",
    "package-queue",
    "garage-history",
    "log",
];

/// A tool's result as MCP `structuredContent`: an object, with any other
/// value, such as rows picked by `fields`, under `rows`.
fn structured(value: Value) -> Value {
    if value.is_object() {
        value
    } else {
        json!({ "rows": value })
    }
}

/// The schema every result of a tool satisfies.
fn output_schema(name: &str) -> Value {
    let rows = json!({"type": "array", "description": "One entry per row of the result."});
    if TABLES.contains(&name) {
        json!({"type": "object", "properties": {"rows": rows}, "required": ["rows"],
            "additionalProperties": false})
    } else {
        json!({"type": "object", "properties": {"rows": rows},
            "description": "The command's JSON result, or {\"rows\": [...]} when fields pick rows from a table."})
    }
}

fn tools() -> Vec<Value> {
    let schema = serde_json::to_value(schema_for!(Action)).unwrap();
    schema["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|variant| {
            let (name, input) = variant["properties"]
                .as_object()
                .unwrap()
                .iter()
                .next()
                .unwrap();
            let mut input = input.clone();
            if let Some(reference) = input["$ref"].as_str() {
                input = schema
                    .pointer(reference.trim_start_matches('#'))
                    .unwrap()
                    .clone();
            }
            input["$defs"] = schema["$defs"].clone();
            input["type"] = json!("object");
            input["properties"]["fields"] = json!({"type":"array","items":{"type":"string"},
                "description":"Keep only these fields: top-level keys or dotted paths into the result, such as release.bom.slots, or dotted paths into each row of its table."});
            input["properties"]["status"] = json!({"type":"string",
                "description":"Keep only rows with this status; unreleased keeps every status except released."});
            json!({"name":name,"description":variant["description"],"inputSchema":input,
                "outputSchema":output_schema(name)})
        })
        .collect()
}

/// Take `fields` and `status` out of a tool call's arguments.
fn pick(args: &mut Value) -> std::result::Result<Pick, (i32, String)> {
    let Some(object) = args.as_object_mut() else {
        return Ok(Pick::default());
    };
    let fields = match object.remove("fields") {
        None | Some(Value::Null) => Vec::new(),
        Some(given) => serde_json::from_value(given)
            .map_err(|_| (-32602, "fields is a list of field names".to_owned()))?,
    };
    let status = match object.remove("status") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s),
        Some(_) => return Err((-32602, "status is a string".into())),
    };
    Ok(Pick { fields, status })
}

fn rpc(shop: &Shop, msg: &Value) -> std::result::Result<Value, (i32, String)> {
    if msg["jsonrpc"] != "2.0" {
        return Err((-32600, "Expected JSON-RPC 2.0".into()));
    }
    match msg["method"].as_str() {
        Some("initialize") => {
            let offered = msg
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("");
            let negotiated = match offered {
                "2024-11-05" | "2025-03-26" | "2025-06-18" => offered,
                _ => "2025-11-25",
            };
            Ok(
                json!({"protocolVersion":negotiated,"capabilities":{"tools":{}},"serverInfo":{"name":"botty-shop","version":env!("CARGO_PKG_VERSION")}}),
            )
        }
        Some("ping") => Ok(json!({})),
        Some("tools/list") => Ok(json!({"tools":tools()})),
        Some("tools/call") => {
            let name = msg
                .pointer("/params/name")
                .and_then(Value::as_str)
                .ok_or((-32602, "Missing tool name".into()))?;
            let mut args = msg
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or(json!({}));
            let pick = pick(&mut args)?;
            let op: Action =
                serde_json::from_value(json!({name:args})).map_err(|e| (-32602, e.to_string()))?;
            Ok(match shop.serve(op, &pick, false) {
                Ok(out) => {
                    let content = structured(out.json);
                    json!({"content":[{"type":"text","text":content.to_string()}],"structuredContent":content,"isError":false})
                }
                Err(e) => {
                    json!({"content":[{"type":"text","text":error_text(&e)}],"structuredContent":error_object(&e),"isError":true})
                }
            })
        }
        _ => Err((-32601, "Unknown method".into())),
    }
}

fn serve(shop: &Shop) -> Result<()> {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let (id, reply) = match serde_json::from_str::<Value>(&line) {
            Ok(msg) if msg.get("id").is_none() && msg["method"].is_string() => continue,
            Ok(msg) => (msg["id"].clone(), rpc(shop, &msg)),
            Err(e) => (Value::Null, Err((-32700, e.to_string()))),
        };
        let response = match reply {
            Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
            Err((code, message)) => {
                json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
            }
        };
        writeln!(out, "{response}")?;
        out.flush()?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let channel = match cli.command {
        Command::Key(command) => return keys(command, cli.json),
        Command::Mcp => Channel::Mcp,
        Command::Shop(_) => Channel::Cli,
    };
    let shop = Shop::open(&cli.project, channel)
        .context("Open project")?
        .signed_by(cli.signer);
    match cli.command {
        Command::Key(_) => unreachable!("handled above"),
        Command::Mcp => serve(&shop),
        Command::Shop(action) => {
            let pick = Pick {
                fields: cli.fields,
                status: cli.status,
            };
            match shop.serve(*action, &pick, !cli.json) {
                Ok(out) => {
                    match out.text {
                        Some(text) if !text.is_empty() => println!("{text}"),
                        Some(_) => {}
                        None => println!("{}", serde_json::to_string_pretty(&out.json)?),
                    }
                    Ok(())
                }
                // With --json the failure is data on stdout too; the maker
                // always reads it on stderr.
                Err(e) => {
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&error_object(&e))?);
                    }
                    eprintln!("Error: {}", error_text(&e));
                    std::process::exit(1);
                }
            }
        }
    }
}
