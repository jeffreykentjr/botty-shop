use anyhow::{Context, Result};
use botty_shop::{Action, Channel, PreflightReport, Shop, VerificationFailed};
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
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    Shop(Box<Action>),
    /// Serve the same operations over newline-delimited MCP on stdio.
    Mcp,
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
            json!({"name":name,"description":variant["description"],"inputSchema":input})
        })
        .collect()
}

/// The structured report a failed operation carries, with its summary:
/// preflight violations or the problems `verify` found.
fn report(e: &anyhow::Error) -> Option<(Value, String)> {
    if let Some(report) = e.downcast_ref::<PreflightReport>() {
        return Some((serde_json::to_value(report).ok()?, report.to_string()));
    }
    e.downcast_ref::<VerificationFailed>()
        .map(|failed| (failed.0.clone(), failed.to_string()))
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
            let args = msg
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or(json!({}));
            let op: Action =
                serde_json::from_value(json!({name:args})).map_err(|e| (-32602, e.to_string()))?;
            Ok(match shop.run(op) {
                Ok(data) => {
                    json!({"content":[{"type":"text","text":data.to_string()}],"structuredContent":data,"isError":false})
                }
                Err(e) => match report(&e) {
                    Some((report, _)) => {
                        json!({"content":[{"type":"text","text":format!("{e:#}")}],"structuredContent":report,"isError":true})
                    }
                    None => {
                        json!({"content":[{"type":"text","text":format!("{e:#}")}],"isError":true})
                    }
                },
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
        Command::Mcp => Channel::Mcp,
        Command::Shop(_) => Channel::Cli,
    };
    let shop = Shop::open(&cli.project, channel).context("Open project")?;
    match cli.command {
        Command::Mcp => serve(&shop),
        Command::Shop(action) => match shop.run(*action) {
            Ok(value) => {
                println!("{}", serde_json::to_string_pretty(&value)?);
                Ok(())
            }
            // Preflight violations and verification problems go to stdout as
            // data and to stderr for the maker.
            Err(e) => match report(&e) {
                Some((report, summary)) => {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                    eprintln!("Error: {summary}");
                    std::process::exit(1);
                }
                None => Err(e),
            },
        },
    }
}
