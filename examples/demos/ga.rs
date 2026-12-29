//! Genetic algorithm (GA) lineage on `Graph<Dag>` — evolutionary population
//! demo.
//!
//! The lineage of a GA population is modeled as a **DAG**: each individual is
//! a node ([`PayloadNode`]`<`[`Genome`]`>`), each link is a parent → child
//! relation, and a **crossover has two parents** — which creates diamonds
//! (two distinct directed paths between the same pair of nodes). The lineage
//! therefore satisfies [`Dag`] constraints but *not* the strict [`Multitree`]
//! ones: `Graph<Dag, …>`, not `Graph<Multitree>`.
//!
//! The demo lineage is built **fail-closed**: every link goes through the
//! validated [`Graph::link_weighted`], so a cycle would be refused outright
//! (generations make the lineage acyclic by construction). Link weights are
//! the **evaluation cost** of the child individual (`f64`) — in a GA,
//! evaluating fitness is the expensive step.
//!
//! Queries demonstrated on the lineage:
//!
//! - [`mixing_ancestors`]: [`Graph::lowest_common_ancestors`] — the most
//!   recent shared ancestors two individuals can be traced back to (mixing);
//! - [`parallel_pool`]: [`Graph::max_antichain`] — the largest set of
//!   individuals with no ancestor relation inside the set, i.e. the maximal
//!   pool evaluable in parallel (one worker per individual);
//! - [`critical_path`]: [`Graph::dag_longest_path_weighted`] — the parent →
//!   child chain with the highest cumulative evaluation cost;
//! - [`bottlenecks`]: [`Graph::immediate_dominators`] — individuals whose
//!   removal would disconnect part of the lineage (goulots);
//! - [`hubs`]: [`Graph::betweenness_centrality_normalized`] — individuals
//!   lying on many shortest lineage paths.

#![allow(clippy::unwrap_used, clippy::expect_used)] // dev code (examples): unwrap/expect allowed — F7, MR-4

use mirt_core::Dag;
use mirt_core::model::{Graph, PayloadNode};
use std::collections::HashMap;

/// A genome: a fixed-length gene vector plus its fitness.
///
/// Fitness is the sum of the gene values — a toy fitness function, enough
/// to give every individual a deterministic score.
#[derive(Debug, Clone, PartialEq)]
pub struct Genome {
    /// Gene values.
    pub genes: Vec<u8>,
    /// Fitness score (sum of the gene values).
    pub fitness: f64,
}

impl Genome {
    /// Create a genome from its genes; fitness is their sum.
    pub fn new(genes: Vec<u8>) -> Self {
        let fitness = genes.iter().map(|&g| f64::from(g)).sum();
        Genome { genes, fitness }
    }

    /// One-point crossover: `genes[..point]` from `a`, `genes[point..]`
    /// from `b`. Both genomes must have the same length and `point` must
    /// not exceed it (fixed demo inputs — asserted, not validated).
    pub fn crossover(a: &Genome, b: &Genome, point: usize) -> Genome {
        assert_eq!(
            a.genes.len(),
            b.genes.len(),
            "crossover needs equal lengths"
        );
        assert!(point <= a.genes.len(), "crossover point out of range");
        let mut genes = a.genes[..point].to_vec();
        genes.extend_from_slice(&b.genes[point..]);
        Genome::new(genes)
    }

    /// A mutated copy of this genome: `delta` is added (wrapping) to the
    /// gene at `index`.
    pub fn mutated(&self, index: usize, delta: u8) -> Genome {
        let mut genes = self.genes.clone();
        genes[index] = genes[index].wrapping_add(delta);
        Genome::new(genes)
    }

    /// Evaluation cost of this individual — always positive. This is the
    /// weight carried by its incoming parent → child links.
    pub fn eval_cost(&self) -> f64 {
        1.0 + self.fitness / 10.0
    }
}

/// The lineage graph type: individuals as [`PayloadNode`]`<`[`Genome`]`>`,
/// links weighted by the evaluation cost of the child (`f64`), under the
/// [`Dag`] constraints (crossovers create diamonds).
pub type Lineage = Graph<Dag, PayloadNode<Genome>, f64>;

/// Build the demo lineage — fixed topology and genomes, fully deterministic
/// (the "seed" is this source file; a real GA would draw them from a seeded
/// RNG). Fail-closed: nodes go through [`Graph::add_node`] and every link
/// through the validated [`Graph::link_weighted`] — an invalid link (cycle)
/// would be refused and the `expect` would panic, never silently accepted.
///
/// Topology (ids increase with generations):
///
/// ```text
/// 0 (initial population, virtual root)
/// ├── 1 (founder A) ── 3 (mutant) ───┐
/// │   └── 4 (mutant) ──┴── 6 (xover 3×4) ───┐
/// │       └──────────── 7 (xover 4×5) ──── 8 (xover 6×7) ── 9 (mutant)
/// └── 2 (founder B) ── 5 (mutant) ───┘
/// ```
///
/// Every crossover child has two parents, so the lineage contains diamonds
/// (e.g. `1 → 3 → 6` and `1 → 4 → 6`): it classifies as
/// [`ConstraintClass::Dag`](mirt_core::model::ConstraintClass::Dag), never
/// `Multitree`, and never `Cyclic`.
pub fn demo_lineage() -> Lineage {
    let mut g: Lineage = Graph::new();
    let initial = Genome::new(vec![]); // 0: initial population (virtual root)
    let founder_a = Genome::new(vec![1; 8]); // 1
    let founder_b = Genome::new(vec![2; 8]); // 2
    let mutant_a1 = founder_a.mutated(0, 1); // 3
    let mutant_a2 = founder_a.mutated(0, 2); // 4
    let mutant_b1 = founder_b.mutated(0, 1); // 5
    let child_6 = Genome::crossover(&mutant_a1, &mutant_a2, 4); // 6
    let child_7 = Genome::crossover(&mutant_a2, &mutant_b1, 4); // 7
    let child_8 = Genome::crossover(&child_6, &child_7, 4); // 8
    let champion = child_8.mutated(7, 1); // 9

    for (id, genome) in [
        (0, initial),
        (1, founder_a),
        (2, founder_b),
        (3, mutant_a1),
        (4, mutant_a2),
        (5, mutant_b1),
        (6, child_6),
        (7, child_7),
        (8, child_8),
        (9, champion),
    ] {
        g.add_node(PayloadNode::new(id, genome));
    }
    for (parent, child) in [
        (0, 1),
        (0, 2),
        (1, 3),
        (1, 4),
        (2, 5),
        (3, 6),
        (4, 6), // crossover: two parents → diamond
        (4, 7),
        (5, 7), // crossover
        (6, 8),
        (7, 8), // crossover
        (8, 9),
    ] {
        let cost = g
            .get(child)
            .expect("every child is added above")
            .payload()
            .eval_cost();
        g.link_weighted(parent, child, cost)
            .expect("lineage links are acyclic by construction");
    }
    g
}

/// Mixing query: the **lowest common ancestors** of individuals `a` and `b`
/// — the most recent shared ancestors their lineage can be traced back to
/// ([`Graph::lowest_common_ancestors`]). In a general DAG several
/// incomparable LCAs can exist; here the result is sorted by id.
pub fn mixing_ancestors(g: &Lineage, a: i64, b: i64) -> Vec<i64> {
    g.lowest_common_ancestors(a, b)
}

/// Parallel evaluation pool: a **maximum antichain** of the lineage
/// ([`Graph::max_antichain`]) — the largest set of individuals with no
/// ancestor relation inside the set, i.e. the maximal pool that can be
/// evaluated in parallel (one worker per individual). Ids sorted ascending.
pub fn parallel_pool(g: &Lineage) -> Vec<i64> {
    g.max_antichain()
}

/// Critical lineage: the parent → child chain with the highest cumulative
/// evaluation cost ([`Graph::dag_longest_path_weighted`], any start).
/// Returns the node ids of the chain and the total cost, or `None` on an
/// empty graph.
pub fn critical_path(g: &Lineage) -> Option<(Vec<i64>, f64)> {
    g.dag_longest_path_weighted(None)
}

/// Bottleneck individuals (goulots): for each individual, how many *other*
/// individuals it **immediately dominates** when the lineage is entered from
/// `root` ([`Graph::immediate_dominators`]) — removing it would disconnect
/// them from the root. Sorted by load (descending), then id (ascending).
pub fn bottlenecks(g: &Lineage, root: i64) -> Vec<(i64, usize)> {
    let idom = g.immediate_dominators(root);
    let mut load: HashMap<i64, usize> = HashMap::new();
    for (&v, &d) in &idom {
        if v != d {
            *load.entry(d).or_insert(0) += 1;
        }
    }
    let mut out: Vec<(i64, usize)> = load.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

/// Hub individuals: **normalized betweenness centrality**
/// ([`Graph::betweenness_centrality_normalized`]) — individuals lying on
/// many shortest lineage paths. Sorted by score (descending), then id
/// (ascending).
pub fn hubs(g: &Lineage) -> Vec<(i64, f64)> {
    let bc = g.betweenness_centrality_normalized();
    let mut out: Vec<(i64, f64)> = bc.into_iter().collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirt_core::model::ConstraintClass;

    #[test]
    fn lineage_classifies_as_dag_never_cyclic() {
        let g = demo_lineage();
        match g.classify_constraints() {
            ConstraintClass::Dag { diamond: (a, b) } => {
                // the witness must be a real diamond: at least two distinct
                // directed paths from a to b
                assert!(
                    g.count_paths(a, b) >= 2,
                    "witness ({a}, {b}) must have two distinct paths"
                );
            }
            other => panic!("lineage must classify as Dag, got {other:?}"),
        }
        // determinism: a second build classifies identically
        assert_eq!(
            g.classify_constraints(),
            demo_lineage().classify_constraints()
        );
    }

    #[test]
    fn lineage_is_acyclic_and_links_are_validated() {
        let g = demo_lineage();
        // fail-closed construction: the global validation (coherence,
        // acyclicity, constraint checks) passes
        assert!(g.validate_global().is_ok());
        assert!(!matches!(
            g.classify_constraints(),
            ConstraintClass::Cyclic { .. }
        ));
        // every link carries a positive evaluation cost
        assert_eq!(g.weights().len(), 12);
        for &w in g.weights().values() {
            assert!(w > 0.0, "evaluation cost must be positive, got {w}");
        }
    }

    #[test]
    fn max_antichain_is_deterministic_and_valid() {
        let g = demo_lineage();
        let pool = parallel_pool(&g);
        // deterministic across builds
        assert_eq!(pool, parallel_pool(&demo_lineage()));
        // a valid antichain: no ancestor relation inside the pool
        assert!(g.is_antichain(&pool));
        assert!(!pool.is_empty());
        // every pooled individual exists in the lineage
        for &id in &pool {
            assert!(g.get(id).is_some(), "pooled id {id} must exist");
        }
        // the pool is maximal: no individual can be added to it
        for &id in &g.all_ids() {
            if pool.contains(&id) {
                continue;
            }
            let mut extended = pool.clone();
            extended.push(id);
            assert!(
                !g.is_antichain(&extended),
                "pool is not maximal: {id} could be added"
            );
        }
    }

    #[test]
    fn mixing_ancestors_trace_crossovers() {
        let g = demo_lineage();
        // individuals 6 (xover 3×4) and 7 (xover 4×5) share individual 4
        assert_eq!(mixing_ancestors(&g, 6, 7), vec![4]);
        // individuals 3 (line of founder A) and 5 (line of founder B) only
        // share the initial population
        assert_eq!(mixing_ancestors(&g, 3, 5), vec![0]);
        // an ancestor query degenerates to the ancestor itself
        assert_eq!(mixing_ancestors(&g, 8, 9), vec![8]);
        // unknown ids yield no ancestor, no panic
        assert!(mixing_ancestors(&g, 42, 43).is_empty());
    }

    #[test]
    fn critical_path_is_deterministic_and_valid() {
        let g = demo_lineage();
        let (path, cost) = critical_path(&g).expect("non-empty lineage");
        // deterministic across builds (bit-identical f64)
        assert_eq!(
            (path.clone(), cost),
            critical_path(&demo_lineage()).expect("non-empty lineage")
        );
        // the path is a real parent → child chain
        assert!(path.len() >= 2);
        for w in path.windows(2) {
            assert!(
                g.has_child(w[0], w[1]),
                "path step {} -> {} must be a real link",
                w[0],
                w[1]
            );
        }
        // the reported cost is the sum of the link weights along the path
        let expected: f64 = path
            .windows(2)
            .map(|w| *g.edge_weight(w[0], w[1]).expect("real link has a weight"))
            .sum();
        assert!((cost - expected).abs() < 1e-9);
        // optimality: brute-force maximum over all parent → child chains
        // (the algorithm allows any start, so every chain is a candidate)
        let mut best = 0.0f64;
        for &start in &g.all_ids() {
            brute_force_best(&g, start, 0.0, &mut best);
        }
        assert!(
            (cost - best).abs() < 1e-9,
            "cost {cost} != brute force {best}"
        );
    }

    /// DFS enumerating every chain starting at `node`, accumulating the link
    /// weights; `best` holds the maximum total seen so far.
    fn brute_force_best(g: &Lineage, node: i64, acc: f64, best: &mut f64) {
        if acc > *best {
            *best = acc;
        }
        for &child in g.get(node).expect("node exists").children() {
            let w = *g.edge_weight(node, child).expect("real link has a weight");
            brute_force_best(g, child, acc + w, best);
        }
    }

    #[test]
    fn bottlenecks_and_hubs_are_deterministic() {
        let g = demo_lineage();
        let bn = bottlenecks(&g, 0);
        assert_eq!(bn, bottlenecks(&demo_lineage(), 0));
        // the initial population dominates the whole lineage but itself
        assert_eq!(bn.first().map(|&(id, _)| id), Some(0));
        // every dominated individual is reachable from the root
        let idom = g.immediate_dominators(0);
        assert_eq!(idom.len(), g.all_ids().len());

        let hb = hubs(&g);
        assert_eq!(hb, hubs(&demo_lineage()));
        assert_eq!(hb.len(), g.all_ids().len());
        // normalized scores stay within [0, 1]
        for &(_, score) in &hb {
            assert!((0.0..=1.0).contains(&score), "score {score} out of range");
        }
    }

    #[test]
    fn genome_operators_are_deterministic() {
        let a = Genome::new(vec![1, 2, 3, 4]);
        let b = Genome::new(vec![5, 6, 7, 8]);
        assert_eq!(a.fitness, 10.0);
        let x = Genome::crossover(&a, &b, 2);
        assert_eq!(x.genes, vec![1, 2, 7, 8]);
        assert_eq!(x.fitness, 18.0);
        let m = a.mutated(0, 10);
        assert_eq!(m.genes, vec![11, 2, 3, 4]);
        // evaluation cost is positive and grows with fitness
        assert!(a.eval_cost() > 0.0);
        assert!(b.eval_cost() > a.eval_cost());
    }
}
