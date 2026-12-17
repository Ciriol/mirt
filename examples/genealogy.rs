//! Genealogical tree example: build a small family **multitree** (two parents
//! per child, no diamond), query it with the built-in algorithms, and export
//! it as Graphviz DOT through the `petgraph-compat` feature.
//!
//! Run with:
//! ```text
//! cargo run --example genealogy --features petgraph-compat
//! # DOT on stdout; also writes a styled SVG image to docs/assets/genealogy.svg
//! # (hand-rolled SVG, no graphviz needed):
//! cargo run --example genealogy --features petgraph-compat
//! ```

#![allow(clippy::unwrap_used)] // examples are allowed to unwrap

use mirt_core::model::{Graph, Node, Status};
use petgraph::dot::{Config, Dot};
use petgraph::visit::NodeRef;

/// Escape XML special characters in a label.
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Render the graph as a styled SVG (nodes laid out by depth, colored by
/// status) and write it to `docs/assets/genealogy.svg`.
fn write_svg(g: &Graph, path: &str) {
    let margin = 70.0;
    let h_gap = 130.0;
    let v_gap = 100.0;
    let box_w = 96.0;
    let box_h = 34.0;

    // group node ids by depth, sorted by name for a stable layout
    let mut levels: Vec<Vec<(i64, String)>> = Vec::new();
    for id in g.all_ids() {
        let d = g.depth(id);
        let name = g.get(id).unwrap().to_string();
        if levels.len() <= d {
            levels.resize(d + 1, Vec::new());
        }
        levels[d].push((id, name));
    }
    for level in &mut levels {
        level.sort_by(|a, b| a.1.cmp(&b.1));
    }
    let width = margin * 2.0 + levels.iter().map(|l| l.len()).max().unwrap_or(1) as f64 * h_gap;
    let height = margin * 2.0 + levels.len() as f64 * v_gap;
    let pos: std::collections::HashMap<i64, (f64, f64)> = levels
        .iter()
        .enumerate()
        .flat_map(|(d, level)| {
            let n = level.len() as f64;
            let slot = (width - 2.0 * margin) / n;
            level.iter().enumerate().map(move |(i, (id, _))| {
                let x = margin + (i as f64 + 0.5) * slot;
                let y = margin + d as f64 * v_gap;
                (*id, (x, y))
            })
        })
        .collect();

    let fill = |s: Status| match s {
        Status::Completed => ("#dcfce7", "#16a34a"),
        Status::InProgress => ("#fef9c3", "#ca8a04"),
        _ => ("#f1f5f9", "#64748b"),
    };

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\" viewBox=\"0 0 {width:.0} {height:.0}\" font-family=\"sans-serif\">\n\
         <rect width=\"100%\" height=\"100%\" fill=\"white\"/>\n"
    );
    // edges first (under the nodes)
    for &(a, b) in g.weights().keys() {
        let (x1, y1) = pos[&a];
        let (x2, y2) = pos[&b];
        svg.push_str(&format!(
            "<path d=\"M {x1:.0} {:.0} C {x1:.0} {:.0}, {x2:.0} {:.0}, {x2:.0} {y2:.0}\" fill=\"none\" stroke=\"#94a3b8\" stroke-width=\"2\"/>\n",
            y1 + box_h / 2.0,
            y1 + (y2 - y1) / 2.0,
            y2 - (y2 - y1) / 2.0,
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
            "<text x=\"{x:.0}\" y=\"{:.0}\" text-anchor=\"middle\" font-size=\"14\" fill=\"#0f172a\">{}</text>\n",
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

fn main() {
    let mut g: Graph = Graph::new();
    // paternal side: pierre & marie -> jean ; maternal side: claire & paul -> luc
    for (id, name) in [
        (1, "pierre"),
        (2, "marie"),
        (3, "jean"),
        (4, "claire"),
        (5, "paul"),
        (6, "luc"),
        (7, "anna"),
    ] {
        g.add_node(Node::new(id, name));
    }
    g.link(1, 3).unwrap(); // pierre -> jean
    g.link(2, 3).unwrap(); // marie -> jean
    g.link(4, 6).unwrap(); // claire -> luc
    g.link(5, 6).unwrap(); // paul -> luc
    g.link(3, 7).unwrap(); // jean -> anna
    g.link(6, 7).unwrap(); // luc -> anna (two parents, still a valid multitree)

    // a completed person propagates upward
    g.get_mut(3).unwrap().completed = Some(1_700_000_000);
    println!("status(jean)  = {:?}", g.status(3));
    println!("status(anna)  = {:?}", g.status(7));
    println!("backprop(3)   = {:?}", g.backprop(3));

    // queries
    println!("lca(anna, luc)      = {:?}", g.lowest_common_ancestor(7, 6));
    println!("ancestors of anna  = {:?}", g.ancestor_ids(7));
    println!("is pierre ancestor of anna? {}", g.is_ancestor(1, 7));

    // export to Graphviz DOT (petgraph algorithm running on the multitree);
    // node labels use the payload's Display (the node name)
    println!("\nDOT export:");
    let dot = Dot::with_attr_getters(
        &g,
        &[Config::NodeNoLabel, Config::EdgeNoLabel],
        &|_, _| String::new(),
        &|_, nr| format!("label = \"{}\"", nr.weight()),
    );
    println!("{dot:?}");

    // anna completed -> her own status is Completed (leaf), and the
    // completion would backpropagate to jean and luc
    g.get_mut(7).unwrap().completed = Some(1_750_000_000);
    assert_eq!(g.status(7), Status::Completed);
    println!("backprop(7) = {:?}", g.backprop(7));

    // styled SVG image (no graphviz needed) for the README / docs
    write_svg(&g, "docs/assets/genealogy.svg");
}
