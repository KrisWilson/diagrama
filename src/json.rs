//! Tiny hand-rolled JSON (parse + serialize), zero dependencies.
//! Enough for MCP/HTTP payloads; objects keep insertion order.

use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::Str(s.to_string())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::Str(s)
    }
}
impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}
impl From<f64> for Value {
    fn from(n: f64) -> Value {
        Value::Num(n)
    }
}
impl From<i64> for Value {
    fn from(n: i64) -> Value {
        Value::Num(n as f64)
    }
}
impl From<u32> for Value {
    fn from(n: u32) -> Value {
        Value::Num(n as f64)
    }
}
impl From<usize> for Value {
    fn from(n: usize) -> Value {
        Value::Num(n as f64)
    }
}
impl From<Vec<Value>> for Value {
    fn from(a: Vec<Value>) -> Value {
        Value::Arr(a)
    }
}

impl Value {
    pub fn obj() -> Value {
        Value::Obj(Vec::new())
    }
    pub fn set(&mut self, k: &str, v: Value) {
        if let Value::Obj(entries) = self {
            entries.push((k.to_string(), v));
        }
    }
    pub fn get<'a>(&'a self, k: &str) -> Option<&'a Value> {
        if let Value::Obj(entries) = self {
            entries.iter().find(|(key, _)| key == k).map(|(_, v)| v)
        } else {
            None
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        if let Value::Str(s) = self {
            Some(s)
        } else {
            None
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        if let Value::Num(n) = self {
            Some(*n)
        } else {
            None
        }
    }
    pub fn as_array(&self) -> Option<&[Value]> {
        if let Value::Arr(a) = self {
            Some(a)
        } else {
            None
        }
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
}

/// JSON object builder macro: jobj!{ "k" => v, ... }
#[macro_export]
macro_rules! jobj {
    ( $( $k:expr => $v:expr ),* $(,)? ) => {{
        #[allow(unused_mut)]
        let mut o = Vec::new();
        $( o.push(($k.to_string(), $v)); )*
        $crate::json::Value::Obj(o)
    }};
}

/// JSON array builder macro: jarr![ v1, v2 ]
#[macro_export]
macro_rules! jarr {
    ( $( $v:expr ),* $(,)? ) => {{
        $crate::json::Value::Arr(vec![ $( $v ),* ])
    }};
}

// ---------------------------------------------------------------- serialize

pub fn to_string(v: &Value) -> String {
    let mut s = String::new();
    write_value(&mut s, v, 0, false);
    s
}

pub fn to_string_pretty(v: &Value) -> String {
    let mut s = String::new();
    write_value(&mut s, v, 0, true);
    s
}

fn write_value(out: &mut String, v: &Value, indent: usize, pretty: bool) {
    let pad = "  ".repeat(indent);
    let pad1 = "  ".repeat(indent + 1);
    let nl = if pretty { "\n" } else { "" };
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Num(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                let _ = write!(out, "{}", *n as i64);
            } else {
                let _ = write!(out, "{}", n);
            }
        }
        Value::Str(s) => write_string(out, s),
        Value::Arr(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            out.push_str(nl);
            for (i, item) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                    out.push_str(nl);
                }
                out.push_str(&pad1);
                write_value(out, item, indent + 1, pretty);
            }
            out.push_str(nl);
            out.push_str(&pad);
            out.push(']');
        }
        Value::Obj(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            out.push_str(nl);
            for (i, (k, val)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                    out.push_str(nl);
                }
                out.push_str(&pad1);
                write_string(out, k);
                out.push(':');
                if pretty {
                    out.push(' ');
                }
                write_value(out, val, indent + 1, pretty);
            }
            out.push_str(nl);
            out.push_str(&pad);
            out.push('}');
        }
    }
}

fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// ---------------------------------------------------------------- parse

pub fn parse(input: &str) -> Result<Value, String> {
    let bytes: Vec<char> = input.chars().collect();
    let mut pos = 0;
    let v = parse_value(&bytes, &mut pos)?;
    skip_ws(&bytes, &mut pos);
    if pos != bytes.len() {
        return Err(format!("trailing data at {}", pos));
    }
    Ok(v)
}

fn skip_ws(b: &[char], pos: &mut usize) {
    while *pos < b.len() && matches!(b[*pos], ' ' | '\t' | '\n' | '\r') {
        *pos += 1;
    }
}

fn parse_value(b: &[char], pos: &mut usize) -> Result<Value, String> {
    skip_ws(b, pos);
    if *pos >= b.len() {
        return Err("unexpected end".into());
    }
    match b[*pos] {
        '{' => parse_obj(b, pos),
        '[' => parse_arr(b, pos),
        '"' => Ok(Value::Str(parse_str(b, pos)?)),
        't' if b[*pos..].starts_with(&['t', 'r', 'u', 'e'][..]) => {
            *pos += 4;
            Ok(Value::Bool(true))
        }
        'f' if b[*pos..].starts_with(&['f', 'a', 'l', 's', 'e'][..]) => {
            *pos += 5;
            Ok(Value::Bool(false))
        }
        'n' if b[*pos..].starts_with(&['n', 'u', 'l', 'l'][..]) => {
            *pos += 4;
            Ok(Value::Null)
        }
        c if c == '-' || c.is_ascii_digit() => parse_num(b, pos),
        c => Err(format!("unexpected char '{}' at {}", c, *pos)),
    }
}

fn parse_obj(b: &[char], pos: &mut usize) -> Result<Value, String> {
    *pos += 1; // {
    let mut entries = Vec::new();
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == '}' {
        *pos += 1;
        return Ok(Value::Obj(entries));
    }
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() || b[*pos] != '"' {
            return Err("expected key".into());
        }
        let key = parse_str(b, pos)?;
        skip_ws(b, pos);
        if *pos >= b.len() || b[*pos] != ':' {
            return Err("expected ':'".into());
        }
        *pos += 1;
        let val = parse_value(b, pos)?;
        entries.push((key, val));
        skip_ws(b, pos);
        match b.get(*pos) {
            Some(',') => *pos += 1,
            Some('}') => {
                *pos += 1;
                return Ok(Value::Obj(entries));
            }
            _ => return Err("expected ',' or '}'".into()),
        }
    }
}

fn parse_arr(b: &[char], pos: &mut usize) -> Result<Value, String> {
    *pos += 1; // [
    let mut items = Vec::new();
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == ']' {
        *pos += 1;
        return Ok(Value::Arr(items));
    }
    loop {
        let val = parse_value(b, pos)?;
        items.push(val);
        skip_ws(b, pos);
        match b.get(*pos) {
            Some(',') => *pos += 1,
            Some(']') => {
                *pos += 1;
                return Ok(Value::Arr(items));
            }
            _ => return Err("expected ',' or ']'".into()),
        }
    }
}

fn parse_str(b: &[char], pos: &mut usize) -> Result<String, String> {
    *pos += 1; // opening quote
    let mut s = String::new();
    loop {
        let c = *b.get(*pos).ok_or("unterminated string")?;
        *pos += 1;
        match c {
            '"' => return Ok(s),
            '\\' => {
                let e = *b.get(*pos).ok_or("unterminated escape")?;
                *pos += 1;
                match e {
                    '"' => s.push('"'),
                    '\\' => s.push('\\'),
                    '/' => s.push('/'),
                    'n' => s.push('\n'),
                    'r' => s.push('\r'),
                    't' => s.push('\t'),
                    'b' => s.push('\u{8}'),
                    'f' => s.push('\u{c}'),
                    'u' => {
                        let mut hex = String::new();
                        for _ in 0..4 {
                            if let Some(c) = b.get(*pos) {
                                hex.push(*c);
                                *pos += 1;
                            }
                        }
                        let cp = u32::from_str_radix(&hex, 16).map_err(|_| "bad \\u escape")?;
                        s.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                    }
                    other => return Err(format!("bad escape \\{}", other)),
                }
            }
            c => s.push(c),
        }
    }
}

fn parse_num(b: &[char], pos: &mut usize) -> Result<Value, String> {
    let start = *pos;
    if b[*pos] == '-' {
        *pos += 1;
    }
    while *pos < b.len() && (b[*pos].is_ascii_digit() || matches!(b[*pos], '.' | 'e' | 'E' | '+' | '-')) {
        *pos += 1;
    }
    let txt: String = b[start..*pos].iter().collect();
    txt.parse::<f64>().map(Value::Num).map_err(|_| format!("bad number '{}'", txt))
}