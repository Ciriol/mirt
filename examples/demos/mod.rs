//! Demo graphs shared by the examples (`genealogy`, `tasks`, `tui`), plus the
//! hand-rolled SVG renderer used for the README/docs images (no graphviz needed).
//!
//! Submodules:
//! - `vault`: shared markdown-vault parser (`vault_import`, `vault_health`)
//! - `cidr`: CIDR prefix containment tree on `Graph<Multitree>` (`cidr_lpm`)
//! - `ga`: genetic algorithm lineage on `Graph<Dag>` (`ga_lineage`)
//! - `onemax`: OneMax benchmark GA lineage on `Graph<Dag>` (`onemax_lineage`)
//! - `loops`: CFG loop condensation (petgraph SCC) + cluster export
//!   scheduling on `Graph<Dag, PayloadNode<LoopInfo>, f64>` (`loop_export`)
//!
//! Layout: nodes are placed by **depth** (y) and by **DFS pre-order** (x), so
//! family branches / task groups stay contiguous and links don't cross —
//! unlike an alphabetical per-level ordering.

#![allow(dead_code)] // shared module: each example binary uses a subset

pub mod cidr;
pub mod ga;
pub mod loops;
pub mod onemax;
pub mod vault;

use mirt_core::constraints::DateRooted;
use mirt_core::model::{Graph, Node, Status};
use std::collections::HashMap;

/// Escape XML special characters in a label.
pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Small family multitree: pierre & marie -> jean ; claire & paul -> luc ;
/// jean & luc -> anna (two parents per child, still no diamond).
/// Labels carry life dates to look like a real genealogy chart.
pub fn genealogy() -> Graph {
    let mut g: Graph = Graph::new();
    for (id, name) in [
        (1, "pierre · 1930–2001"),
        (2, "marie · 1934–"),
        (3, "jean · 1960–"),
        (4, "claire · 1936–2020"),
        (5, "paul · 1932–1998"),
        (6, "luc · 1963–"),
        (7, "anna · 1990–"),
    ] {
        g.add_node(Node::new(id, name));
    }
    g.link(1, 3).unwrap();
    g.link(2, 3).unwrap();
    g.link(4, 6).unwrap();
    g.link(5, 6).unwrap();
    g.link(3, 7).unwrap();
    g.link(6, 7).unwrap();
    g.update_payload(3, Clone::clone, |n| n.completed = Some(1_700_000_000))
        .unwrap();
    g.update_payload(7, Clone::clone, |n| n.completed = Some(1_750_000_000))
        .unwrap();
    g
}

/// grit-style task plan: a date node (root) -> one main task -> subtasks with
/// statuses. This is the real-world use case the library was extracted for.
pub fn tasks() -> Graph<DateRooted<mirt_core::Multitree>> {
    let mut g: Graph<DateRooted<mirt_core::Multitree>> = Graph::new();
    g.add_node(Node::new(1, "2026-12-20"));
    for (id, name) in [
        (2, "release v0.7.1"),
        (3, "changelog"),
        (4, "README à jour"),
        (5, "publier"),
        (6, "crates.io"),
        (7, "release GitHub"),
        (8, "annonce communauté"),
        (9, "revue perf"),
        (10, "bench validate_new_link"),
    ] {
        g.add_node(Node::new(id, name));
    }
    g.link(1, 2).unwrap();
    g.link(1, 9).unwrap();
    g.link(2, 3).unwrap();
    g.link(2, 4).unwrap();
    g.link(2, 5).unwrap();
    g.link(5, 6).unwrap();
    g.link(5, 7).unwrap();
    g.link(5, 8).unwrap();
    g.link(9, 10).unwrap();
    // completed subtasks propagate up (backprop)
    for id in [3, 4, 6, 7] {
        g.update_payload(id, Clone::clone, |n| n.completed = Some(1_780_000_000))
            .unwrap();
    }
    g
}

/// Render the graph as a styled SVG (nodes laid out by depth, colored by
/// status) and write it to `path`.
pub fn write_svg<C: mirt_core::Constraints>(g: &Graph<C, Node, (), i64>, title: &str, path: &str) {
    let margin = 80.0;
    let h_gap = 150.0;
    let v_gap = 96.0;
    let box_w = 130.0;
    let box_h = 36.0;

    // x by DFS pre-order from the roots (contiguous branches, no crossings)
    let mut pos: HashMap<i64, (f64, f64)> = HashMap::new();
    let mut next_x = 0.0f64;
    let mut stack: Vec<i64> = g.root_ids();
    stack.sort_unstable();
    stack.reverse(); // pop from the smallest root first
    let mut visited: std::collections::HashSet<i64> = std::collections::HashSet::new();
    while let Some(id) = stack.pop() {
        if !visited.insert(id) {
            continue;
        }
        let x = margin + next_x * h_gap;
        next_x += 1.0;
        let y = margin + g.depth(id) as f64 * v_gap;
        pos.insert(id, (x, y));
        let mut children: Vec<i64> = g.children(id).to_vec();
        children.sort_by_key(|c| g.get(*c).unwrap().to_string());
        children.reverse();
        stack.extend(children);
    }
    let max_x = pos.values().map(|p| p.0).fold(0.0, f64::max);
    let max_y = pos.values().map(|p| p.1).fold(0.0, f64::max);
    let width = max_x + margin + box_w / 2.0;
    let height = max_y + margin + box_h / 2.0 + 30.0;

    let fill = |s: Status| match s {
        Status::Completed => ("#dcfce7", "#16a34a"),
        Status::InProgress => ("#fef9c3", "#ca8a04"),
        _ => ("#f1f5f9", "#64748b"),
    };

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\" viewBox=\"0 0 {width:.0} {height:.0}\" font-family=\"sans-serif\">\n\
         <rect width=\"100%\" height=\"100%\" fill=\"white\"/>\n\
         <text x=\"{margin:.0}\" y=\"30\" font-size=\"18\" font-weight=\"bold\" fill=\"#0f172a\">{}</text>\n",
        xml_escape(title)
    );
    // edges first (under the nodes), straight segments with a soft elbow
    for &(a, b) in g.weights().keys() {
        let (x1, y1) = pos[&a];
        let (x2, y2) = pos[&b];
        let mid_y = (y1 + y2) / 2.0;
        svg.push_str(&format!(
            "<path d=\"M {x1:.0} {:.0} L {x1:.0} {mid_y:.0} L {x2:.0} {mid_y:.0} L {x2:.0} {:.0}\" fill=\"none\" stroke=\"#94a3b8\" stroke-width=\"2\"/>\n",
            y1 + box_h / 2.0,
            y2 - box_h / 2.0,
        ));
    }
    // nodes
    for id in g.all_ids() {
        let (x, y) = pos[&id];
        let node = g.get(id).unwrap();
        let (bg, border) = fill(g.status(id));
        svg.push_str(&format!(
            "<rect x=\"{:.0}\" y=\"{:.0}\" width=\"{box_w:.0}\" height=\"{box_h:.0}\" rx=\"8\" fill=\"{bg}\" stroke=\"{border}\" stroke-width=\"2\"/>\n",
            x - box_w / 2.0,
            y - box_h / 2.0,
        ));
        svg.push_str(&format!(
            "<text x=\"{x:.0}\" y=\"{:.0}\" text-anchor=\"middle\" font-size=\"13\" fill=\"#0f172a\">{}</text>\n",
            y + 5.0,
            xml_escape(&node.to_string())
        ));
    }
    svg.push_str("</svg>\n");

    if let Some(dir) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(path, &svg).unwrap();
    println!("SVG written to {path}");
}
