//! OneMax genetic algorithm lineage on `Graph<Dag>` — the canonical GA
//! benchmark ("Hello World" of evolutionary computation).
//!
//! **OneMax problem**: given a bitstring of length L, maximize the number of
//! 1-bits. Fitness = count of `true` bits. Optimum = all-ones (fitness = L).
//! The problem is trivially simple, which makes it the standard first test
//! for any GA implementation — here it serves to validate the mirt lineage
//! machinery on a well-understood fitness landscape.
//!
//! The lineage is modeled as a **DAG**: each individual is a node
//! ([`PayloadNode`]`<`[`OneMaxGenome`]`>`), each link is a parent → child
//! relation, and a **crossover has two parents** — creating diamonds (two
//! distinct directed paths between the same pair of nodes). The lineage
//! therefore satisfies [`Dag`] constraints but *not* the strict [`Multitree`]
//! ones.
//!
//! This demo uses the **Radiate-inspired construction patterns** (v0.15.0,
//! PR #20–#23):
//!
//! - [`demo_lineage`] builds the initial population with [`GraphBuilder`] —
//!   declarative batch construction, **fail-closed**: the whole graph is
//!   validated by `validate_global()` at `build()` before being returned;
//! - [`apply_crossover_tx`] / [`apply_mutation_tx`] apply genetic operators
//!   as **atomic transactions** ([`Graph::transaction`], clone-on-write) —
//!   a failed operation leaves the lineage strictly unchanged.
//!
//! Link weights are the **evaluation cost** of the child individual (`f64`).
//! For OneMax, evaluation is O(L) regardless of content, so the cost is
//! constant (1.0) — the critical path then measures the deepest chain of
//! descent (most generations), not the most expensive one.
//!
//! Queries demonstrated on the lineage:
//!
//! - [`mixing_ancestors`]: [`Graph::lowest_common_ancestors`] — the most
//!   recent shared ancestors two individuals can be traced back to;
//! - [`parallel_pool`]: [`Graph::max_antichain`] — the largest set of
//!   individuals with no ancestor relation inside the set, i.e. the maximal
//!   pool evaluable in parallel;
//! - [`critical_path`]: [`Graph::dag_longest_path_weighted`] — the parent →
//!   child chain with the highest cumulative evaluation cost (here: the
//!   most generations of descent);
//! - [`bottlenecks`]: [`Graph::immediate_dominators`] — individuals whose
//!   removal would disconnect part of the lineage;
//! - [`hubs`]: [`Graph::betweenness_centrality_normalized`] — individuals
//!   lying on many shortest lineage paths;
//! - [`fitness_progression`]: trace the fitness improvement along the
//!   critical path to the optimum.

#![allow(clippy::unwrap_used, clippy::expect_used)] // dev code (examples): unwrap/expect allowed — F7, MR-4

use mirt_core::Dag;
use mirt_core::builder::GraphBuilder;
use mirt_core::model::{Graph, PayloadNode};
use mirt_core::transaction::TxError;
use std::collections::HashMap;

/// A OneMax genome: a fixed-length bitstring plus its fitness (count of
/// 1-bits). The optimum is the all-ones bitstring (fitness = L).
#[derive(Debug, Clone, PartialEq)]
pub struct OneMaxGenome {
    /// Bit values (`true` = 1, `false` = 0).
    pub bits: Vec<bool>,
    /// Fitness score: number of 1-bits.
    pub fitness: u32,
}

impl OneMaxGenome {
    /// Create a genome from its bits; fitness is the count of `true` bits.
    pub fn new(bits: Vec<bool>) -> Self {
        let fitness = bits.iter().filter(|&&b| b).count() as u32;
        OneMaxGenome { bits, fitness }
    }

    /// Create a genome from a string of '0' and '1' characters.
    ///
    /// # Panics
    /// Panics if any character is not '0' or '1' (fixed demo inputs).
    pub fn from_str(s: &str) -> Self {
        let bits: Vec<bool> = s
            .chars()
            .map(|c| match c {
                '0' => false,
                '1' => true,
                _ => panic!("OneMax genome string must contain only '0' and '1', got '{c}'"),
            })
            .collect();
        Self::new(bits)
    }

    /// One-point crossover: `bits[..point]` from `a`, `bits[point..]` from
    /// `b`. Both genomes must have the same length and `point` must not
    /// exceed it (fixed demo inputs — asserted, not validated).
    pub fn crossover(a: &OneMaxGenome, b: &OneMaxGenome, point: usize) -> OneMaxGenome {
        assert_eq!(
            a.bits.len(),
            b.bits.len(),
            "crossover needs equal lengths"
        );
        assert!(point <= a.bits.len(), "crossover point out of range");
        let mut bits = a.bits[..point].to_vec();
        bits.extend_from_slice(&b.bits[point..]);
        OneMaxGenome::new(bits)
    }

    /// A mutated copy of this genome: the bit at `index` is flipped.
    pub fn mutated(&self, index: usize) -> OneMaxGenome {
        let mut bits = self.bits.clone();
        bits[index] = !bits[index];
        OneMaxGenome::new(bits)
    }

    /// Evaluation cost of this individual — constant 1.0 for OneMax
    /// (counting bits is O(L) regardless of content). This is the weight
    /// carried by its incoming parent → child links.
    pub fn eval_cost(&self) -> f64 {
        1.0
    }

    /// Render the bitstring as a string of '0' and '1' characters.
    pub fn display_bits(&self) -> String {
        self.bits
            .iter()
            .map(|&b| if b { '1' } else { '0' })
            .collect()
    }

    /// The optimal fitness for a genome of this length (all bits set).
    pub fn max_fitness(&self) -> u32 {
        self.bits.len() as u32
    }
}

/// The lineage graph type: individuals as [`PayloadNode`]`<`[`OneMaxGenome`]`>`,
/// links weighted by the evaluation cost of the child (`f64`), under the
/// [`Dag`] constraints (crossovers create diamonds).
pub type Lineage = Graph<Dag, PayloadNode<OneMaxGenome>, f64>;

/// Build the demo OneMax lineage with [`GraphBuilder`] — declarative,
/// **fail-closed** batch construction (Radiate-inspired pattern, v0.15.0
/// phase 2). All nodes and links are accumulated in a journal, then
/// materialized and validated by `validate_global()` at `build()` — an
/// invalid graph is never returned.
///
/// Fixed topology and genomes, fully deterministic (the "seed" is this
/// source file; a real GA would draw them from a seeded RNG).
///
/// Genome length L = 8. Topology (ids increase with generations):
///
/// ```text
/// 0 (root, virtual)
/// ├── 1 "10101010" f=4 ── 3 "11101010" f=5 ───┐
/// │   └── 4 "10111010" f=5 ──┴── 6 "11111010" f=6 ───┐
/// │       └──────────── 7 "10110101" f=5 ────────── 8 "11110101" f=6 ── 9 "11111101" f=7 ── 10 "11111111" f=8 ★
/// └── 2 "01010101" f=4 ── 5 "11010101" f=5 ───┘
/// ```
///
/// Every crossover child has two parents, so the lineage contains diamonds
/// (e.g. `1 → 3 → 6` and `1 → 4 → 6`): it classifies as
/// [`ConstraintClass::Dag`](mirt_core::model::ConstraintClass::Dag), never
/// `Multitree`, and never `Cyclic`. Individual 10 reaches the OneMax optimum
/// (all 8 bits set, fitness = 8).
pub fn demo_lineage() -> Lineage {
    let root = OneMaxGenome::new(vec![]); // 0: virtual root
    let founder_a = OneMaxGenome::from_str("10101010"); // 1, f=4
    let founder_b = OneMaxGenome::from_str("01010101"); // 2, f=4
    let mutant_a1 = founder_a.mutated(1); // 3: "11101010", f=5
    let mutant_a2 = founder_a.mutated(3); // 4: "10111010", f=5
    let mutant_b1 = founder_b.mutated(0); // 5: "11010101", f=5
    let child_6 = OneMaxGenome::crossover(&mutant_a1, &mutant_a2, 2); // 6: "11111010", f=6
    let child_7 = OneMaxGenome::crossover(&mutant_a2, &mutant_b1, 4); // 7: "10110101", f=5
    let child_8 = OneMaxGenome::crossover(&child_6, &child_7, 4); // 8: "11110101", f=6
    let child_9 = child_8.mutated(4); // 9: "11111101", f=7
    let champion = child_9.mutated(6); // 10: "11111111", f=8 ★ optimum

    let genomes = [
        (0, root),
        (1, founder_a),
        (2, founder_b),
        (3, mutant_a1),
        (4, mutant_a2),
        (5, mutant_b1),
        (6, child_6),
        (7, child_7),
        (8, child_8),
        (9, child_9),
        (10, champion),
    ];
    let links = [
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
        (9, 10),
    ];

    let mut builder: GraphBuilder<Dag, PayloadNode<OneMaxGenome>, f64> = GraphBuilder::new();
    for (id, genome) in &genomes {
        builder
            .add_node(PayloadNode::new(*id, genome.clone()))
            .expect("demo ids are unique");
    }
    for &(parent, child) in &links {
        let cost = genomes
            .iter()
            .find(|(id, _)| *id == child)
            .expect("every child is declared above")
            .1
            .eval_cost();
        builder.link_weighted(parent, child, cost);
    }
    builder.build().expect("demo lineage is a valid DAG")
}

/// Apply a **crossover** as an atomic transaction (Radiate-inspired pattern,
/// v0.15.0 phase 3): the child node and its two parent links are added on a
/// private clone; `commit_with(validate_global)` guarantees the whole
/// lineage is still a valid DAG before writing back. On any error the
/// original lineage is **strictly unchanged**.
///
/// Returns the child's fitness on success.
pub fn apply_crossover_tx(
    g: &mut Lineage,
    parent_a: i64,
    parent_b: i64,
    child_id: i64,
    point: usize,
) -> Result<u32, TxError<i64>> {
    let mut tx = g.transaction();
    let genome_a = tx
        .graph()
        .get(parent_a)
        .expect("parent_a exists")
        .payload()
        .clone();
    let genome_b = tx
        .graph()
        .get(parent_b)
        .expect("parent_b exists")
        .payload()
        .clone();
    let child = OneMaxGenome::crossover(&genome_a, &genome_b, point);
    let fitness = child.fitness;
    let cost = child.eval_cost();
    tx.add_node(PayloadNode::new(child_id, child))?;
    tx.link_weighted(parent_a, child_id, cost)
        .expect("parent_a → child link is valid");
    tx.link_weighted(parent_b, child_id, cost)
        .expect("parent_b → child link is valid");
    tx.commit_with(|graph| graph.validate_global())?;
    Ok(fitness)
}

/// Apply a **mutation** as an atomic transaction: the mutated child node and
/// its parent link are added on a private clone; `commit_with(validate_global)`
/// guarantees the whole lineage is still a valid DAG before writing back.
/// On any error the original lineage is **strictly unchanged**.
///
/// Returns the child's fitness on success.
pub fn apply_mutation_tx(
    g: &mut Lineage,
    parent: i64,
    child_id: i64,
    bit_index: usize,
) -> Result<u32, TxError<i64>> {
    let mut tx = g.transaction();
    let genome = tx
        .graph()
        .get(parent)
        .expect("parent exists")
        .payload()
        .clone();
    let child = genome.mutated(bit_index);
    let fitness = child.fitness;
    let cost = child.eval_cost();
    tx.add_node(PayloadNode::new(child_id, child))?;
    tx.link_weighted(parent, child_id, cost)
        .expect("parent → child link is valid");
    tx.commit_with(|graph| graph.validate_global())?;
    Ok(fitness)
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
/// For OneMax the cost is constant (1.0 per evaluation), so this is the
/// chain with the most links — the deepest descent in generations.
/// Returns the node ids of the chain and the total cost, or `None` on an
/// empty graph.
pub fn critical_path(g: &Lineage) -> Option<(Vec<i64>, f64)> {
    g.dag_longest_path_weighted(None)
}

/// Bottleneck individuals: for each individual, how many *other*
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

/// Fitness progression along a path: for each node id in `path`, return
/// `(id, bitstring, fitness)`. Useful to visualize how fitness improves
/// along the critical lineage toward the optimum.
pub fn fitness_progression(g: &Lineage, path: &[i64]) -> Vec<(i64, String, u32)> {
    path.iter()
        .map(|&id| {
            let genome = g
                .get(id)
                .expect("path node exists")
                .payload();
            (id, genome.display_bits(), genome.fitness)
        })
        .collect()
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
                assert!(
                    g.count_paths(a, b) >= 2,
                    "witness ({a}, {b}) must have two distinct paths"
                );
            }
            other => panic!("lineage must classify as Dag, got {other:?}"),
        }
        assert_eq!(
            g.classify_constraints(),
            demo_lineage().classify_constraints()
        );
    }

    #[test]
    fn lineage_is_acyclic_and_links_are_validated() {
        let g = demo_lineage();
        assert!(g.validate_global().is_ok());
        assert!(!matches!(
            g.classify_constraints(),
            ConstraintClass::Cyclic { .. }
        ));
        assert_eq!(g.weights().len(), 13);
        for &w in g.weights().values() {
            assert!(w > 0.0, "evaluation cost must be positive, got {w}");
        }
    }

    #[test]
    fn champion_reaches_onemax_optimum() {
        let g = demo_lineage();
        let champion = g.get(10).expect("champion exists").payload();
        assert_eq!(champion.display_bits(), "11111111");
        assert_eq!(champion.fitness, 8);
        assert_eq!(champion.fitness, champion.max_fitness());
    }

    #[test]
    fn fitness_improves_along_critical_path() {
        let g = demo_lineage();
        let (path, _) = critical_path(&g).expect("non-empty lineage");
        let progression = fitness_progression(&g, &path);
        for w in progression.windows(2) {
            assert!(
                w[1].2 >= w[0].2,
                "fitness must not decrease: {:?} -> {:?}",
                w[0],
                w[1]
            );
        }
    }

    #[test]
    fn max_antichain_is_deterministic_and_valid() {
        let g = demo_lineage();
        let pool = parallel_pool(&g);
        assert_eq!(pool, parallel_pool(&demo_lineage()));
        assert!(g.is_antichain(&pool));
        assert!(!pool.is_empty());
        for &id in &pool {
            assert!(g.get(id).is_some(), "pooled id {id} must exist");
        }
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
        assert_eq!(mixing_ancestors(&g, 6, 7), vec![4]);
        assert_eq!(mixing_ancestors(&g, 3, 5), vec![0]);
        assert_eq!(mixing_ancestors(&g, 9, 10), vec![9]);
        assert!(mixing_ancestors(&g, 42, 43).is_empty());
    }

    #[test]
    fn critical_path_is_deterministic_and_valid() {
        let g = demo_lineage();
        let (path, cost) = critical_path(&g).expect("non-empty lineage");
        assert_eq!(
            (path.clone(), cost),
            critical_path(&demo_lineage()).expect("non-empty lineage")
        );
        assert!(path.len() >= 2);
        for w in path.windows(2) {
            assert!(
                g.has_child(w[0], w[1]),
                "path step {} -> {} must be a real link",
                w[0],
                w[1]
            );
        }
        assert_eq!(cost, (path.len() - 1) as f64);
        assert_eq!(path.last(), Some(&10));
    }

    #[test]
    fn bottlenecks_and_hubs_are_deterministic() {
        let g = demo_lineage();
        let bn = bottlenecks(&g, 0);
        assert_eq!(bn, bottlenecks(&demo_lineage(), 0));
        assert_eq!(bn.first().map(|&(id, _)| id), Some(0));
        let idom = g.immediate_dominators(0);
        assert_eq!(idom.len(), g.all_ids().len());

        let hb = hubs(&g);
        assert_eq!(hb, hubs(&demo_lineage()));
        assert_eq!(hb.len(), g.all_ids().len());
        for &(_, score) in &hb {
            assert!((0.0..=1.0).contains(&score), "score {score} out of range");
        }
    }

    #[test]
    fn onemax_genome_operators_are_deterministic() {
        let a = OneMaxGenome::from_str("1010");
        let b = OneMaxGenome::from_str("0101");
        assert_eq!(a.fitness, 2);
        assert_eq!(b.fitness, 2);

        let x = OneMaxGenome::crossover(&a, &b, 2);
        assert_eq!(x.display_bits(), "1001");
        assert_eq!(x.fitness, 2);

        let m = a.mutated(1);
        assert_eq!(m.display_bits(), "1110");
        assert_eq!(m.fitness, 3);

        assert_eq!(a.eval_cost(), 1.0);
        assert_eq!(b.eval_cost(), 1.0);

        let c = OneMaxGenome::from_str("11111111");
        assert_eq!(c.fitness, 8);
        assert_eq!(c.max_fitness(), 8);
        assert_eq!(c.display_bits(), "11111111");
    }

    #[test]
    fn fitness_progression_traces_improvement() {
        let g = demo_lineage();
        let path = vec![0, 1, 3, 6, 8, 9, 10];
        let prog = fitness_progression(&g, &path);
        assert_eq!(prog.len(), 7);
        assert_eq!(prog[0].2, 0);
        assert_eq!(prog[6].2, 8);
        assert_eq!(prog[6].1, "11111111");
    }

    // ── Radiate-pattern tests: GraphBuilder + transactions ──────────────

    #[test]
    fn builder_produces_same_graph_as_direct_construction() {
        // The GraphBuilder-built lineage must be identical to what the
        // old link-by-link construction produced: same nodes, same links.
        let g = demo_lineage();
        assert_eq!(g.all_ids().len(), 11);
        assert_eq!(g.weights().len(), 13);
        assert!(g.validate_global().is_ok());
    }

    #[test]
    fn crossover_tx_adds_child_with_two_parent_links() {
        let mut g = demo_lineage();
        // Crossover between individuals 9 ("11111101") and 6 ("11111010")
        // at point 4 → "11111010" (takes first 4 bits from 9, last 4 from 6)
        let fitness =
            apply_crossover_tx(&mut g, 9, 6, 11, 4).expect("crossover tx succeeds");
        assert_eq!(fitness, 6);
        let child = g.get(11).expect("child 11 exists").payload();
        assert_eq!(child.display_bits(), "11111010");
        // Two parent links created the diamond
        assert!(g.has_child(9, 11));
        assert!(g.has_child(6, 11));
        assert!(g.validate_global().is_ok());
    }

    #[test]
    fn mutation_tx_adds_child_with_one_parent_link() {
        let mut g = demo_lineage();
        // Mutate individual 9 ("11111101") at bit 6 (the only 0) → "11111111" (optimum!)
        let fitness = apply_mutation_tx(&mut g, 9, 11, 6).expect("mutation tx succeeds");
        assert_eq!(fitness, 8);
        let child = g.get(11).expect("child 11 exists").payload();
        assert_eq!(child.display_bits(), "11111111");
        assert!(g.has_child(9, 11));
        assert!(g.validate_global().is_ok());
    }

    #[test]
    fn crossover_tx_duplicate_child_id_leaves_lineage_unchanged() {
        let mut g = demo_lineage();
        let ids_before = g.all_ids();
        let links_before = g.weights().len();
        // Attempt to add a child with an existing id → TxError, no change
        let result = apply_crossover_tx(&mut g, 9, 6, 10, 4);
        assert!(result.is_err());
        assert_eq!(g.all_ids(), ids_before);
        assert_eq!(g.weights().len(), links_before);
        assert!(g.validate_global().is_ok());
    }

    #[test]
    fn mutation_tx_unknown_parent_panics_but_lineage_unchanged() {
        // The .expect("parent exists") inside apply_mutation_tx panics on
        // unknown parent — but since the transaction is dropped without
        // commit, the original lineage is strictly unchanged.
        let mut g = demo_lineage();
        let ids_before = g.all_ids();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            apply_mutation_tx(&mut g, 999, 11, 0)
        }));
        assert!(result.is_err());
        assert_eq!(g.all_ids(), ids_before);
        assert!(g.validate_global().is_ok());
    }

    #[test]
    fn transaction_evolution_extends_lineage_to_new_optimum() {
        // Simulate one more generation: start from a lineage that hasn't
        // reached the optimum yet, then evolve via transactions.
        let mut g = demo_lineage();
        // Remove the champion (node 10) to simulate an earlier generation
        {
            let mut tx = g.transaction();
            tx.remove_node(10).expect("node 10 exists");
            tx.commit();
        }
        assert!(g.get(10).is_none());
        // Now re-evolve: mutate node 9 at bit 6 → optimum via transaction
        let fitness = apply_mutation_tx(&mut g, 9, 10, 6).expect("evolution tx succeeds");
        assert_eq!(fitness, 8);
        let champion = g.get(10).expect("champion re-created").payload();
        assert_eq!(champion.display_bits(), "11111111");
        assert!(g.validate_global().is_ok());
    }
}
