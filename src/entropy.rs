//! Information-theory measures on a constrained graph: degree entropies and
//! the random-walk entropy rate.
//!
//! - `out_degree_entropy` / `in_degree_entropy`: Shannon entropy (bits) of the
//!   degree histograms — detect hubs (high in-degree concentration) and
//!   orphans, comparable across graphs via the normalized variant.
//! - `random_walk_entropy_rate`: entropy per step of a random walk on the
//!   graph (stationary distribution by lazy power iteration, which converges
//!   even on periodic graphs; dangling nodes self-loop, dangling child ids
//!   are ignored). Near 0 on tree-like/DAG-ish graphs (walks end in sinks),
//!   high on well-connected cyclic graphs — a "navigability" measure.
//!
//! Refs: Shannon 1948 (*A Mathematical Theory of Communication*).

use std::collections::HashMap;

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

/// Shannon entropy (bits) of a histogram `counts` (values summed to n).
fn shannon(counts: &HashMap<usize, usize>) -> f64 {
    let n: usize = counts.values().sum();
    if n == 0 {
        return 0.0;
    }
    let n = n as f64;
    -counts
        .values()
        .map(|&c| {
            let p = c as f64 / n;
            if p > 0.0 { p * p.log2() } else { 0.0 }
        })
        .sum::<f64>()
}

/// Self-loop probability mixed into the power iteration of
/// [`Graph::random_walk_entropy_rate`] (lazy chain: at each step the walk
/// stays put with probability α = 0.15 — the PageRank-style *lazy/teleport*
/// probability, **not** the classic PageRank damping factor, which is 0.85).
/// Makes the iterated chain aperiodic so that π converges even
/// on periodic graphs; the entropy rate itself is still computed on the
/// original transition matrix.
const LAZY_WALK_ALPHA: f64 = 0.15;

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Shannon entropy (bits) of the **out-degree** histogram: how spread the
    /// "number of outgoing links per node" is across the graph.
    #[must_use]
    pub fn out_degree_entropy(&self) -> f64 {
        let mut hist: HashMap<usize, usize> = HashMap::new();
        for &id in self.nodes().keys() {
            *hist.entry(self.children(id).len()).or_insert(0) += 1;
        }
        shannon(&hist)
    }

    /// Shannon entropy (bits) of the **in-degree** histogram: high when
    /// incoming references are concentrated on few hub nodes. The in-degree
    /// of a node is its number of **existing** parents (dangling parent ids
    /// are ignored, fail-closed — see the F3 probe in
    /// `tests/p0_algo_panics.rs`); nodes with no existing parent count toward
    /// the degree-0 bucket.
    ///
    /// Note (MAJOR fix 2026-12-29): the histogram is built directly from each
    /// node's parent count. The previous implementation accumulated a map
    /// `parent → number of nodes listing it as parent`, which is the parent's
    /// **out**-degree — it computed the out-degree entropy (1.5 bit instead of
    /// 0.811278 bit on the asymmetric fixture `1→2, 1→3, 2→4`; oracle test:
    /// `probe_in_degree_entropy_asymmetric_oracle`).
    #[must_use]
    pub fn in_degree_entropy(&self) -> f64 {
        let mut hist: HashMap<usize, usize> = HashMap::new();
        for &id in self.nodes().keys() {
            // Fail-closed (MR-2, backlog note 119 F3) : ne compter que les
            // parents qui sont eux-mêmes des nœuds. Un id parent pendant
            // (constructible via le bypass crate `adj_mut_raw`, chantier A2
            // note 126) est ignoré et ne fausse pas l'histogramme.
            let indeg = self
                .parents(id)
                .iter()
                .filter(|p| self.nodes().contains_key(p))
                .count();
            *hist.entry(indeg).or_insert(0) += 1;
        }
        shannon(&hist)
    }

    /// In-degree entropy normalized to `[0, 1]` by `log2(n)` — comparable
    /// across graphs of different sizes. 0.0 for empty/singleton graphs.
    #[must_use]
    pub fn normalized_in_degree_entropy(&self) -> f64 {
        let n = self.nodes().len();
        if n <= 1 {
            return 0.0;
        }
        self.in_degree_entropy() / (n as f64).log2()
    }

    /// Entropy rate (bits/step) of a random walk following outgoing links
    /// uniformly; dangling nodes self-loop. The stationary distribution π is
    /// estimated by power iteration (`iterations` rounds; ~200 is plenty for
    /// small graphs) on the **lazy** chain `π ← α·π + (1-α)·π·P` (α = 0.15):
    /// the added self-loop probability makes the chain aperiodic, so the
    /// iteration converges even on periodic graphs (e.g. even cycles or
    /// bipartite link sets), where plain `π·P` oscillates forever and never
    /// reaches π. The lazy chain has the same stationary distributions as
    /// `P`, and the rate below is still computed on the original `P`, so the
    /// returned value is the entropy rate of the actual walk — an
    /// approximation that converges geometrically with `iterations`.
    /// 0.0 on an empty graph.
    ///
    /// Fail-closed on incoherent graphs (ids injected through low-level
    /// bypasses such as the crate-internal `adj_mut_raw` or
    /// [`Graph::get_mut`]): a dangling
    /// **child** id is ignored and the row is renormalized over the *existing*
    /// children — symmetric with [`Graph::in_degree_entropy`], which ignores
    /// dangling parents — and a node with no existing child (dangling node,
    /// or all children dangling) gets a self-loop. The transition matrix thus
    /// stays row-stochastic and no probability mass is silently lost.
    ///
    /// Note: mirt graphs are acyclic by construction, so walks are absorbed at
    /// sinks and the rate is ≈ 0 — use it on the raw (pre-rejection) link set
    /// to compare tree-like vs cyclic structures.
    ///
    /// # Complexity
    /// O(`iterations` · n²) time and O(n²) memory (dense transition matrix)
    /// for n nodes — intended for small graphs.
    #[must_use]
    pub fn random_walk_entropy_rate(&self, iterations: usize) -> f64 {
        let ids: Vec<Ix> = self.all_ids();
        let n = ids.len();
        if n == 0 {
            return 0.0;
        }
        let idx: HashMap<Ix, usize> = ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        // Row-stochastic transition matrix. Dangling child ids (not nodes)
        // are ignored; the row is normalized over the existing children so
        // its sum stays exactly 1. No existing child -> self-loop.
        let mut p = vec![vec![0.0f64; n]; n];
        for &id in &ids {
            let i = idx[&id];
            let children = self.children(id);
            let mut existing = 0usize;
            for &c in children {
                if idx.contains_key(&c) {
                    existing += 1;
                }
            }
            if existing == 0 {
                p[i][i] = 1.0;
            } else {
                let w = 1.0 / existing as f64;
                for &c in children {
                    if let Some(&j) = idx.get(&c) {
                        p[i][j] += w;
                    }
                }
            }
        }
        // Stationary distribution by power iteration on the lazy chain
        // π ← LAZY_WALK_ALPHA·π + (1-LAZY_WALK_ALPHA)·π·P: aperiodic, hence
        // convergent even when P is periodic (the −1 eigenvalue of a
        // period-2 chain maps to 2α−1 = −0.7). Same stationary distribution
        // as P, so the entropy rate below can still use the original P.
        let mut pi = vec![1.0 / n as f64; n];
        for _ in 0..iterations {
            let mut next = vec![0.0f64; n];
            for i in 0..n {
                for j in 0..n {
                    if p[i][j] > 0.0 {
                        next[j] += pi[i] * p[i][j];
                    }
                }
            }
            for i in 0..n {
                pi[i] = LAZY_WALK_ALPHA * pi[i] + (1.0 - LAZY_WALK_ALPHA) * next[i];
            }
        }
        // entropy rate H = -Σ_i π_i Σ_j P_ij log2 P_ij
        -pi.iter()
            .enumerate()
            .map(|(i, &pi_i)| {
                pi_i * p[i]
                    .iter()
                    .map(|&pij| if pij > 0.0 { pij * pij.log2() } else { 0.0 })
                    .sum::<f64>()
            })
            .sum::<f64>()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::model::Node;

    fn star() -> Graph {
        // center 1 -> leaves 2,3,4
        let mut g: Graph = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(1, 4).unwrap();
        g
    }

    fn path3() -> Graph {
        // 1 -> 2 -> 3
        let mut g: Graph = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        g
    }

    fn h2(p: f64) -> f64 {
        if p <= 0.0 || p >= 1.0 {
            0.0
        } else {
            -(p * p.log2() + (1.0 - p) * (1.0 - p).log2())
        }
    }

    fn bowtie() -> Graph {
        // 1 -> {2, 3}, 2 -> 1, 3 -> 1. The back-edges 2 -> 1 and 3 -> 1 are
        // injected through the low-level raw adjacency bypass
        // (`adj_mut_raw`, chantier A2) because `Graph::link` rejects cycles
        // by construction (same pattern as the cycle-closing tests in
        // src/model.rs).
        let mut g: Graph = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.adj_mut_raw(2).unwrap().children.push(1);
        g.adj_mut_raw(3).unwrap().children.push(1);
        g
    }

    /// Moved from tests/p0_algo_panics.rs (chantier A2, arbitrage #5) —
    /// probe F3: `in_degree_entropy` must not panic (underflow `usize` on
    /// `nodes().len() - indeg.len()`) when **dangling** parent ids inflate
    /// `indeg` beyond the node count. The fixture needs the crate-internal
    /// raw adjacency bypass `adj_mut_raw`. Post-fix: dangling parents are
    /// ignored → histogram {0: 2} → entropy 0.0.
    #[test]
    fn probe_in_degree_entropy_dangling_parents_never_panics() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        {
            let a = g.adj_mut_raw(1).expect("nœud 1 présent");
            a.parents.push(98);
            a.parents.push(99);
            a.parents.push(100); // 3 parents pendants → indeg.len()=3 > nodes().len()=2
        }
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| g.in_degree_entropy()));
        match result {
            Ok(h) => {
                assert!(h.is_finite(), "PROBE F3: entropie non finie: {h}");
                assert_eq!(
                    h, 0.0,
                    "PROBE F3: parents pendants ignorés → 2 nœuds de degré entrant 0 → entropie 0.0, obtenu {h}"
                );
            }
            Err(_) => panic!(
                "PROBE F3: in_degree_entropy a paniqué (underflow usize) au lieu de retourner une valeur"
            ),
        }
    }

    #[test]
    fn degree_entropies_on_star_and_path() {
        let s = star();
        // out-degree histogram {3:1, 0:3} -> H = h2(1/4)
        assert!((s.out_degree_entropy() - h2(0.25)).abs() < 1e-12);
        // in-degree histogram {1:3, 0:1} -> same value
        assert!((s.in_degree_entropy() - h2(0.25)).abs() < 1e-12);
        assert!((s.normalized_in_degree_entropy() - h2(0.25) / 2.0).abs() < 1e-12);

        let p = path3();
        // out-degree histogram {1:2, 0:1} -> H = h2(1/3)
        assert!((p.out_degree_entropy() - h2(1.0 / 3.0)).abs() < 1e-12);
        assert!((p.in_degree_entropy() - h2(1.0 / 3.0)).abs() < 1e-12);
    }

    #[test]
    fn edge_cases_and_walk_rate() {
        let empty: Graph = Graph::new();
        assert_eq!(empty.out_degree_entropy(), 0.0);
        assert_eq!(empty.in_degree_entropy(), 0.0);
        assert_eq!(empty.normalized_in_degree_entropy(), 0.0);
        assert_eq!(empty.random_walk_entropy_rate(50), 0.0);

        let single: Graph = {
            let mut g: Graph = Graph::new();
            g.add_node(Node::new(1, "solo"));
            g
        };
        assert_eq!(single.normalized_in_degree_entropy(), 0.0);
        // self-loop via dangling rule -> deterministic walk -> 0 bits
        assert_eq!(single.random_walk_entropy_rate(50), 0.0);

        // star: leaves are dangling -> self-loops -> walk absorbed, rate 0
        let s = star();
        assert!(s.random_walk_entropy_rate(200).abs() < 1e-9);

        // mirt graphs are acyclic by construction: any random walk is absorbed
        // at sinks (dangling self-loops), so the entropy rate is ~0 — the
        // measure is meaningful when comparing structures *before* cycle
        // rejection (e.g. raw vault links), where it separates tree-like
        // (≈0) from well-connected cyclic (high) graphs.
        let p = path3();
        assert!(p.random_walk_entropy_rate(200).abs() < 1e-9);
    }

    #[test]
    fn walk_rate_converges_on_periodic_bowtie_any_parity() {
        // Period-2 chain: plain power iteration oscillates on π₁ between 1/3
        // and 2/3 (H = 0.333/0.667 depending on the parity of `iterations`)
        // and never reaches the stationary value. Stationary π = (1/2, 1/4,
        // 1/4); only node 1 has a non-deterministic row (1/2, 1/2) ->
        // H = 0.5 bit exactly.
        let g = bowtie();
        let h200 = g.random_walk_entropy_rate(200);
        let h201 = g.random_walk_entropy_rate(201);
        assert!(
            (h200 - 0.5).abs() < 1e-9,
            "bowtie iterations=200 -> H={h200}, attendu 0.5 bit (π stationnaire (1/2,1/4,1/4))"
        );
        assert!(
            (h201 - 0.5).abs() < 1e-9,
            "bowtie iterations=201 -> H={h201}, attendu 0.5 bit (indépendant de la parité)"
        );
        assert!(
            (h200 - h201).abs() < 1e-12,
            "bowtie: H dépend de la parité de iterations (200 -> {h200}, 201 -> {h201})"
        );
        for it in [100usize, 500, 501, 1001] {
            let h = g.random_walk_entropy_rate(it);
            assert!(
                (h - 0.5).abs() < 1e-9,
                "bowtie iterations={it} -> H={h}, attendu 0.5 bit"
            );
        }
    }

    #[test]
    fn walk_rate_dangling_child_keeps_matrix_stochastic() {
        // Bowtie + dangling child 99 on node 1 (low-level bypass). Before the
        // fix the row summed to 2/3 (sub-stochastic), π lost mass at each
        // round and the rate collapsed to 0.0. Fail-closed contract: the
        // dangling link is ignored and the row is renormalized over the
        // existing children -> same rate as the plain bowtie, 0.5 bit.
        let mut g = bowtie();
        g.adj_mut_raw(1).unwrap().children.push(99);
        for it in [200usize, 500] {
            let h = g.random_walk_entropy_rate(it);
            assert!(
                (h - 0.5).abs() < 1e-9,
                "bowtie + enfant pendant 99, iterations={it} -> H={h}, attendu 0.5 bit (lien pendant ignoré, ligne renormalisée)"
            );
        }
    }

    #[test]
    fn walk_rate_all_children_dangling_falls_back_to_self_loop() {
        // Node 2's only child is dangling -> no existing child -> dangling-node
        // rule: self-loop. The walk 1 -> 2 -> 2 -> ... is deterministic ->
        // H = 0.
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link(1, 2).unwrap();
        g.adj_mut_raw(2).unwrap().children.push(99);
        let h = g.random_walk_entropy_rate(200);
        assert!(
            h.abs() < 1e-12,
            "self-loop de repli attendu (H=0), obtenu H={h}"
        );
    }
}
