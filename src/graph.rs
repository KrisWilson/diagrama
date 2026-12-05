//! Core graph model: nodes, edges, groups, themes, diagnostics, lint.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Stadium / rounded pill — START, KONIEC (terminator).
    Term,
    /// Parallelogram — input / output.
    Io,
    /// Rectangle — operation.
    Process,
    /// Diamond — decision.
    Decision,
    /// Circle — on-page connector.
    Connector,
    /// Cylinder — database.
    Db,
    /// Rounded rect — service / component.
    Service,
    /// Cloud — external actor / internet.
    Cloud,
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Shape::Term => "term",
            Shape::Io => "io",
            Shape::Process => "process",
            Shape::Decision => "decision",
            Shape::Connector => "connector",
            Shape::Db => "db",
            Shape::Service => "service",
            Shape::Cloud => "cloud",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Tb,
    Lr,
}

impl Default for Direction {
    fn default() -> Self {
        Direction::Tb
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::Light
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub shape: Shape,
    pub fill: Option<String>,
    pub stroke: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub dashed: bool,
}

#[derive(Clone, Debug)]
pub struct Group {
    pub name: String,
    pub members: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Script {
    pub title: Option<String>,
    pub direction: Direction,
    pub theme: Theme,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub groups: Vec<Group>,
}

impl Script {
    pub fn node_index(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Warn,
    Error,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub level: Level,
    pub line: usize,
    pub msg: String,
}

impl Diag {
    pub fn warn(line: usize, msg: impl Into<String>) -> Self {
        Diag { level: Level::Warn, line, msg: msg.into() }
    }
    pub fn err(line: usize, msg: impl Into<String>) -> Self {
        Diag { level: Level::Error, line, msg: msg.into() }
    }
    pub fn is_error(&self) -> bool {
        self.level == Level::Error
    }
}

/// Deterministic craftsmanship lint: structural checks on the parsed graph.
pub fn lint(script: &Script) -> Vec<Diag> {
    let mut diags = Vec::new();
    let n = script.nodes.len();
    if n == 0 {
        diags.push(Diag::warn(0, "empty diagram"));
        return diags;
    }
    let mut touched = vec![false; n];
    let mut outs = vec![0usize; n];
    for e in &script.edges {
        if let Some(i) = script.node_index(&e.from) {
            touched[i] = true;
            outs[i] += 1;
        }
        if let Some(i) = script.node_index(&e.to) {
            touched[i] = true;
        }
    }
    for (i, node) in script.nodes.iter().enumerate() {
        if !touched[i] {
            diags.push(Diag::warn(0, format!("node '{}' is orphaned (no edges)", node.id)));
        }
        if node.shape == Shape::Decision && outs[i] < 2 {
            diags.push(Diag::warn(
                0,
                format!("decision '{}' has {} outgoing edge(s), expected 2 (tak/nie)", node.id, outs[i]),
            ));
        }
        if node.label.trim().is_empty() && node.shape != Shape::Connector {
            diags.push(Diag::warn(0, format!("node '{}' has an empty label", node.id)));
        }
    }
    // Cycle info (not an error — back edges are routed).
    if let Some(c) = find_cycle(script) {
        diags.push(Diag::warn(0, format!("cycle detected: {}", c)));
    }
    diags
}

/// Returns the first cycle as a printable path, if any.
pub fn find_cycle(script: &Script) -> Option<String> {
    let n = script.nodes.len();
    let mut adj = vec![Vec::new(); n];
    for e in &script.edges {
        if let (Some(a), Some(b)) = (script.node_index(&e.from), script.node_index(&e.to)) {
            adj[a].push(b);
        }
    }
    let mut color = vec![0u8; n]; // 0 white, 1 gray, 2 black
    let mut stack: Vec<usize> = Vec::new();
    fn dfs(
        v: usize,
        adj: &[Vec<usize>],
        color: &mut Vec<u8>,
        stack: &mut Vec<usize>,
    ) -> Option<Vec<usize>> {
        color[v] = 1;
        stack.push(v);
        for &w in &adj[v] {
            match color[w] {
                1 => {
                    let start = stack.iter().position(|&s| s == w)?;
                    let mut cyc = stack[start..].to_vec();
                    cyc.push(w);
                    return Some(cyc);
                }
                0 => {
                    if let Some(c) = dfs(w, adj, color, stack) {
                        return Some(c);
                    }
                }
                _ => {}
            }
        }
        stack.pop();
        color[v] = 2;
        None
    }
    for i in 0..n {
        if color[i] == 0 {
            if let Some(cyc) = dfs(i, &adj, &mut color, &mut stack) {
                let names: Vec<String> = cyc
                    .iter()
                    .map(|&i| script.nodes.get(i).map(|n| n.id.clone()).unwrap_or_default())
                    .collect();
                return Some(names.join(" -> "));
            }
        }
    }
    None
}