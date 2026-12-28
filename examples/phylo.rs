//! Phylogenetic tree example: parse a Newick string into a mirt multitree,
//! query it with phylogenetic algorithms (MRCA, clades, depth), and detect
//! hybridization events in a phylogenetic network.
//!
//! Two demos:
//!   1. Strict tree (no hybridization) → `Graph<Multitree>`
//!   2. Network with hybridization    → `Graph<Dag>` + `has_diamond()`
//!
//! Run with:
//! ```text
//! cargo run --example phylo
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)] // examples are allowed to unwrap/expect

use mirt_core::model::{Graph, Node};
use mirt_core::{Dag, Multitree};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Minimal Newick parser
// ---------------------------------------------------------------------------

/// A parsed Newick node: either a leaf (named) or an internal node (children).
#[derive(Debug)]
enum NewickNode {
    Leaf(String),
    Internal(Vec<NewickNode>, Option<String>),
}

/// Parse a Newick string into a tree of `NewickNode`.
/// Supports the common subset: `(A,B,(C,D)E)F;` with optional branch lengths
/// (ignored) and optional internal node names.
fn parse_newick(s: &str) -> Result<NewickNode, String> {
    let s = s.trim().trim_end_matches(';').trim();
    let mut pos = 0;
    let bytes = s.as_bytes();
    parse_subtree(bytes, &mut pos, s)
}

fn parse_subtree(bytes: &[u8], pos: &mut usize, s: &str) -> Result<NewickNode, String> {
    if *pos >= bytes.len() {
        return Err("unexpected end of input".into());
    }

    if bytes[*pos] == b'(' {
        // Internal node: (child1, child2, ...) [name] [:length]
        *pos += 1; // skip '('
        let mut children = Vec::new();
        loop {
            children.push(parse_subtree(bytes, pos, s)?);
            if *pos >= bytes.len() {
                return Err("unexpected end in internal node".into());
            }
            match bytes[*pos] {
                b',' => *pos += 1,
                b')' => {
                    *pos += 1;
                    break;
                }
                c => return Err(format!("unexpected char '{}' at {}", c as char, pos)),
            }
        }
        // Optional internal node name or branch length
        let name = parse_optional_label(bytes, pos, s);
        Ok(NewickNode::Internal(children, name))
    } else {
        // Leaf: name [:length]
        let name = parse_label(bytes, pos, s);
        if name.is_empty() {
            return Err(format!("empty leaf name at {}", pos));
        }
        Ok(NewickNode::Leaf(name))
    }
}

fn parse_label(bytes: &[u8], pos: &mut usize, s: &str) -> String {
    let start = *pos;
    while *pos < bytes.len() && !matches!(bytes[*pos], b'(' | b')' | b',' | b':' | b';') {
        *pos += 1;
    }
    let label = s[start..*pos].trim().to_string();
    // Skip optional branch length
    if *pos < bytes.len() && bytes[*pos] == b':' {
        *pos += 1;
        while *pos < bytes.len() && !matches!(bytes[*pos], b'(' | b')' | b',' | b';') {
            *pos += 1;
        }
    }
    label
}

fn parse_optional_label(bytes: &[u8], pos: &mut usize, s: &str) -> Option<String> {
    let label = parse_label(bytes, pos, s);
    if label.is_empty() { None } else { Some(label) }
}

// ---------------------------------------------------------------------------
// Build a mirt graph from a parsed Newick tree
// ---------------------------------------------------------------------------

/// Build a `Graph<C>` from a Newick tree. Returns the graph and a map from
/// species name to node id.
fn build_graph<C: mirt_core::Constraints>(
    tree: &NewickNode,
) -> (Graph<C, Node, (), i64>, HashMap<String, i64>) {
    let mut g: Graph<C, Node, (), i64> = Graph::new();
    let mut name_to_id: HashMap<String, i64> = HashMap::new();
    let mut next_id: i64 = 1;
    build_recursive(tree, &mut g, &mut name_to_id, &mut next_id, None);
    (g, name_to_id)
}

fn build_recursive<C: mirt_core::Constraints>(
    node: &NewickNode,
    g: &mut Graph<C, Node, (), i64>,
    name_to_id: &mut HashMap<String, i64>,
    next_id: &mut i64,
    parent: Option<i64>,
) -> i64 {
    let id = *next_id;
    *next_id += 1;

    match node {
        NewickNode::Leaf(name) => {
            g.add_node(Node::new(id, name.clone()));
            name_to_id.insert(name.clone(), id);
        }
        NewickNode::Internal(children, name) => {
            let label = name.clone().unwrap_or_else(|| format!("ancestor_{}", id));
            g.add_node(Node::new(id, label.clone()));
            if let Some(n) = name {
                name_to_id.insert(n.clone(), id);
            }
            for child in children {
                let child_id = build_recursive(child, g, name_to_id, next_id, Some(id));
                let _ = g.link(id, child_id);
            }
        }
    }

    if let Some(p) = parent {
        // Link already created by the internal node loop above for children.
        // For leaves, the parent links here.
        if matches!(node, NewickNode::Leaf(_)) {
            let _ = g.link(p, id);
        }
    }
    id
}

// ---------------------------------------------------------------------------
// Demo 1: Strict phylogenetic tree (primates)
// ---------------------------------------------------------------------------

fn demo_strict_tree() {
    println!("=== Demo 1: Strict phylogenetic tree (primates) ===\n");

    // Newick: ((Human,Chimpanzee),(Gorilla,Orangutan));
    let newick = "((Human:0.1,Chimpanzee:0.1)Homininae:0.2,(Gorilla:0.3,Orangutan:0.3)Ponginae:0.1)Primates;";
    println!("Newick: {}", newick);

    let tree = parse_newick(newick).expect("valid Newick");
    let (g, ids) = build_graph::<Multitree>(&tree);

    println!("\n--- Graph built: {} nodes ---", g.all_ids().len());

    // MRCA queries — the fundamental phylogenetic operation
    let human = ids["Human"];
    let chimp = ids["Chimpanzee"];
    let gorilla = ids["Gorilla"];
    let orang = ids["Orangutan"];

    println!("\n--- MRCA (Most Recent Common Ancestor) ---");
    let mrca_hc = g.lowest_common_ancestor(human, chimp);
    println!(
        "MRCA(Human, Chimpanzee) = {:?}",
        mrca_hc.and_then(|id| g.get(id).map(|n| n.name.clone()))
    );

    let mrca_hg = g.lowest_common_ancestor(human, gorilla);
    println!(
        "MRCA(Human, Gorilla)    = {:?}",
        mrca_hg.and_then(|id| g.get(id).map(|n| n.name.clone()))
    );

    let mrca_ho = g.lowest_common_ancestor(human, orang);
    println!(
        "MRCA(Human, Orangutan)  = {:?}",
        mrca_ho.and_then(|id| g.get(id).map(|n| n.name.clone()))
    );

    // Clade analysis
    println!("\n--- Clade analysis ---");
    if let Some(homininae) = ids.get("Homininae") {
        println!("Homininae clade size: {}", g.subtree_size(*homininae));
        println!("Homininae members: {:?}", g.descendant_ids(*homininae));
    }

    // Depth = evolutionary distance from root
    println!("\n--- Depth (distance from root) ---");
    for (name, &id) in &ids {
        println!("  {:12} depth={}", name, g.depth(id));
    }

    // Ancestors
    println!("\n--- Ancestors of Human ---");
    let ancestors = g.ancestor_ids(human);
    for &a in &ancestors {
        if let Some(n) = g.get(a) {
            println!("  {}", n.name);
        }
    }

    // Topological generations = diversification levels
    println!("\n--- Topological generations ---");
    for (i, generation) in g.topological_generations().iter().enumerate() {
        let names: Vec<String> = generation
            .iter()
            .filter_map(|&id| g.get(id).map(|n| n.name.clone()))
            .collect();
        println!("  Gen {}: {:?}", i, names);
    }

    // DOT export
    println!("\n--- DOT export ---");
    println!("{}", g.to_dot());
}

// ---------------------------------------------------------------------------
// Demo 2: Phylogenetic network with hybridization
// ---------------------------------------------------------------------------

fn demo_network() {
    println!("\n=== Demo 2: Phylogenetic network with hybridization ===\n");

    // Build a network manually: species C is a hybrid of A and B lineages.
    //     root
    //    /    \
    //   A      B
    //    \    / \
    //     C     D
    // (C has two parents: A and B — a diamond)
    let mut g: Graph<Dag, Node, (), i64> = Graph::new();
    for (id, name) in [
        (1, "root"),
        (2, "SpeciesA"),
        (3, "SpeciesB"),
        (4, "SpeciesC_hybrid"),
        (5, "SpeciesD"),
    ] {
        g.add_node(Node::new(id, name));
    }
    g.link(1, 2).unwrap(); // root → A
    g.link(1, 3).unwrap(); // root → B
    g.link(2, 4).unwrap(); // A → C (parent 1)
    g.link(3, 4).unwrap(); // B → C (parent 2) — HYBRIDIZATION!
    g.link(3, 5).unwrap(); // B → D

    println!("Network: root → {{A, B}}, A → C, B → {{C, D}}");
    println!("SpeciesC has two parents (A and B) = hybridization event\n");

    // Detect hybridization via diamond detection
    println!("--- Hybridization detection ---");
    println!("has_diamond() = {}", g.has_diamond());
    if g.has_diamond() {
        println!("⚠ Diamond detected = hybridization event present!");
    }

    // MRCA in a network — may have multiple LCAs
    println!("\n--- MRCA in network ---");
    let lcas = g.lowest_common_ancestors(4, 5); // C and D
    println!("LCAs(SpeciesC, SpeciesD) = {:?}", lcas);
    for &id in &lcas {
        if let Some(n) = g.get(id) {
            println!("  → {}", n.name);
        }
    }

    // Parents of the hybrid
    println!("\n--- Parents of hybrid species ---");
    if let Some(node) = g.get(4) {
        println!("SpeciesC parents: {:?}", node.parents());
        for &p in node.parents() {
            if let Some(pn) = g.get(p) {
                println!("  ← {}", pn.name);
            }
        }
    }

    // Compare: same graph as strict multitree would be REJECTED
    println!("\n--- Contrast: strict Multitree would reject this ---");
    let mut strict: Graph<Multitree, Node, (), i64> = Graph::new();
    for (id, name) in [(1, "root"), (2, "A"), (3, "B"), (4, "C")] {
        strict.add_node(Node::new(id, name));
    }
    strict.link(1, 2).unwrap();
    strict.link(1, 3).unwrap();
    strict.link(2, 4).unwrap();
    // This link creates a diamond — rejected by Multitree constraint
    match strict.link(3, 4) {
        Ok(()) => println!("  Unexpected: diamond accepted!"),
        Err(e) => println!("  ✓ Diamond correctly rejected: {:?}", e),
    }

    // DOT export
    println!("\n--- DOT export ---");
    println!("{}", g.to_dot());
}

fn main() {
    demo_strict_tree();
    demo_network();
}
