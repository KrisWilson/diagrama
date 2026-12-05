//! Deterministic hierarchical (Sugiyama-style) layout engine.
//!
//! Layering on the DAG (back edges detected via DFS and routed around),
//! barycenter ordering to reduce crossings, soft centering, orthogonal
//! edge routing with arrowheads. Direction-aware: TB flows down, LR flows
//! right; no coordinate transposes, so shapes keep their orientation.
//! Fully deterministic output.

use crate::graph::{Direction, Script, Shape};

pub struct PlacedNode {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub struct PlacedEdge {
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
    pub dashed: bool,
    pub points: Vec<(f64, f64)>,
}

pub struct PlacedGroup {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub struct Placed {
    pub nodes: Vec<PlacedNode>,
    pub edges: Vec<PlacedEdge>,
    pub groups: Vec<PlacedGroup>,
    pub width: f64,
    pub height: f64,
}

const LAYER_GAP: f64 = 64.0;
const SIB_GAP: f64 = 46.0;
const PAD: f64 = 24.0;

fn text_w(s: &str) -> f64 {
    s.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64 * 7.8
}

fn node_size(shape: Shape, label: &str) -> (f64, f64) {
    let tw = text_w(label);
    match shape {
        Shape::Term => (tw.max(96.0) + 48.0, 44.0),
        Shape::Io => (tw.max(120.0) + 64.0, 50.0),
        Shape::Process => (tw.max(100.0) + 36.0, 50.0),
        Shape::Decision => (tw.max(140.0) + 96.0, 84.0),
        Shape::Connector => (46.0, 46.0),
        Shape::Db => (tw.max(110.0) + 44.0, 66.0),
        Shape::Service => (tw.max(120.0) + 40.0, 54.0),
        Shape::Cloud => (tw.max(140.0) + 80.0, 70.0),
    }
}

pub fn layout(script: &Script) -> Placed {
    let n = script.nodes.len();
    let mut sizes: Vec<(f64, f64)> = Vec::with_capacity(n);
    for node in &script.nodes {
        sizes.push(node_size(node.shape, &node.label));
    }

    // ---- back-edge detection (DFS colors) ----
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let edge_node: Vec<(usize, usize)> = script
        .edges
        .iter()
        .map(|e| (script.node_index(&e.from).unwrap_or(0), script.node_index(&e.to).unwrap_or(0)))
        .collect();
    for (ei, (a, b)) in edge_node.iter().enumerate() {
        if a != b {
            adj[*a].push(ei);
        }
    }
    let mut back = vec![false; script.edges.len()];
    {
        let mut color = vec![0u8; n];
        fn dfs(v: usize, adj: &[Vec<usize>], color: &mut [u8], back: &mut [bool], edge_node: &[(usize, usize)]) {
            color[v] = 1;
            for &ei in &adj[v] {
                let (_a, b) = edge_node[ei];
                if color[b] == 1 {
                    back[ei] = true;
                } else if color[b] == 0 {
                    dfs(b, adj, color, back, edge_node);
                }
            }
            color[v] = 2;
        }
        for i in 0..n {
            if color[i] == 0 {
                dfs(i, &adj, &mut color, &mut back, &edge_node);
            }
        }
    }

    // ---- layering: longest path over non-back edges (Kahn) ----
    let mut layer = vec![0i64; n];
    let mut indeg = vec![0usize; n];
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (ei, (a, b)) in edge_node.iter().enumerate() {
        if back[ei] || a == b {
            continue;
        }
        out[*a].push(*b);
        indeg[*b] += 1;
    }
    let mut queue: Vec<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
    let mut deg = indeg.clone();
    while let Some(v) = queue.pop() {
        for &w in &out[v] {
            layer[w] = layer[w].max(layer[v] + 1);
            deg[w] -= 1;
            if deg[w] == 0 {
                queue.push(w);
            }
        }
    }

    let nlayers = layer.iter().copied().max().map(|m| m + 1).unwrap_or(1).max(1) as usize;
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); nlayers];
    for i in 0..n {
        layers[layer[i] as usize].push(i);
    }
    for l in &mut layers {
        l.sort_by_key(|&i| i);
    }

    // ---- ordering: barycenter sweeps ----
    for _ in 0..4 {
        for l in 1..nlayers {
            let prev = layers[l - 1].clone();
            bary_sort_down(&mut layers[l], &prev, &script, &back);
        }
        for l in (0..nlayers.saturating_sub(1)).rev() {
            let next = layers[l + 1].clone();
            bary_sort_up(&mut layers[l], &next, &script, &back);
        }
    }

    // ---- coordinates ----
    let tb = script.direction == Direction::Tb;
    // cross axis = the axis nodes are packed along (x for TB, y for LR)
    let cross = |i: usize| if tb { sizes[i].0 } else { sizes[i].1 };
    let msize = |i: usize| if tb { sizes[i].1 } else { sizes[i].0 };

    let mut u = vec![0.0; n];
    for ids in &layers {
        let mut x = 0.0;
        for &i in ids {
            u[i] = x;
            x += cross(i) + SIB_GAP;
        }
    }
    let layer_w = |ids: &Vec<usize>| -> f64 {
        ids.iter().map(|&i| cross(i)).sum::<f64>() + SIB_GAP * (ids.len().saturating_sub(1) as f64)
    };
    let max_w = layers.iter().map(|ids| layer_w(ids)).fold(0.0, |a: f64, b: f64| a.max(b));
    for ids in &layers {
        let off = (max_w - layer_w(ids)) / 2.0;
        for &i in ids {
            u[i] += off;
        }
    }
    // soft centering toward neighbor barycenter + overlap resolution
    for _ in 0..3 {
        for l in 0..nlayers {
            for &i in &layers[l] {
                let mut sum = 0.0;
                let mut cnt = 0.0;
                for (ei, (a, b)) in edge_node.iter().enumerate() {
                    if back[ei] {
                        continue;
                    }
                    if *a == i {
                        sum += u[*b] + cross(*b) / 2.0 - cross(i) / 2.0;
                        cnt += 1.0;
                    } else if *b == i {
                        sum += u[*a] + cross(*a) / 2.0 - cross(i) / 2.0;
                        cnt += 1.0;
                    }
                }
                if cnt > 0.0 {
                    let dx = (sum / cnt - u[i]).clamp(-24.0, 24.0);
                    u[i] += dx;
                }
            }
            let ids = &layers[l];
            for k in 1..ids.len() {
                let (a, b) = (ids[k - 1], ids[k]);
                let min = u[a] + cross(a) + SIB_GAP;
                if u[b] < min {
                    let push = (min - u[b]) / 2.0;
                    u[a] -= push;
                    u[b] += push;
                }
            }
        }
    }
    // main axis per layer
    let mut v = vec![0.0; n];
    let layer_h: Vec<f64> = layers
        .iter()
        .map(|ids| ids.iter().map(|&i| msize(i)).fold(0.0, |a: f64, b: f64| a.max(b)))
        .collect();
    let mut y = 0.0;
    for l in 0..nlayers {
        for &i in &layers[l] {
            v[i] = y + (layer_h[l] - msize(i)) / 2.0;
        }
        y += layer_h[l] + LAYER_GAP;
    }
    // normalize to padding
    let minu = u.iter().fold(f64::INFINITY, |a: f64, b: &f64| a.min(*b));
    let minv = v.iter().fold(f64::INFINITY, |a: f64, b: &f64| a.min(*b));
    for i in 0..n {
        u[i] -= minu - PAD;
        v[i] -= minv - PAD;
    }
    let mut pos: Vec<(f64, f64)> = vec![(0.0, 0.0); n];
    for i in 0..n {
        pos[i] = if tb { (u[i], v[i]) } else { (v[i], u[i]) };
    }

    let mut width = pos.iter().enumerate().map(|(i, p)| p.0 + sizes[i].0).fold(0.0, |a: f64, b: f64| a.max(b));
    let mut height = pos.iter().enumerate().map(|(i, p)| p.1 + sizes[i].1).fold(0.0, |a: f64, b: f64| a.max(b));

    // back-edge channel lives beyond the node extent; grow the canvas to fit
    let has_back = back.iter().any(|b| *b);
    let mut channel_x = width;
    let mut channel_y = height;
    if has_back {
        if tb {
            channel_x = width + 36.0;
            width = channel_x + 24.0;
        } else {
            channel_y = height + 36.0;
            height = channel_y + 24.0;
        }
    }

    // ---- edge routing ----
    let mut edges: Vec<PlacedEdge> = Vec::with_capacity(script.edges.len());
    for (ei, e) in script.edges.iter().enumerate() {
        let a = match script.node_index(&e.from) { Some(i) => i, None => continue };
        let b = match script.node_index(&e.to) { Some(i) => i, None => continue };
        let (sa, sb) = (sizes[a], sizes[b]);
        let points = if back[ei] {
            if tb {
                let fy = pos[a].1 + sa.1 / 2.0;
                let ty = pos[b].1 + sb.1 / 2.0;
                vec![
                    (pos[a].0 + sa.0, fy),
                    (channel_x, fy),
                    (channel_x, ty),
                    (pos[b].0 + sb.0 + 10.0, ty),
                ]
            } else {
                let fx = pos[a].0 + sa.0 / 2.0;
                let tx = pos[b].0 + sb.0 / 2.0;
                vec![
                    (fx, pos[a].1 + sa.1),
                    (fx, channel_y),
                    (tx, channel_y),
                    (tx, pos[b].1 + sb.1 + 10.0),
                ]
            }
        } else if tb {
            route(pos[a].0 + sa.0 / 2.0, pos[a].1 + sa.1, pos[b].0 + sb.0 / 2.0, pos[b].1, true)
        } else {
            route(pos[a].1 + sa.1 / 2.0, pos[a].0 + sa.0, pos[b].1 + sb.1 / 2.0, pos[b].0, false)
        };
        edges.push(PlacedEdge {
            from: a,
            to: b,
            label: e.label.clone(),
            dashed: e.dashed,
            points,
        });
    }

    // ---- groups ----
    let mut groups: Vec<PlacedGroup> = Vec::new();
    for g in &script.groups {
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        for m in &g.members {
            if let Some(i) = script.node_index(m) {
                xs.push(pos[i].0);
                ys.push(pos[i].1);
                xs.push(pos[i].0 + sizes[i].0);
                ys.push(pos[i].1 + sizes[i].1);
            }
        }
        if xs.is_empty() {
            continue;
        }
        let (minx, maxx) = (xs.iter().fold(f64::INFINITY, |a: f64, b: &f64| a.min(*b)), xs.iter().fold(0.0, |a: f64, b: &f64| a.max(*b)));
        let (miny, maxy) = (ys.iter().fold(f64::INFINITY, |a: f64, b: &f64| a.min(*b)), ys.iter().fold(0.0, |a: f64, b: &f64| a.max(*b)));
        groups.push(PlacedGroup { name: g.name.clone(), x: minx - 22.0, y: miny - 34.0, w: maxx - minx + 44.0, h: maxy - miny + 56.0 });
    }

    let mut placed = Placed {
        nodes: pos
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| PlacedNode { x, y, w: sizes[i].0, h: sizes[i].1 })
            .collect(),
        edges,
        groups,
        width,
        height,
    };
    placed.width += PAD;
    placed.height += PAD;
    placed
}

/// Orthogonal route from (c1, m1) to (c2, m2). vertical=true flows along y
/// (TB); otherwise along x (LR).
fn route(c1: f64, m1: f64, c2: f64, m2: f64, vertical: bool) -> Vec<(f64, f64)> {
    if (c1 - c2).abs() < 1.0 {
        return if vertical {
            vec![(c1, m1), (c2, m2)]
        } else {
            vec![(m1, c1), (m2, c2)]
        };
    }
    let mid = (m1 + m2) / 2.0;
    if vertical {
        vec![(c1, m1), (c1, mid), (c2, mid), (c2, m2)]
    } else {
        vec![(m1, c1), (mid, c1), (mid, c2), (m2, c2)]
    }
}

fn bary_sort_down(layer: &mut [usize], prev: &[usize], script: &Script, back: &[bool]) {
    let mut idx_of_prev = std::collections::HashMap::new();
    for (p, &v) in prev.iter().enumerate() {
        idx_of_prev.insert(v, p);
    }
    let mut keyed: Vec<(f64, usize)> = layer
        .iter()
        .map(|&v| {
            let mut sum = 0.0;
            let mut cnt = 0.0;
            for (ei, e) in script.edges.iter().enumerate() {
                if back[ei] {
                    continue;
                }
                let a = script.node_index(&e.from).unwrap();
                let b = script.node_index(&e.to).unwrap();
                if b == v {
                    if let Some(&p) = idx_of_prev.get(&a) {
                        sum += p as f64;
                        cnt += 1.0;
                    }
                }
            }
            let key = if cnt > 0.0 { sum / cnt } else { f64::MAX };
            (key, v)
        })
        .collect();
    keyed.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    for (k, &v) in keyed.iter().enumerate() {
        layer[k] = v.1;
    }
}

fn bary_sort_up(layer: &mut [usize], next: &[usize], script: &Script, back: &[bool]) {
    let mut idx_of_next = std::collections::HashMap::new();
    for (p, &v) in next.iter().enumerate() {
        idx_of_next.insert(v, p);
    }
    let mut keyed: Vec<(f64, usize)> = layer
        .iter()
        .map(|&v| {
            let mut sum = 0.0;
            let mut cnt = 0.0;
            for (ei, e) in script.edges.iter().enumerate() {
                if back[ei] {
                    continue;
                }
                let a = script.node_index(&e.from).unwrap();
                let b = script.node_index(&e.to).unwrap();
                if a == v {
                    if let Some(&p) = idx_of_next.get(&b) {
                        sum += p as f64;
                        cnt += 1.0;
                    }
                }
            }
            let key = if cnt > 0.0 { sum / cnt } else { f64::MAX };
            (key, v)
        })
        .collect();
    keyed.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    for (k, &v) in keyed.iter().enumerate() {
        layer[k] = v.1;
    }
}