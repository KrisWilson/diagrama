//! Minimal MCP server over stdio (JSON-RPC 2.0), std-only JSON.
//! Tools: eval, inspect, spec — tiny schemas for a small token budget.

use crate::json::{self, Value};
use std::io::{BufRead, Write};

pub fn run() -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let mut out = std::io::stdout();
    while let Some(Ok(line)) = lines.next() {
        let line = line.trim().to_string();
        if line.is_empty() {
            continue;
        }
        let msg: Value = match json::parse(&line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let is_notif = msg.get("id").is_none();
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("").to_string();
        let id = msg.get("id").cloned();

        let result = match method.as_str() {
            "initialize" => jobj! {
                "protocolVersion" => "2024-11-05".into(),
                "capabilities" => jobj! { "tools" => jobj! {} },
                "serverInfo" => jobj! {
                    "name" => "diagrama".into(),
                    "version" => env!("CARGO_PKG_VERSION").into(),
                },
            },
            "tools/list" => jobj! { "tools" => tools_list() },
            "tools/call" => {
                let name = msg
                    .get("params")
                    .and_then(|p| p.get("name"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("");
                let args = msg.get("params").and_then(|p| p.get("arguments")).cloned().unwrap_or(Value::Null);
                tool_call(name, &args)
            }
            "ping" => jobj! {},
            _ if is_notif => continue,
            _ => {
                if let Some(id) = id {
                    send(&mut out, &jobj! {
                        "jsonrpc" => "2.0".into(),
                        "id" => id,
                        "error" => jobj! { "code" => (-32601f64).into(), "message" => "method not found".into() },
                    });
                }
                continue;
            }
        };
        if let Some(id) = id {
            send(&mut out, &jobj! {
                "jsonrpc" => "2.0".into(),
                "id" => id,
                "result" => result,
            });
        }
    }
    Ok(())
}

fn send(out: &mut std::io::Stdout, v: &Value) {
    let _ = writeln!(out, "{}", json::to_string(v));
}

fn tools_list() -> Value {
    Value::Arr(vec![
        jobj! {
            "name" => "eval".into(),
            "description" => "Evaluate a diagrama DSL script. Returns SVG (default) or graph JSON, plus diagnostics. Deterministic: same script -> identical SVG.".into(),
            "inputSchema" => jobj! {
                "type" => "object".into(),
                "properties" => jobj! {
                    "script" => jobj! { "type" => "string".into(), "description" => "Diagrama DSL source".into() },
                    "format" => jobj! { "type" => "string".into(), "enum" => jarr! ["svg".into(), "json".into()], "description" => "svg (default) or json".into() },
                },
                "required" => jarr! ["script".into()],
            },
        },
        jobj! {
            "name" => "inspect".into(),
            "description" => "Parse + layout a script and return structural diagnostics and graph stats (no SVG).".into(),
            "inputSchema" => jobj! {
                "type" => "object".into(),
                "properties" => jobj! {
                    "script" => jobj! { "type" => "string".into() },
                },
                "required" => jarr! ["script".into()],
            },
        },
        jobj! {
            "name" => "spec".into(),
            "description" => "Return the compact DSL reference for authors/agents.".into(),
            "inputSchema" => jobj! { "type" => "object".into(), "properties" => jobj! {} },
        },
    ])
}

fn tool_call(name: &str, args: &Value) -> Value {
    let text = |t: String| jobj! { "content" => jarr! [jobj! { "type" => "text".into(), "text" => t.into() }] };
    match name {
        "eval" => {
            let script = args.get("script").and_then(|s| s.as_str()).unwrap_or("");
            let (svg, diags) = crate::render_script(script);
            let fmt = args.get("format").and_then(|s| s.as_str()).unwrap_or("svg");
            if svg.is_empty() && fmt != "json" {
                return jobj! {
                    "content" => jarr! [jobj! { "type" => "text".into(), "text" => diag_text(&diags).into() }],
                    "isError" => true.into(),
                };
            }
            let mut parts = Vec::new();
            if fmt == "json" {
                let (g, _) = crate::graph_json(script);
                parts.push(json::to_string(&g));
            } else {
                parts.push(svg);
            }
            let dl = diag_text(&diags);
            if !dl.is_empty() {
                parts.push(dl);
            }
            jobj! { "content" => jarr! [jobj! { "type" => "text".into(), "text" => parts.join("\n").into() }] }
        }
        "inspect" => {
            let script = args.get("script").and_then(|s| s.as_str()).unwrap_or("");
            let (g, diags) = crate::graph_json(script);
            let mut stats = Vec::new();
            if let Some(arr) = g.get("nodes").and_then(|n| n.as_array()) {
                let ecount = g.get("edges").and_then(|n| n.as_array()).map(|a| a.len()).unwrap_or(0);
                stats.push(format!("nodes={} edges={}", arr.len(), ecount));
            }
            let mut t = stats.join("\n");
            let dl = diag_text(&diags);
            if !dl.is_empty() {
                t.push_str(&dl);
            }
            text(t)
        }
        "spec" => text(crate::spec::spec_text()),
        _ => jobj! {
            "content" => jarr! [jobj! { "type" => "text".into(), "text" => format!("unknown tool '{}'", name).into() }],
            "isError" => true.into(),
        },
    }
}

fn diag_text(diags: &[crate::graph::Diag]) -> String {
    diags
        .iter()
        .map(|d| format!("[{}] line {}: {}", if d.is_error() { "error" } else { "warn" }, d.line, d.msg))
        .collect::<Vec<_>>()
        .join("\n")
}