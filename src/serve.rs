//! Tiny hand-rolled HTTP server (std only) serving the interactive viewer.

use crate::json::{self, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

const INDEX: &str = include_str!("../viewer/index.html");

pub fn run(host: &str, port: u16, initial_script: Option<&str>) -> std::io::Result<()> {
    let listener = TcpListener::bind((host, port))?;
    eprintln!("diagrama viewer: http://{}:{}", host, port);
    let initial = std::sync::Arc::new(initial_script.unwrap_or(EXAMPLE).to_string());
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let initial = initial.clone();
                std::thread::spawn(move || {
                    let _ = handle(stream, initial.as_str());
                });
            }
            Err(e) => eprintln!("accept error: {}", e),
        }
    }
    Ok(())
}

fn handle(mut stream: TcpStream, initial: &str) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let t = line.trim();
        if t.is_empty() {
            break;
        }
        if let Some(rest) = t.strip_prefix("Content-Length:") {
            content_length = rest.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let (status, ctype, body_out): (u16, &str, Vec<u8>) = match (method.as_str(), path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => (200, "text/html; charset=utf-8", INDEX.as_bytes().to_vec()),
        ("GET", "/api/spec") => (200, "text/plain; charset=utf-8", crate::spec::spec_text().into_bytes()),
        ("GET", "/api/state") => {
            let (svg, diags) = crate::render_script(initial);
            (200, "application/json", json::to_string(&state_json(initial, &svg, &diags)).into_bytes())
        }
        ("POST", "/api/eval") => {
            let script = String::from_utf8_lossy(&body);
            let script = extract_script_field(&script).unwrap_or_else(|| initial.to_string());
            let (svg, diags) = crate::render_script(&script);
            (200, "application/json", json::to_string(&state_json(&script, &svg, &diags)).into_bytes())
        }
        _ => (404, "text/plain", b"not found".to_vec()),
    };

    let reason = match status {
        200 => "OK",
        404 => "Not Found",
        _ => "Error",
    };
    let mut out = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        status, reason, ctype, body_out.len()
    )
    .into_bytes();
    out.extend_from_slice(&body_out);
    stream.write_all(&out)
}

fn extract_script_field(body: &str) -> Option<String> {
    let v = json::parse(body).ok()?;
    v.get("script")?.as_str().map(|s| s.to_string())
}

fn state_json(script: &str, svg: &str, diags: &[crate::graph::Diag]) -> Value {
    let (graph, lint) = if svg.is_empty() {
        (Value::Null, diags.to_vec())
    } else {
        let (g, d) = crate::graph_json(script);
        let mut all: Vec<crate::graph::Diag> = diags.to_vec();
        all.extend(d);
        (g, all)
    };
    let dl = lint
        .iter()
        .map(|d| {
            jobj! {
                "level" => (if d.is_error() { "error" } else { "warning" }).into(),
                "line" => (d.line as f64).into(),
                "msg" => d.msg.clone().into(),
            }
        })
        .collect::<Vec<_>>();
    jobj! {
        "script" => script.into(),
        "svg" => svg.into(),
        "graph" => graph,
        "diagnostics" => Value::Arr(dl),
    }
}

pub const EXAMPLE: &str = r#"# diagrama — classic schemat blokowy
title "Schemat blokowy"
direction TB
start = term("START")
data = io("Wprowadz(a)")
op = process("P = a*a")
cond = decision("czy a = 0?")
konec = term("KONIEC")
start -> data
data -> op
op -> cond
cond -> op "tak"
cond -> konec "nie"
"#;