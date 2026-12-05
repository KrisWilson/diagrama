//! Integration tests: the full pipeline must be stable, deterministic and honest.

use diagrama::{codegen, graph, json, parse, render, layout, jarr, jobj};

const CLASSIC: &str = r#"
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

#[test]
fn json_roundtrip() {
    let v = jobj! {
        "a" => 1i64.into(),
        "b" => "tekście\nz escapami".into(),
        "c" => jarr! [true.into(), false.into(), json::Value::Null],
        "d" => jobj! { "zagnieżdżone" => 2.5f64.into() },
    };
    let s = json::to_string(&v);
    let back = json::parse(&s).expect("roundtrip parse");
    assert_eq!(back, v);
    // pretty output must reparse identically
    let pretty = json::to_string_pretty(&v);
    assert_eq!(json::parse(&pretty).unwrap(), v);
}

#[test]
fn parse_classic_script() {
    let (script, diags) = parse::parse_script(CLASSIC);
    assert!(diags.iter().all(|d| !d.is_error()), "unexpected errors: {:?}", diags);
    assert_eq!(script.nodes.len(), 5);
    assert_eq!(script.edges.len(), 5);
    assert_eq!(script.title.as_deref(), Some("Schemat blokowy"));
    assert_eq!(script.direction, graph::Direction::Tb);
    assert_eq!(script.nodes[3].shape, graph::Shape::Decision);
    // edge labels survive
    assert_eq!(script.edges[3].label.as_deref(), Some("tak"));
    assert_eq!(script.edges[4].label.as_deref(), Some("nie"));
}

#[test]
fn render_is_deterministic() {
    let (svg1, _) = diagrama::render_script(CLASSIC);
    let (svg2, _) = diagrama::render_script(CLASSIC);
    assert!(!svg1.is_empty());
    assert_eq!(svg1, svg2);
    // determinism across layout invocations too
    let (script, _) = parse::parse_script(CLASSIC);
    let a = layout::layout(&script);
    let b = layout::layout(&script);
    assert_eq!(a.width, b.width);
    assert_eq!(a.height, b.height);
    for (p, q) in a.nodes.iter().zip(b.nodes.iter()) {
        assert_eq!((p.x, p.y, p.w, p.h), (q.x, q.y, q.w, q.h));
    }
}

#[test]
fn svg_wellformedness_basics() {
    let (svg, _) = diagrama::render_script(CLASSIC);
    assert!(svg.starts_with("<svg"));
    assert!(svg.contains("</svg>"));
    // every node gets a data-id and a tooltip
    assert!(svg.contains("data-id=\"start\""));
    assert!(svg.contains("<title>start: START</title>"));
    // arrowheads are filled closed paths
    assert!(svg.contains("Z\" fill="));
}

#[test]
fn cycle_is_reported_not_fatal() {
    let src = "a = process(\"x\")\nb = process(\"y\")\na -> b\nb -> a\n";
    let (svg, diags) = diagrama::render_script(src);
    assert!(!svg.is_empty(), "cyclic scripts still render");
    assert!(diags.iter().any(|d| d.msg.contains("cycle")), "cycle must be reported: {:?}", diags);
    let (script, _) = parse::parse_script(src);
    assert!(graph::find_cycle(&script).is_some());
}

#[test]
fn broken_script_yields_errors() {
    let (svg, diags) = diagrama::render_script("to jest nie DSL\n");
    assert!(svg.is_empty());
    assert!(diags.iter().any(|d| d.is_error()));
}

#[test]
fn unknown_edge_endpoint_is_error() {
    let (svg, diags) = diagrama::render_script("a = process(\"x\")\na -> nieznane\n");
    assert!(svg.is_empty());
    assert!(diags.iter().any(|d| d.is_error() && d.msg.contains("nieznane")));
}

#[test]
fn codegen_flow_extracts_diamond() {
    let src = r#"
pub fn solve(n: i32) -> i32 {
    let p = n * n;
    if n == 0 {
        return 0;
    }
    p + 1
}
"#;
    let script = codegen::flow(src, "solve").expect("flow should find fn");
    assert!(script.nodes.iter().any(|n| n.shape == graph::Shape::Decision));
    assert!(script.edges.iter().any(|e| e.label.as_deref() == Some("tak")));
    assert!(!script.edges.is_empty());
}

#[test]
fn spec_is_compact() {
    let s = diagrama::spec::spec_text();
    assert!(s.contains("term("));
    assert!(s.contains("decision("));
    // a tiny token budget: the whole spec must stay well under ~2k tokens
    assert!(s.len() < 4000, "spec too big: {} bytes", s.len());
}

#[test]
fn graph_json_matches_script() {
    let (v, diags) = diagrama::graph_json(CLASSIC);
    assert!(diags.is_empty() || diags.iter().all(|d| !d.is_error()));
    let nodes = v.get("nodes").and_then(|n| n.as_array()).unwrap();
    assert_eq!(nodes.len(), 5);
    let edges = v.get("edges").and_then(|n| n.as_array()).unwrap();
    assert_eq!(edges.len(), 5);
    // positions must be finite
    for n in nodes {
        let x = n.get("x").and_then(|x| x.as_f64()).unwrap();
        let y = n.get("y").and_then(|y| y.as_f64()).unwrap();
        assert!(x.is_finite() && y.is_finite());
    }
}

#[test]
fn render_matches_placed_json() {
    let (script, _) = parse::parse_script(CLASSIC);
    let placed = layout::layout(&script);
    let svg = render::to_svg(&script, &placed);
    let j = render::placed_json(&script, &placed);
    let nodes = j.get("nodes").and_then(|n| n.as_array()).unwrap();
    for n in nodes {
        let id = n.get("id").and_then(|i| i.as_str()).unwrap();
        assert!(svg.contains(&format!("data-id=\"{}\"", id)), "node {} missing in svg", id);
    }
}