//! Hand-rolled parser for the Diagrama DSL.
//!
//! Grammar (one statement per line, `#` or `//` comments):
//!
//! ```text
//! title "..."            | tytul "..."
//! direction TB|LR        | kierunek gora|lewo
//! theme light|dark       | temat jasny|ciemny
//! <id> = <shape>(<label>[, fill="hex", stroke="hex"])
//! <id> -> <id> ["label"]     solid arrow
//! <id> --> <id> ["label"]    dashed arrow
//! group "Name" { a b c }  | grupa "Nazwa" { a b c }
//! ```

use crate::graph::{Diag, Direction, Edge, Group, Node, Script, Shape, Theme};

pub fn parse_script(src: &str) -> (Script, Vec<Diag>) {
    let mut script = Script::default();
    let mut diags = Vec::new();

    for (ln, raw) in src.lines().enumerate() {
        let line_no = ln + 1;
        let line = strip_comment(raw).trim().to_string();
        if line.is_empty() {
            continue;
        }
        if let Err(e) = parse_line(&mut script, &line, line_no) {
            diags.push(e);
        }
    }
    (script, diags)
}

fn parse_line(script: &mut Script, line: &str, line_no: usize) -> Result<(), Diag> {
    if let Some(rest) = after_kw(line, &["title", "tytul"]) {
        script.title = Some(expect_string(rest)?);
        return Ok(());
    }
    if let Some(rest) = after_kw(line, &["direction", "kierunek"]) {
        script.direction = match rest.trim().to_lowercase().as_str() {
            "tb" | "top" | "gora" | "dol" => Direction::Tb,
            "lr" | "left" | "lewo" | "prawo" => Direction::Lr,
            _ => return Err(Diag::err(line_no, format!("unknown direction '{}'", rest.trim()))),
        };
        return Ok(());
    }
    if let Some(rest) = after_kw(line, &["theme", "temat"]) {
        script.theme = match rest.trim().to_lowercase().as_str() {
            "light" | "jasny" => Theme::Light,
            "dark" | "ciemny" => Theme::Dark,
            _ => return Err(Diag::err(line_no, format!("unknown theme '{}'", rest.trim()))),
        };
        return Ok(());
    }
    if let Some(rest) = after_kw(line, &["group", "grupa"]) {
        let (name, members) = parse_group(rest)?;
        script.groups.push(Group { name, members });
        return Ok(());
    }

    // Edge: contains -> or --> outside quotes.
    if let Some((from, to, label, dashed)) = try_parse_edge(line)? {
        if script.node_index(&from).is_none() {
            return Err(Diag::err(line_no, format!("edge references unknown node '{}'", from)));
        }
        if script.node_index(&to).is_none() {
            return Err(Diag::err(line_no, format!("edge references unknown node '{}'", to)));
        }
        script.edges.push(Edge { from, to, label, dashed });
        return Ok(());
    }

    // Assignment: <id> = <shape>(...)
    if let Some(eq) = find_top_level(line, '=') {
        let id = line[..eq].trim();
        if !is_ident(id) {
            return Err(Diag::err(line_no, format!("invalid node id '{}'", id)));
        }
        if script.node_index(id).is_some() {
            return Err(Diag::err(line_no, format!("duplicate node id '{}'", id)));
        }
        let (shape, label, fill, stroke) = parse_node_call(&line[eq + 1..], line_no)?;
        script.nodes.push(Node { id: id.to_string(), label, shape, fill, stroke });
        return Ok(());
    }

    Err(Diag::err(line_no, format!("cannot parse statement: {}", line)))
}

// ---------------------------------------------------------------- pieces

fn strip_comment(line: &str) -> String {
    let mut out = String::new();
    let mut in_str = false;
    let mut prev = '\0';
    for c in line.chars() {
        match (in_str, prev, c) {
            (_, _, '"') => {
                in_str = !in_str;
                out.push(c);
            }
            (true, '\\', _) => out.push(c),
            (false, _, '#') => break,
            (false, '/', '/') => break,
            _ => out.push(c),
        }
        prev = c;
    }
    out
}

fn after_kw<'a>(line: &'a str, kws: &[&str]) -> Option<&'a str> {
    for kw in kws {
        let mut chars = line.chars();
        let head: String = chars.by_ref().take(kw.len()).collect();
        if head.eq_ignore_ascii_case(kw) {
            let rest = &line[kw.len()..];
            if rest.starts_with(char::is_whitespace) || rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

fn is_ident(s: &str) -> bool {
    let mut it = s.chars();
    match it.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    it.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn find_top_level(line: &str, target: char) -> Option<usize> {
    let mut in_str = false;
    let mut depth = 0;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_str = !in_str,
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if c == target && !in_str && depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

fn expect_string(s: &str) -> Result<String, Diag> {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        Ok(unescape(&s[1..s.len() - 1]))
    } else {
        Err(Diag::err(0, format!("expected a quoted string, got '{}'", s)))
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => out.push(other),
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_group(s: &str) -> Result<(String, Vec<String>), Diag> {
    let s = s.trim();
    let open = s.find('{').ok_or_else(|| Diag::err(0, "group expects '{'"))?;
    let close = s.rfind('}').unwrap_or(s.len());
    let name = expect_string(&s[..open])?;
    let members: Vec<String> = s[open + 1..close]
        .split_whitespace()
        .map(|t| t.trim_matches(',').to_string())
        .filter(|t| is_ident(t))
        .collect();
    Ok((name, members))
}

fn parse_node_call(s: &str, _line_no: usize) -> Result<(Shape, String, Option<String>, Option<String>), Diag> {
    let s = s.trim();
    let open = s.find('(').ok_or_else(|| Diag::err(0, "node definition expects '('"))?;
    let close = s.rfind(')').ok_or_else(|| Diag::err(0, "node definition expects ')'"))?;
    let shape_name = s[..open].trim();
    let shape = match shape_name.to_lowercase().as_str() {
        "term" | "terminator" | "start" | "koniec" => Shape::Term,
        "io" | "input" | "output" | "dane" => Shape::Io,
        "process" | "op" | "operacja" | "dzialanie" => Shape::Process,
        "decision" | "decyzja" | "warunek" => Shape::Decision,
        "connector" | "lacznik" => Shape::Connector,
        "db" | "database" | "baza" => Shape::Db,
        "service" | "component" | "serwis" => Shape::Service,
        "cloud" | "chmura" => Shape::Cloud,
        other => return Err(Diag::err(0, format!("unknown shape '{}'", other))),
    };
    let args = split_top_level(&s[open + 1..close]);
    let mut label: Option<String> = None;
    let mut fill = None;
    let mut stroke = None;
    for arg in args {
        let lit = arg.trim();
        if lit.is_empty() {
            continue;
        }
        if lit.starts_with('"') {
            if label.is_none() {
                label = Some(unescape(lit.trim_matches('"')));
            }
            continue;
        }
        // key=value with '=' outside quotes
        let eq = find_top_level(lit, '=').ok_or_else(|| Diag::err(0, format!("unrecognized node argument '{}'", lit)))?;
        let key = lit[..eq].trim().to_lowercase();
        let val = unescape(lit[eq + 1..].trim().trim_matches('"'));
        match key.as_str() {
            "fill" | "kolor_tla" => fill = Some(val),
            "stroke" | "obrys" => stroke = Some(val),
            _ => return Err(Diag::err(0, format!("unknown node option '{}'", key))),
        }
    }
    Ok((shape, label.unwrap_or_default(), fill, stroke))
}

fn split_top_level(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '"' => {
                in_str = !in_str;
                cur.push(c);
            }
            '(' | '[' => {
                depth += 1;
                cur.push(c);
            }
            ')' | ']' => {
                depth -= 1;
                cur.push(c);
            }
            ',' if !in_str && depth == 0 => {
                out.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// Returns Some((from, to, label, dashed)) when the line is an edge.
fn try_parse_edge(line: &str) -> Result<Option<(String, String, Option<String>, bool)>, Diag> {
    // find arrow outside quotes
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut arrow: Option<(usize, bool)> = None;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => in_str = !in_str,
            b'-' if !in_str => {
                if bytes.get(i + 1) == Some(&b'-') {
                    if bytes.get(i + 2) == Some(&b'>') {
                        arrow = Some((i, true));
                        i += 3;
                        continue;
                    }
                    arrow = Some((i, false));
                    i += 2;
                    continue;
                } else if bytes.get(i + 1) == Some(&b'>') {
                    arrow = Some((i, false));
                    i += 2;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let Some((pos, dashed)) = arrow else { return Ok(None) };
    let from = line[..pos].trim().to_string();
    let rest = &line[pos + if dashed { 3 } else { 2 }..];
    // rest: <to> ["label"]
    let rest = rest.trim();
    let mut it = rest.char_indices();
    let to_end = it
        .by_ref()
        .position(|(_, c)| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    let to = rest[..to_end].trim().to_string();
    if !is_ident(&to) {
        return Err(Diag::err(0, format!("invalid edge target '{}'", to)));
    }
    if !is_ident(&from) {
        return Err(Diag::err(0, format!("invalid edge source '{}'", from)));
    }
    let tail = rest[to_end..].trim();
    let label = if tail.is_empty() {
        None
    } else {
        Some(expect_string(tail)?)
    };
    Ok(Some((from, to, label, dashed)))
}