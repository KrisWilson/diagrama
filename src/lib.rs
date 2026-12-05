//! diagrama — a tiny pure-Rust diagram engine built for AI agents.
//!
//! One declarative DSL, deterministic hierarchical layout, zero-GPU SVG
//! rendering, and the same drop-in surfaces Forma gives 3D agents:
//! CLI, web viewer, and an MCP server.

#[macro_use]
pub mod json;
pub mod codegen;
pub mod graph;
pub mod layout;
pub mod mcp;
pub mod parse;
pub mod render;
pub mod serve;
pub mod spec;

pub use json::Value as Json;

pub use graph::{Direction, Edge, Group, Node, Script, Shape, Theme};

/// Full pipeline: parse -> layout -> render. Returns the SVG document.
pub fn render_script(src: &str) -> (String, Vec<graph::Diag>) {
    let (script, mut diags) = parse::parse_script(src);
    if diags.iter().any(|d| d.is_error()) {
        return (String::new(), diags);
    }
    let placed = layout::layout(&script);
    let svg = render::to_svg(&script, &placed);
    diags.extend(graph::lint(&script));
    (svg, diags)
}

/// Parse + layout only, for the JSON API / inspect.
pub fn graph_json(src: &str) -> (json::Value, Vec<graph::Diag>) {
    let (script, mut diags) = parse::parse_script(src);
    if diags.iter().any(|d| d.is_error()) {
        return (json::Value::Null, diags);
    }
    let placed = layout::layout(&script);
    diags.extend(graph::lint(&script));
    (render::placed_json(&script, &placed), diags)
}