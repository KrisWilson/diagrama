//! Code-to-diagram: scan Rust sources and emit a Diagrama graph.
//!
//! Modes:
//! - `deps`  — module dependency graph (`use` statements), LR
//! - `calls` — free-function call graph across files, LR
//! - `flow`  — heuristic control flow of a single function, TB
//!
//! Line-based heuristics, intentionally simple, always deterministic.

use crate::graph::{Direction, Edge, Node, Script, Shape, Theme};
use std::path::{Path, PathBuf};

fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk_rs(&p, out);
            } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
                out.push(p);
            }
        }
    }
}

fn sanitize(id: &str) -> String {
    let mut s: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if s.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        s = format!("m_{}", s);
    }
    s
}

/// Module path of a file relative to `root` (src/ stripped, `/` -> `::`).
fn module_path(root: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(root).unwrap_or(file);
    let mut comps: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    if comps.first().map(|s| s == "src").unwrap_or(false) {
        comps.remove(0);
    }
    let last = comps.last().cloned().unwrap_or_default();
    comps.pop();
    let stem = last.trim_end_matches(".rs").to_string();
    comps.push(stem);
    comps.join("::")
}

pub fn deps(root: &Path) -> Script {
    let mut files = Vec::new();
    walk_rs(root, &mut files);
    files.sort();
    let mut script = Script { direction: Direction::Lr, theme: Theme::Light, ..Default::default() };

    let mods: Vec<(String, String)> = files
        .iter()
        .map(|f| {
            let p = module_path(root, f);
            (p.clone(), sanitize(&p))
        })
        .collect();

    for (path, id) in &mods {
        let label = path.rsplit("::").next().unwrap_or(path).to_string();
        script.nodes.push(Node { id: id.clone(), label, shape: Shape::Service, fill: None, stroke: None });
    }

    for (fi, (path, id)) in mods.iter().enumerate() {
        let Ok(content) = std::fs::read_to_string(&files[fi]) else { continue };
        for line in content.lines() {
            let t = line.trim();
            // `mod name;` declares a child module (file may exist on disk)
            if let Some(rest) = t.strip_prefix("pub mod ").or_else(|| t.strip_prefix("mod ")) {
                let name = rest.split([';', '{', ' '].as_ref()).next().unwrap_or("").trim().to_string();
                if !name.is_empty() {
                    let base = if path == "main" || path == "lib" || path.is_empty() {
                        String::new()
                    } else {
                        path.clone()
                    };
                    let child = if base.is_empty() { name.clone() } else { format!("{}::{}", base, name) };
                    if let Some((_, tid)) = mods.iter().find(|m| m.0 == child) {
                        if !script.edges.iter().any(|e| e.from == *id && e.to == *tid) {
                            script.edges.push(Edge { from: id.clone(), to: tid.clone(), label: None, dashed: false });
                        }
                    }
                }
                continue;
            }
            let rest = if let Some(r) = t.strip_prefix("pub use ") {
                r
            } else if let Some(r) = t.strip_prefix("use ") {
                r
            } else {
                continue;
            };
            let path_str = rest.split(';').next().unwrap_or("").trim();
            let segs: Vec<&str> = path_str.split("::").collect();
            let candidate: String = match segs.first() {
                Some(&"crate") => segs[1..].join("::"),
                Some(&"super") => {
                    let base = parent_module(path);
                    if segs.len() > 1 {
                        format!("{}::{}", base, segs[1..].join("::"))
                    } else {
                        base
                    }
                }
                Some(&"self") => format!("{}::{}", path, segs[1..].join("::")),
                _ => continue,
            };
            let mut best: Option<&(String, String)> = None;
            for m in &mods {
                if m.0 == *path && m.1 == *id {
                    continue;
                }
                let hit = candidate == m.0 || candidate.starts_with(&format!("{}::", m.0));
                if hit && best.map(|b| b.0.len() < m.0.len()).unwrap_or(true) {
                    best = Some(m);
                }
            }
            if let Some((_, tid)) = best {
                if !script.edges.iter().any(|e| e.from == *id && e.to == *tid) {
                    script.edges.push(Edge { from: id.clone(), to: tid.clone(), label: None, dashed: false });
                }
            }
        }
    }
    script
}

fn parent_module(path: &str) -> String {
    match path.rfind("::") {
        Some(i) => path[..i].to_string(),
        None => String::new(),
    }
}

pub fn calls(root: &Path) -> Script {
    let mut files = Vec::new();
    walk_rs(root, &mut files);
    files.sort();
    let mut script = Script { direction: Direction::Lr, theme: Theme::Light, ..Default::default() };

    let mods: Vec<(String, String)> = files
        .iter()
        .map(|f| {
            let p = module_path(root, f);
            (p.clone(), sanitize(&p))
        })
        .collect();

    let mut fns: Vec<(String, String)> = Vec::new();
    for (fi, (_, id)) in mods.iter().enumerate() {
        let Ok(content) = std::fs::read_to_string(&files[fi]) else { continue };
        for line in content.lines() {
            if let Some(pos) = line.find("fn ") {
                let rest = &line[pos + 3..];
                let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                if !name.is_empty() {
                    fns.push((name, id.clone()));
                }
            }
        }
    }

    const KEYWORDS: &[&str] = &["if", "while", "for", "match", "return", "let", "mut", "fn", "struct", "enum", "impl", "trait", "use", "mod", "else", "loop", "as", "in"];

    for (_, id) in &mods {
        script.nodes.push(Node { id: id.clone(), label: id.clone(), shape: Shape::Service, fill: None, stroke: None });
    }

    for (fi, (_, id)) in mods.iter().enumerate() {
        let Ok(content) = std::fs::read_to_string(&files[fi]) else { continue };
        let bytes = content.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if b.is_ascii_alphabetic() || b == b'_' {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let ident = &content[start..i];
                if bytes.get(i) == Some(&b'(') {
                    let prev = content[..start].chars().last();
                    let in_macro = content[..start].ends_with('!');
                    if prev != Some('.') && !in_macro && !KEYWORDS.contains(&ident) {
                        if let Some((_, owner)) = fns.iter().find(|(n, _)| n == ident) {
                            if owner != id && !script.edges.iter().any(|e| e.from == *id && e.to == *owner) {
                                script.edges.push(Edge { from: id.clone(), to: owner.clone(), label: None, dashed: false });
                            }
                        }
                    }
                }
            } else {
                i += 1;
            }
        }
    }
    script
}

// ---------------------------------------------------------------- flow

pub fn flow(src: &str, fn_name: &str) -> Option<Script> {
    let lines: Vec<&str> = src.lines().collect();
    let start = lines.iter().position(|l| l.contains(&format!("fn {}", fn_name)))?;

    let mut depth = 0;
    let mut body_start = None;
    let mut body_end = None;
    for (i, l) in lines.iter().enumerate().skip(start) {
        for c in l.chars() {
            match c {
                '{' => {
                    depth += 1;
                    if depth == 1 && body_start.is_none() {
                        body_start = Some(i);
                    }
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        body_end = Some(i);
                    }
                }
                _ => {}
            }
        }
        if body_end.is_some() {
            break;
        }
    }
    let body_start = body_start? + 1;
    let body_end = body_end?;
    let body = &lines[body_start..body_end];

    let mut script = Script { direction: Direction::Tb, theme: Theme::Light, ..Default::default() };
    let mut counter = 0i32;
    let add = |script: &mut Script, counter: &mut i32, shape: Shape, label: String| -> String {
        *counter += 1;
        let id = format!("n{}", counter);
        script.nodes.push(Node { id: id.clone(), label, shape, fill: None, stroke: None });
        id
    };

    let mut idx = 0;
    let mut chain: Vec<String> = Vec::new();

    while idx < body.len() {
        let line = body[idx].trim();
        if line.is_empty() || line.starts_with("//") {
            idx += 1;
            continue;
        }
        if line.starts_with('}') {
            idx += 1;
            continue;
        }
        let lower = line.to_lowercase();

        if lower.starts_with("if ") {
            let cond = extract_cond(line);
            let d = add(&mut script, &mut counter, Shape::Decision, format!("{}?", cond));
            let mut j = idx + 1;
            let then_ids = collect_block(&mut script, &mut counter, body, &mut j);
            let mut after = j;
            let mut else_ids: Vec<String> = Vec::new();
            if after < body.len() && body[after].trim().starts_with("} else") {
                let mut k = after + 1;
                else_ids = collect_block(&mut script, &mut counter, body, &mut k);
                after = k;
            }
            if let Some(last) = chain.last() {
                link(&mut script, last, &d, None);
            }
            if let Some(first) = then_ids.first() {
                link(&mut script, &d, first, Some("tak"));
            }
            if let Some(first) = else_ids.first() {
                link(&mut script, &d, first, Some("nie"));
            }
            chain.push(d);
            idx = after;
            continue;
        }
        if lower.starts_with("while ") || lower.starts_with("for ") || lower.starts_with("loop") {
            let cond = if lower.starts_with("while ") {
                extract_cond(line)
            } else if lower.starts_with("for ") {
                extract_for(line)
            } else {
                "loop".to_string()
            };
            let d = add(&mut script, &mut counter, Shape::Decision, format!("{}?", cond));
            let mut j = idx + 1;
            let block_ids = collect_block(&mut script, &mut counter, body, &mut j);
            if let Some(last) = chain.last() {
                link(&mut script, last, &d, None);
            }
            if let Some(first) = block_ids.first() {
                link(&mut script, &d, first, Some("tak"));
                let back = block_ids.last().cloned().unwrap();
                link(&mut script, &back, &d, None);
                // mark back edge dashed
                if let Some(e) = script.edges.last_mut() {
                    e.dashed = true;
                }
            }
            chain.push(d);
            idx = j;
            continue;
        }
        if lower.starts_with("match ") {
            let expr = line[6..].trim_end_matches('{').trim().to_string();
            let d = add(&mut script, &mut counter, Shape::Decision, format!("match {}", expr));
            if let Some(last) = chain.last() {
                link(&mut script, last, &d, None);
            }
            let mut j = idx + 1;
            let _ = collect_block(&mut script, &mut counter, body, &mut j);
            chain.push(d);
            idx = j;
            continue;
        }
        if lower.starts_with("return") {
            let p = add(&mut script, &mut counter, Shape::Process, line.trim_end_matches(';').to_string());
            if let Some(last) = chain.last() {
                link(&mut script, last, &p, None);
            }
            chain.push(p);
            idx += 1;
            continue;
        }
        let p = add(&mut script, &mut counter, Shape::Process, line.trim_end_matches(';').to_string());
        if let Some(last) = chain.last() {
            link(&mut script, last, &p, None);
        }
        chain.push(p);
        idx += 1;
    }
    Some(script)
}

fn link(script: &mut Script, from: &str, to: &str, label: Option<&str>) {
    if from.is_empty() || to.is_empty() || from == to {
        return;
    }
    script.edges.push(Edge { from: from.to_string(), to: to.to_string(), label: label.map(|s| s.to_string()), dashed: false });
}

fn extract_cond(line: &str) -> String {
    let s = line.strip_prefix("}").map(|s| s.trim_start()).unwrap_or(line.trim_start());
    let s = s.strip_prefix("else").map(|s| s.trim_start()).unwrap_or(s);
    let s = s.strip_prefix("if").map(|s| s.trim_start()).unwrap_or(s);
    let end = s.find('{').unwrap_or(s.len());
    s[..end].trim().to_string()
}

fn extract_for(line: &str) -> String {
    let end = line.find('{').unwrap_or(line.len());
    line[..end].trim().to_string()
}

/// Collect straight-line statements from `*idx` until the block's closing
/// brace. Leaves the closing (or `} else {`) line for the caller.
fn collect_block(script: &mut Script, counter: &mut i32, body: &[&str], idx: &mut usize) -> Vec<String> {
    let mut ids = Vec::new();
    let mut depth = 0;
    while *idx < body.len() {
        let line = body[*idx].trim();
        if line.is_empty() || line.starts_with("//") {
            *idx += 1;
            continue;
        }
        let opens = line.matches('{').count() as i32;
        let closes = line.matches('}').count() as i32;
        let new_depth = depth + opens - closes;

        if new_depth < 0 {
            break; // closing line left for caller
        }
        if line.starts_with('}') && line.contains("else") {
            break; // `} else {` left for caller
        }
        if line.starts_with('}') {
            // nested block closer: consume, no node
            depth = new_depth;
            *idx += 1;
            continue;
        }
        let label = if line.ends_with('{') && !line.contains(';') {
            line.trim_end_matches('{').trim().to_string()
        } else {
            line.trim_end_matches(';').trim().to_string()
        };
        depth = new_depth;
        *idx += 1;
        *counter += 1;
        let id = format!("n{}", counter);
        script.nodes.push(Node { id: id.clone(), label, shape: Shape::Process, fill: None, stroke: None });
        ids.push(id);
    }
    ids
}