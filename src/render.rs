//! Zero-GPU SVG renderer + JSON projection of the placed graph.

use crate::graph::{Direction, Script, Shape, Theme};
use crate::layout::Placed;

pub fn to_svg(script: &Script, p: &Placed) -> String {
    let theme = match script.theme {
        Theme::Light => ( "#ffffff", "#0f172a", "#f8fafc", "#334155", "#475569" ),
        Theme::Dark  => ( "#0f172a", "#e2e8f0", "#1e293b", "#94a3b8", "#94a3b8" ),
    };
    let (bg, fg, fill, stroke, edge_col) = theme;

    let mut s = String::new();
    s.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {:.0} {:.0}\" width=\"{:.0}\" height=\"{:.0}\" font-family=\"system-ui, -apple-system, 'Segoe UI', sans-serif\">\n",
        p.width, p.height, p.width, p.height
    ));
    // explicit-size background (some renderers mishandle width="100%")
    s.push_str(&format!("<rect width=\"{:.0}\" height=\"{:.0}\" fill=\"{}\"/>\n", p.width, p.height, bg));

    // title
    if let Some(t) = &script.title {
        s.push_str(&format!(
            "<text x=\"{:.0}\" y=\"20\" font-size=\"17\" font-weight=\"700\" text-anchor=\"middle\" fill=\"{}\">{}</text>\n",
            p.width / 2.0, fg, esc(t)
        ));
    }

    // groups (dashed boxes behind everything)
    for g in &p.groups {
        s.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"14\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"0.45\" stroke-dasharray=\"6 5\"/>\n",
            g.x, g.y, g.w, g.h, stroke
        ));
        s.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12\" font-weight=\"600\" fill=\"{}\" fill-opacity=\"0.75\">{}</text>\n",
            g.x + 12.0, g.y + 18.0, fg, esc(&g.name)
        ));
    }

    // edges, pass 1: lines + arrowheads (under everything textual)
    for e in &p.edges {
        let pts = &e.points;
        if pts.len() < 2 {
            continue;
        }
        let mut d = format!("M {:.1} {:.1}", pts[0].0, pts[0].1);
        for pt in &pts[1..] {
            d.push_str(&format!(" L {:.1} {:.1}", pt.0, pt.1));
        }
        let dash = if e.dashed { " stroke-dasharray=\"7 5\"" } else { "" };
        s.push_str(&format!("<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.8\"{} stroke-linejoin=\"round\"/>\n", d, edge_col, dash));

        // arrowhead at the end, shortened so the line doesn't poke through
        let (x2, y2) = *pts.last().unwrap();
        let (x1, y1) = *pts.get(pts.len() - 2).unwrap();
        let (dx, dy) = (x2 - x1, y2 - y1);
        let len = (dx * dx + dy * dy).sqrt().max(0.001);
        let (ux, uy) = (dx / len, dy / len);
        let tip = (x2, y2);
        let base = (x2 - ux * 10.0, y2 - uy * 10.0);
        let (px, py) = (-uy, ux);
        s.push_str(&format!(
            "<path d=\"M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z\" fill=\"{}\"/>\n",
            tip.0, tip.1,
            base.0 + px * 4.5, base.1 + py * 4.5,
            base.0 - px * 4.5, base.1 - py * 4.5,
            edge_col
        ));
    }

    // edges, pass 2: labels on top of all lines, halo masks what is behind
    for e in &p.edges {
        if let Some(label) = &e.label {
            let (lx, ly) = label_pos(&e.points);
            // halo first (solid background-colored glyph silhouette), crisp text on top:
            // no paint-order dependency, so every renderer draws it readably
            s.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12\" font-weight=\"600\" text-anchor=\"middle\" fill=\"{}\" stroke=\"{}\" stroke-width=\"6\" stroke-linejoin=\"round\">{}</text>\n",
                lx, ly + 4.0, bg, bg, esc(label)
            ));
            s.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12\" font-weight=\"600\" text-anchor=\"middle\" fill=\"{}\">{}</text>\n",
                lx, ly + 4.0, fg, esc(label)
            ));
        }
    }

    // nodes
    for (i, node) in script.nodes.iter().enumerate() {
        let nd = &p.nodes[i];
        let fill = node.fill.as_deref().unwrap_or(fill);
        let stroke = node.stroke.as_deref().unwrap_or(stroke);
        let cx = nd.x + nd.w / 2.0;
        let cy = nd.y + nd.h / 2.0;
        s.push_str(&format!("<g data-id=\"{}\" data-shape=\"{}\"><title>{}: {}</title>\n", esc(&node.id), node.shape.name(), esc(&node.id), esc(&node.label)));
        s.push_str(&shape_path(node.shape, nd.x, nd.y, nd.w, nd.h, fill, stroke));
        // label (multi-line support)
        let lines: Vec<&str> = node.label.split('\n').collect();
        let lh = 16.0;
        let y0 = cy - (lines.len() as f64 - 1.0) * lh / 2.0 + 5.0;
        for (k, l) in lines.iter().enumerate() {
            s.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"13\" text-anchor=\"middle\" fill=\"{}\">{}</text>\n",
                cx, y0 + k as f64 * lh, fg, esc(l)
            ));
        }
        s.push_str("</g>\n");
    }

    s.push_str("</svg>\n");
    s
}

fn label_pos(pts: &[(f64, f64)]) -> (f64, f64) {
    // midpoint of the longest segment
    let mut best = (0.0, 0.0);
    let mut best_len = -1.0;
    for w in pts.windows(2) {
        let len = ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt();
        if len > best_len {
            best_len = len;
            best = ((w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0);
        }
    }
    best
}

fn shape_path(shape: Shape, x: f64, y: f64, w: f64, h: f64, fill: &str, stroke: &str) -> String {
    let f = |v: f64| format!("{:.1}", v);
    let attrs = format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"1.8\" stroke-linejoin=\"round\"", fill, stroke);
    match shape {
        Shape::Term => format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" {}/>", f(x), f(y), f(w), f(h), f(h / 2.0), attrs),
        Shape::Process => format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"6\" {}/>", f(x), f(y), f(w), f(h), attrs),
        Shape::Service => format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"12\" {}/>", f(x), f(y), f(w), f(h), attrs),
        Shape::Io => {
            let k = 16.0;
            format!("<path d=\"M {} {} L {} {} L {} {} L {} {} Z\" {}/>",
                f(x + k), f(y), f(x + w), f(y), f(x + w - k), f(y + h), f(x), f(y + h), attrs)
        }
        Shape::Decision => format!("<path d=\"M {} {} L {} {} L {} {} L {} {} Z\" {}/>",
            f(x + w / 2.0), f(y), f(x + w), f(y + h / 2.0), f(x + w / 2.0), f(y + h), f(x), f(y + h / 2.0), attrs),
        Shape::Connector => format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\" {}/>", f(x + w / 2.0), f(y + h / 2.0), f(w / 2.0), attrs),
        Shape::Db => {
            let ry = 9.0;
            format!(
                "<path d=\"M {} {} a {} {} 0 0 1 {} 0 v {} a {} {} 0 0 1 -{} 0 z\" {}/>\
                 <path d=\"M {} {} a {} {} 0 0 1 {} 0\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.4\"/>",
                f(x), f(y + ry), f(w / 2.0), f(ry), f(w), f(h - 2.0 * ry), f(w / 2.0), f(ry), f(w),
                attrs,
                f(x), f(y + ry), f(w / 2.0), f(ry), f(w), stroke
            )
        }
        Shape::Cloud => {
            // stylized cloud from cubic beziers, normalized 0..1 then scaled
            let px = |nx: f64| f(x + nx * w);
            let py = |ny: f64| f(y + ny * h);
            format!(
                "<path d=\"M {} {} \
                 C {} {}, {} {}, {} {} \
                 C {} {}, {} {}, {} {} \
                 C {} {}, {} {}, {} {} \
                 C {} {}, {} {}, {} {} \
                 C {} {}, {} {}, {} {} \
                 Z\" {}/>",
                px(0.30), py(0.78),
                px(0.10), py(0.78), px(0.04), py(0.56), px(0.18), py(0.48),
                px(0.14), py(0.30), px(0.36), py(0.20), px(0.46), py(0.32),
                px(0.54), py(0.12), px(0.80), py(0.16), px(0.81), py(0.38),
                px(0.96), py(0.42), px(0.96), py(0.64), px(0.84), py(0.72),
                px(0.78), py(0.82), px(0.45), py(0.84), px(0.30), py(0.78),
                attrs
            )
        }
    }
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// JSON projection for the viewer / inspect / MCP.
pub fn placed_json(script: &Script, p: &Placed) -> crate::json::Value {
    use crate::json::Value;
    let nodes: Vec<Value> = script
        .nodes
        .iter()
        .zip(p.nodes.iter())
        .map(|(n, q)| {
            jobj! {
                "id" => n.id.clone().into(),
                "label" => n.label.clone().into(),
                "shape" => n.shape.name().into(),
                "x" => q.x.into(),
                "y" => q.y.into(),
                "w" => q.w.into(),
                "h" => q.h.into(),
            }
        })
        .collect();
    let edges: Vec<Value> = p
        .edges
        .iter()
        .map(|e| {
            let pts: Vec<Value> = e.points.iter().map(|&(x, y)| jarr! [x.into(), y.into()]).collect();
            jobj! {
                "from" => script.nodes[e.from].id.clone().into(),
                "to" => script.nodes[e.to].id.clone().into(),
                "label" => match &e.label { Some(l) => l.clone().into(), None => Value::Null },
                "dashed" => e.dashed.into(),
                "points" => Value::Arr(pts),
            }
        })
        .collect();
    let groups: Vec<Value> = p
        .groups
        .iter()
        .map(|g| jobj! {
            "name" => g.name.clone().into(),
            "x" => g.x.into(),
            "y" => g.y.into(),
            "w" => g.w.into(),
            "h" => g.h.into(),
        })
        .collect();
    jobj! {
        "title" => match &script.title { Some(t) => t.clone().into(), None => Value::Null },
        "direction" => match script.direction { Direction::Tb => "TB".into(), Direction::Lr => "LR".into() },
        "width" => p.width.into(),
        "height" => p.height.into(),
        "nodes" => Value::Arr(nodes),
        "edges" => Value::Arr(edges),
        "groups" => Value::Arr(groups),
    }
}