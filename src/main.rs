//! diagrama CLI: eval, lint, spec, codegen, serve, mcp.

use diagrama::jobj;
use std::io::Read;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().cloned().unwrap_or_else(|| "eval".to_string());
    let mut pos: Vec<String> = Vec::new();
    let mut out: Option<String> = None;
    let mut json = false;
    let mut strict = false;
    let mut port: u16 = 8080;
    let mut host = "127.0.0.1".to_string();
    let mut script_file: Option<String> = None;
    let mut mode = "deps".to_string();
    let mut fn_name: Option<String> = None;
    let mut do_eval = false;

    let mut it = args.into_iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" | "-o" => out = it.next(),
            "--json" => json = true,
            "--strict" => strict = true,
            "--port" => port = it.next().and_then(|p| p.parse().ok()).unwrap_or(8080),
            "--host" => host = it.next().unwrap_or(host),
            "--script" => script_file = it.next(),
            "--mode" => mode = it.next().unwrap_or(mode),
            "--fn" => fn_name = it.next(),
            "--eval" => do_eval = true,
            s if s.starts_with("--out=") => out = Some(s[6..].to_string()),
            s if !s.starts_with('-') => pos.push(s.to_string()),
            _ => {}
        }
    }

    let read_stdin = || -> String {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).unwrap_or_default();
        s
    };

    let code = match cmd.as_str() {
        "spec" => {
            print!("{}", diagrama::spec::spec_text());
            0
        }
        "eval" | "lint" => {
            let src = match pos.first() {
                Some(f) if f != "-" => std::fs::read_to_string(f).unwrap_or_else(|e| {
                    eprintln!("cannot read {}: {}", f, e);
                    std::process::exit(1);
                }),
                _ => read_stdin(),
            };
            let (script, mut diags) = diagrama::parse::parse_script(&src);
            let hard_errors = diags.iter().any(|d| d.is_error());
            if hard_errors {
                for d in &diags {
                    eprintln!("[{}] line {}: {}", if d.is_error() { "error" } else { "warn" }, d.line, d.msg);
                }
                1
            } else if cmd == "lint" {
                // run the layout as a sanity check (must not panic), then lint the graph
                diagrama::layout::layout(&script);
                diags.extend(diagrama::graph::lint(&script));
                report(&diags, json);
                if strict && diags.iter().any(|d| d.is_error()) {
                    1
                } else if strict && !diags.is_empty() {
                    2
                } else {
                    0
                }
            } else {
                let placed = diagrama::layout::layout(&script);
                diags.extend(diagrama::graph::lint(&script));
                let has_err = diags.iter().any(|d| d.is_error());
                if json {
                    let (g, _) = diagrama::graph_json(&src);
                    let dl = diags
                        .iter()
                        .map(|d| {
                            jobj! {
                                "level" => (if d.is_error() { "error" } else { "warning" }).into(),
                                "line" => (d.line as f64).into(),
                                "msg" => d.msg.clone().into(),
                            }
                        })
                        .collect::<Vec<_>>();
                    println!(
                        "{}",
                        diagrama::json::to_string_pretty(&jobj! {
                            "graph" => g,
                            "diagnostics" => diagrama::json::Value::Arr(dl),
                        })
                    );
                } else {
                    let svg = diagrama::render::to_svg(&script, &placed);
                    match &out {
                        Some(f) => {
                            std::fs::write(f, svg).unwrap_or_else(|e| {
                                eprintln!("cannot write {}: {}", f, e);
                                std::process::exit(1);
                            });
                            eprintln!("wrote {}", f);
                        }
                        None => print!("{}", svg),
                    }
                    let warn_count = diags.iter().filter(|d| !d.is_error()).count();
                    if warn_count > 0 && !has_err {
                        eprintln!("(lint: {} warning(s), use `lint --json` for details)", warn_count);
                    }
                }
                if strict && !diags.is_empty() {
                    1
                } else {
                    0
                }
            }
        }
        "codegen" => {
            let root = pos.first().cloned().unwrap_or_else(|| ".".to_string());
            let root = PathBuf::from(root);
            let script = match mode.as_str() {
                "deps" => diagrama::codegen::deps(&root),
                "calls" => diagrama::codegen::calls(&root),
                "flow" => {
                    let name = match &fn_name {
                        Some(n) => n.clone(),
                        None => {
                            eprintln!("codegen --mode flow requires --fn NAME");
                            std::process::exit(1);
                        }
                    };
                    let files = collect_rs(&root);
                    let mut found = None;
                    for f in &files {
                        if let Ok(src) = std::fs::read_to_string(f) {
                            if let Some(s) = diagrama::codegen::flow(&src, &name) {
                                found = Some(s);
                                break;
                            }
                        }
                    }
                    match found {
                        Some(s) => s,
                        None => {
                            eprintln!("function '{}' not found under {}", name, root.display());
                            std::process::exit(1);
                        }
                    }
                }
                m => {
                    eprintln!("unknown codegen mode '{}'", m);
                    std::process::exit(1);
                }
            };
            let dsl = script_to_dsl(&script);
            if do_eval {
                let (svg, diags) = diagrama::render_script(&dsl);
                match &out {
                    Some(f) => {
                        std::fs::write(f, svg).unwrap();
                        eprintln!("wrote {}", f);
                    }
                    None => print!("{}", svg),
                }
                for d in &diags {
                    eprintln!("[{}] line {}: {}", if d.is_error() { "error" } else { "warn" }, d.line, d.msg);
                }
            } else {
                print!("{}", dsl);
            }
            0
        }
        "serve" => {
            let initial = script_file
                .and_then(|f| std::fs::read_to_string(f).ok())
                .or_else(|| pos.first().and_then(|f| std::fs::read_to_string(f).ok()));
            if let Err(e) = diagrama::serve::run(&host, port, initial.as_deref()) {
                eprintln!("serve error: {}", e);
                1
            } else {
                0
            }
        }
        "mcp" => {
            if let Err(e) = diagrama::mcp::run() {
                eprintln!("mcp error: {}", e);
                1
            } else {
                0
            }
        }
        "help" | "-h" | "--help" => {
            print!("{}", HELP);
            0
        }
        other => {
            eprintln!("unknown command '{}'\n{}", other, HELP);
            1
        }
    };
    std::process::exit(code);
}

fn collect_rs(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(collect_rs(&p));
            } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
                out.push(p);
            }
        }
    }
    out
}

fn report(diags: &[diagrama::graph::Diag], json: bool) {
    if diags.is_empty() {
        eprintln!("clean: no diagnostics");
        return;
    }
    if json {
        let dl = diags
            .iter()
            .map(|d| {
                jobj! {
                    "level" => (if d.is_error() { "error" } else { "warning" }).into(),
                    "line" => (d.line as f64).into(),
                    "msg" => d.msg.clone().into(),
                }
            })
            .collect::<Vec<_>>();
        println!("{}", diagrama::json::to_string(&diagrama::json::Value::Arr(dl)));
        return;
    }
    for d in diags {
        eprintln!("[{}] line {}: {}", if d.is_error() { "error" } else { "warn" }, d.line, d.msg);
    }
}

/// Serialize a Script back into DSL text (for `codegen` without --eval).
fn script_to_dsl(s: &diagrama::graph::Script) -> String {
    let mut out = String::new();
    out.push_str(&format!("direction {}\n", match s.direction {
        diagrama::graph::Direction::Tb => "TB",
        diagrama::graph::Direction::Lr => "LR",
    }));
    for n in &s.nodes {
        out.push_str(&format!("{} = {}(\"{}\")\n", n.id, n.shape.name(), n.label.replace('\n', " ")));
    }
    for e in &s.edges {
        let arrow = if e.dashed { "-->" } else { "->" };
        match &e.label {
            Some(l) => out.push_str(&format!("{} {} {} \"{}\"\n", e.from, arrow, e.to, l)),
            None => out.push_str(&format!("{} {} {}\n", e.from, arrow, e.to)),
        }
    }
    out
}

const HELP: &str = r#"diagrama — a tiny pure-Rust diagram engine for AI agents

USAGE:
    diagrama eval [FILE|-] [--out FILE] [--json] [--strict]   render a DSL script
    diagrama lint [FILE] [--json] [--strict]                  structural checks
    diagrama spec                                             DSL reference (~500 tok)
    diagrama codegen DIR --mode deps|calls|flow [--fn NAME]   Rust code -> diagram
    diagrama serve [--host H] [--port P] [--script FILE]      interactive web viewer
    diagrama mcp                                              MCP server over stdio

EXAMPLES:
    diagrama eval examples/classic.dgm --out classic.svg
    diagrama codegen src --mode deps --eval --out deps.svg
    diagrama codegen src --mode flow --fn solve --eval
    diagrama serve --port 8080
"#;