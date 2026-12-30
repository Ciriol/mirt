//! Centrality measures on a constrained multitree/DAG.
//!
//! The betweenness centrality of a node `v` sums, over all ordered pairs
//! `(s, t)` with `s != v != t`, the fraction of shortest paths from `s` to
//! `t` that pass through `v`. It highlights the nodes that concentrate
//! traffic — bottlenecks in a network, hubs in a knowledge graph, critical
//! intermediaries in a task plan.
//!
//! The implementation is Brandes' O(V·E) algorithm for **unweighted**
//! directed graphs: a BFS from every source counts shortest paths and
//! predecessors, then dependencies are accumulated in reverse BFS order.
//! It works on any [`Graph`]; mirt graphs are acyclic by construction,
//! which keeps the BFS simple, but the algorithm itself is general.
//!
//! Closeness, harmonic and degree centralities are also provided, with
//! **incoming semantics** for directed graphs (distances *from* other nodes
//! *to* `v` — the networkx directed default): closeness uses the
//! Wasserman–Faust improved scaling for unreachable nodes, harmonic sums
//! reciprocal distances (robust to disconnected graphs), degree normalizes
//! in/out degrees by `n-1`.
//!
//! Eigenvector centrality is deliberately absent: a DAG adjacency matrix is
//! nilpotent (all eigenvalues 0), so power iteration is degenerate and
//! networkx itself fails to converge on DAGs.
//!
//! Refs: Brandes, "A Faster Algorithm for Betweenness Centrality",
//! *Journal of Mathematical Sociology* 25(2), 2001; Sabidussi, "The
//! centrality index of a graph", *Psychometrika* 31(4), 1966; Wasserman &
//! Faust, *Social Network Analysis*, 1994 (improved closeness scaling);
//! Freeman, "Centrality in social networks conceptual clarification",
//! *Social Networks* 1(3), 1979 (degree); Dekker, "Conceptual distance in
//! social networks", *Journal of Social Structure*, 2005 (harmonic);
//! networkx `betweenness_centrality` / `closeness_centrality` /
//! `harmonic_centrality` / `degree_centrality`; igraph `betweenness`.

use std::collections::{HashMap, VecDeque};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};
use crate::traversal::Dir;

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Betweenness centrality of every node (raw scores, directed semantics).
    ///
    /// For each ordered pair `(s, t)`, every shortest `s→t` path contributes
    /// `1 / (number of shortest s→t paths)` to each of its intermediate
    /// nodes. Endpoints never score. Returns a map node id → score;
    /// zero-scoring nodes are included.
    ///
    /// Complexity: O(V·E) time, O(V + E) auxiliary memory per source.
    /// Best-effort on incoherent graphs (dangling children are skipped,
    /// no panic). Note (fix 2026-12-29): dangling children are now skipped
    /// at discovery in `accumulate_from` — previously they entered the
    /// Brandes accumulation and credited phantom targets to their
    /// predecessors (e.g. betweenness(2) = 2.0 instead of 1.0 on 1→2→3
    /// with a dangling child 99 on 2); see `tests/centrality_dangling.rs`.
    pub fn betweenness_centrality(&self) -> HashMap<Ix, f64> {
        let ids = self.all_ids();
        let mut bc: HashMap<Ix, f64> = ids.iter().map(|&id| (id, 0.0)).collect();
        for &s in &ids {
            self.accumulate_from(s, &mut bc);
        }
        bc
    }

    /// Normalized betweenness centrality (directed semantics): raw scores
    /// divided by `(n-1)(n-2)`, the maximum possible sum for a directed
    /// graph — the networkx default for directed graphs. Graphs with
    /// fewer than 3 nodes score 0 everywhere (no intermediate node can
    /// exist), so they are returned as-is.
    pub fn betweenness_centrality_normalized(&self) -> HashMap<Ix, f64> {
        let n = self.all_ids().len();
        let mut bc = self.betweenness_centrality();
        if n > 2 {
            let norm = ((n - 1) * (n - 2)) as f64;
            for v in bc.values_mut() {
                *v /= norm;
            }
        }
        bc
    }

    /// Brandes' single-source accumulation: BFS from `s` counting shortest
    /// paths (`sigma`) and predecessors, then dependency accumulation in
    /// reverse BFS order, added into `bc`.
    fn accumulate_from(&self, s: Ix, bc: &mut HashMap<Ix, f64>) {
        // MR-6a (note 119 G2): kept inline — Brandes BFS tracks sigma/preds/
        // order on top of distances, a strictly richer pattern than
        // `bfs_distances`; mutualizing it would over-abstract.
        let mut sigma: HashMap<Ix, f64> = HashMap::new();
        let mut dist: HashMap<Ix, i64> = HashMap::new();
        let mut preds: HashMap<Ix, Vec<Ix>> = HashMap::new();
        let mut order: Vec<Ix> = Vec::new();
        let mut queue: VecDeque<Ix> = VecDeque::new();

        sigma.insert(s, 1.0);
        dist.insert(s, 0);
        queue.push_back(s);
        while let Some(v) = queue.pop_front() {
            order.push(v);
            let Some(&dv) = dist.get(&v) else { continue };
            let Some(&sv) = sigma.get(&v) else { continue };
            for &w in self.children(v) {
                // Fail-closed (fix 2026-12-29, PR #145, centralités sur
                // graphes incohérents) : un enfant pendant (id sans nœud,
                // injectable via le bypass crate `adj_mut_raw`) est ignoré
                // dès la découverte — avant le fix il entrait dans
                // dist/sigma/preds/order et l'accumulation Brandes lui
                // créditait un « 1 + delta » fantôme à ses prédécesseurs
                // (cible inexistante comptée, ex. betweenness(2) = 2.0 au
                // lieu de 1.0 sur 1→2→3 + enfant pendant 99 sur 2), en
                // contradiction avec le contrat documenté « dangling
                // children are skipped ».
                if self.get(w).is_none() {
                    continue;
                }
                match dist.get(&w) {
                    None => {
                        // first discovery of w, at distance dv + 1
                        dist.insert(w, dv + 1);
                        sigma.insert(w, sv);
                        preds.entry(w).or_default().push(v);
                        queue.push_back(w);
                    }
                    Some(&dw) if dw == dv + 1 => {
                        // another shortest path to w through v
                        *sigma.entry(w).or_insert(0.0) += sv;
                        preds.entry(w).or_default().push(v);
                    }
                    _ => {}
                }
            }
        }
        // dependency accumulation in reverse BFS order
        let mut delta: HashMap<Ix, f64> = HashMap::new();
        for &w in order.iter().rev() {
            let dw = delta.get(&w).copied().unwrap_or(0.0);
            if let Some(ps) = preds.get(&w) {
                let Some(&sw) = sigma.get(&w) else { continue };
                for &v in ps {
                    let Some(&sv) = sigma.get(&v) else { continue };
                    *delta.entry(v).or_insert(0.0) += (sv / sw) * (1.0 + dw);
                }
            }
            if w != s {
                // skip dangling ids (incoherent graphs): no panic, best effort
                if let Some(entry) = bc.get_mut(&w) {
                    *entry += dw;
                }
            }
        }
    }

    /// BFS over **parent** edges from `v`: returns `d(u→v)` for every
    /// ancestor `u` of `v` (including `v` itself at distance 0). This is the
    /// incoming-distance view used by closeness/harmonic centrality.
    /// Best-effort: dangling parent ids are skipped, no panic.
    ///
    /// Note (fix 2026-12-29, centralités sur graphes incohérents) : the
    /// shared [`Graph::bfs_distances`] helper deliberately **keeps** dangling
    /// ids in its distance map (its documented contract, pinned by
    /// `bfs_helpers_dangling_ids_included_but_not_expanded` in src/model.rs —
    /// `descendant_ids`/`ancestor_ids` rely on it), so the filter to existing
    /// nodes happens **here**: without it, closeness/harmonic counted
    /// dangling parents (ex. harmonic(2) = 2.0 instead of 1.0 on 1→2 with a
    /// fictitious parent 99 on 2), contradicting the documented "dangling
    /// parent ids are skipped" contract.
    fn ancestor_distances(&self, v: Ix) -> HashMap<Ix, usize> {
        // MR-6a (note 119 G2): inline distance BFS mutualized into the
        // shared helper (src/traversal.rs). The helper keeps dangling ids
        // (its own pinned contract); centralities filter them here
        // (fix 2026-12-29, PR #145).
        self.bfs_distances(v, Dir::In)
            .into_iter()
            .filter(|(u, _)| self.get(*u).is_some())
            .collect()
    }

    /// Closeness centrality of every node, **incoming semantics** (networkx
    /// directed default): distances are measured *from* other nodes *to* `v`.
    ///
    /// Uses the Wasserman–Faust improved formula: with `r` the number of
    /// nodes that can reach `v` (including `v`) and `s` the sum of their
    /// distances to `v`, the score is `((r-1)/s) * ((r-1)/(n-1))` — the
    /// second factor scales down nodes that only a fraction of the graph can
    /// reach (disconnected graphs). Nodes nobody reaches score 0, as do all
    /// nodes of graphs with fewer than 2 nodes.
    ///
    /// Complexity: O(V·(V+E)) time (one BFS over parents per node).
    /// Best-effort on incoherent graphs (dangling parents skipped, no panic).
    /// Note (fix 2026-12-29): the skip is now effective — `ancestor_distances`
    /// filters dangling ids out of the shared `bfs_distances` map, which
    /// keeps them by contract; previously closeness counted them in `r`/`s`
    /// (e.g. closeness(2) = 2.0 instead of 1.0 on 1→2 with a dangling
    /// parent 99 on 2, beyond the Wasserman–Faust bound). See
    /// `tests/centrality_dangling.rs`.
    pub fn closeness_centrality(&self) -> HashMap<Ix, f64> {
        let ids = self.all_ids();
        let n = ids.len();
        let mut out: HashMap<Ix, f64> = ids.iter().map(|&id| (id, 0.0)).collect();
        if n < 2 {
            return out;
        }
        for &v in &ids {
            let dist = self.ancestor_distances(v);
            let r = dist.len(); // includes v itself
            let s: usize = dist.values().sum(); // v contributes 0
            if s > 0 {
                let rf = (r - 1) as f64;
                out.insert(v, (rf / s as f64) * (rf / (n - 1) as f64));
            }
        }
        out
    }

    /// Harmonic centrality of every node, **incoming semantics**: the sum of
    /// `1/d(u→v)` over all nodes `u != v` that can reach `v`. Unreachable
    /// pairs contribute 0, which makes harmonic robust to disconnected
    /// graphs (unlike raw closeness). Nodes with no ancestors score 0.
    ///
    /// The terms are summed in ascending node-id order, so the
    /// floating-point rounding — float addition is not associative — is
    /// bit-reproducible across calls and processes.
    ///
    /// Complexity: one BFS over parents per node — O(V·(V+E)) time — plus
    /// sorting that node's ancestor terms for the deterministic summation,
    /// O(k log k) with k ≤ V ancestors per node (O(V·(V+E) + V²·log V)
    /// worst case overall).
    /// Best-effort on incoherent graphs (dangling parents skipped, no panic).
    /// Note (fix 2026-12-29): the skip is now effective — `ancestor_distances`
    /// filters dangling ids out of the shared `bfs_distances` map, which
    /// keeps them by contract; previously harmonic summed `1/d` over
    /// dangling parents too (e.g. harmonic(2) = 2.0 instead of 1.0 on 1→2
    /// with a dangling parent 99 on 2). See `tests/centrality_dangling.rs`.
    pub fn harmonic_centrality(&self) -> HashMap<Ix, f64> {
        let ids = self.all_ids();
        let mut out: HashMap<Ix, f64> = ids.iter().map(|&id| (id, 0.0)).collect();
        for &v in &ids {
            let dist = self.ancestor_distances(v);
            // Sum the terms in ascending id order, not in `dist`'s
            // randomized HashMap iteration order: float addition is not
            // associative, so the order changed the rounding call to call
            // (P5, review 2026-12-29). Sorting the (id, distance) pairs
            // costs O(k log k) in the ancestor count k — iterating all of
            // `ids` with a lookup per id would cost O(n) per node.
            let mut terms: Vec<(Ix, usize)> = dist.into_iter().collect();
            terms.sort_unstable_by_key(|(u, _)| *u);
            let h: f64 = terms
                .iter()
                .filter(|(u, _)| *u != v)
                .map(|(_, d)| 1.0 / *d as f64)
                .sum();
            out.insert(v, h);
        }
        out
    }

    /// Degree centrality of every node (networkx `degree_centrality`
    /// directed semantics): `(in_degree + out_degree) / (n - 1)`. Degrees
    /// count only links whose other endpoint exists in the graph
    /// (best-effort on incoherent graphs). Graphs with fewer than 2 nodes
    /// score 0 everywhere.
    pub fn degree_centrality(&self) -> HashMap<Ix, f64> {
        self.degree_centrality_impl(|in_d, out_d| (in_d + out_d) as f64)
    }

    /// In-degree centrality of every node: `in_degree / (n - 1)` (networkx
    /// `in_degree_centrality`). See [`Graph::degree_centrality`].
    pub fn in_degree_centrality(&self) -> HashMap<Ix, f64> {
        self.degree_centrality_impl(|in_d, _| in_d as f64)
    }

    /// Out-degree centrality of every node: `out_degree / (n - 1)` (networkx
    /// `out_degree_centrality`). See [`Graph::degree_centrality`].
    pub fn out_degree_centrality(&self) -> HashMap<Ix, f64> {
        self.degree_centrality_impl(|_, out_d| out_d as f64)
    }

    /// Shared degree-centrality driver: counts existing-endpoint links and
    /// applies `combine(in, out) / (n - 1)`.
    fn degree_centrality_impl(&self, combine: impl Fn(usize, usize) -> f64) -> HashMap<Ix, f64> {
        let ids = self.all_ids();
        let n = ids.len();
        let mut out: HashMap<Ix, f64> = ids.iter().map(|&id| (id, 0.0)).collect();
        if n < 2 {
            return out;
        }
        for &v in &ids {
            if self.get(v).is_none() {
                continue;
            };
            let in_d = self
                .parents(v)
                .iter()
                .filter(|&&p| self.get(p).is_some())
                .count();
            let out_d = self
                .children(v)
                .iter()
                .filter(|&&c| self.get(c).is_some())
                .count();
            out.insert(v, combine(in_d, out_d) / (n - 1) as f64);
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)] // test code may expect (F7, MR-4)
mod tests {
    use super::*;
    use crate::constraints::Dag;
    use crate::model::Node;
    use crate::random::random_dag;

    fn graph(edges: &[(i64, i64)], n: i64) -> Graph<Dag, Node, (), i64> {
        let mut g: Graph<Dag, Node, (), i64> = Graph::new();
        for id in 1..=n {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        for &(a, b) in edges {
            g.link(a, b).expect("valid dag link");
        }
        g
    }

    #[test]
    fn path_graph_scores_middle_nodes() {
        // 1→2→3→4 : pairs (1,3) and (1,4) pass through 2 ; (1,4) and (2,4)
        // pass through 3
        let g = graph(&[(1, 2), (2, 3), (3, 4)], 4);
        let bc = g.betweenness_centrality();
        assert_eq!(bc[&1], 0.0);
        assert_eq!(bc[&2], 2.0);
        assert_eq!(bc[&3], 2.0);
        assert_eq!(bc[&4], 0.0);
    }

    #[test]
    fn diamond_splits_score_between_branches() {
        // 1→2, 1→3, 2→4, 3→4 : two shortest 1→4 paths, 1/2 through each
        let g = graph(&[(1, 2), (1, 3), (2, 4), (3, 4)], 4);
        let bc = g.betweenness_centrality();
        assert!((bc[&2] - 0.5).abs() < 1e-12);
        assert!((bc[&3] - 0.5).abs() < 1e-12);
        assert_eq!(bc[&1], 0.0);
        assert_eq!(bc[&4], 0.0);
    }

    #[test]
    fn outward_star_scores_zero() {
        // every reachable pair is a direct edge: no intermediate node
        let g = graph(&[(1, 2), (1, 3), (1, 4)], 4);
        let bc = g.betweenness_centrality();
        assert!(bc.values().all(|&v| v == 0.0));
    }

    #[test]
    fn normalized_scales_by_directed_maximum() {
        let g = graph(&[(1, 2), (2, 3), (3, 4)], 4);
        let bc = g.betweenness_centrality_normalized();
        // directed maximum = (n-1)(n-2) = 6
        assert!((bc[&2] - 2.0 / 6.0).abs() < 1e-12);
        assert!((bc[&3] - 2.0 / 6.0).abs() < 1e-12);
    }

    #[test]
    fn empty_and_singleton_graphs_score_zero() {
        let g: Graph<Dag, Node, (), i64> = Graph::new();
        assert!(g.betweenness_centrality().is_empty());
        let g = graph(&[], 1);
        assert_eq!(g.betweenness_centrality()[&1], 0.0);
        assert_eq!(g.betweenness_centrality_normalized()[&1], 0.0);
    }

    /// Naive reference: enumerate every shortest path between every ordered
    /// pair (DFS on the BFS level graph) and credit each intermediate node
    /// with `1 / (number of shortest paths)`.
    fn naive_betweenness(g: &Graph<Dag, Node, (), i64>) -> HashMap<i64, f64> {
        let ids = g.all_ids();
        let mut bc: HashMap<i64, f64> = ids.iter().map(|&id| (id, 0.0)).collect();
        for &s in &ids {
            // BFS distances from s — MR-6a (note 119 G2): shared helper
            let dist: HashMap<i64, usize> = g.bfs_distances(s, Dir::Out);
            for &t in &ids {
                if s == t {
                    continue;
                }
                let Some(&dt) = dist.get(&t) else { continue };
                if dt < 2 {
                    continue; // no intermediate node possible
                }
                // enumerate shortest s→t paths: each step must increase the
                // BFS distance by exactly 1 and never exceed dist[t]
                let mut path_count = 0u64;
                let mut credit: HashMap<i64, u64> = HashMap::new();
                let mut stack: Vec<(i64, Vec<i64>)> = vec![(s, vec![s])];
                while let Some((v, path)) = stack.pop() {
                    if v == t {
                        path_count += 1;
                        for &u in path.iter().skip(1).take(path.len() - 2) {
                            *credit.entry(u).or_insert(0) += 1;
                        }
                        continue;
                    }
                    let Some(&dv) = dist.get(&v) else { continue };
                    for &w in g.children(v) {
                        if dist.get(&w) == Some(&(dv + 1)) && dist[&w] <= dt {
                            let mut p = path.clone();
                            p.push(w);
                            stack.push((w, p));
                        }
                    }
                }
                if path_count > 0 {
                    for (&u, &c) in &credit {
                        if let Some(entry) = bc.get_mut(&u) {
                            *entry += c as f64 / path_count as f64;
                        }
                    }
                }
            }
        }
        bc
    }

    #[test]
    fn matches_naive_on_random_dags() {
        for seed in 1..=8u64 {
            let g: Graph<Dag, Node, (), i64> = random_dag(10, 0.2, seed);
            let fast = g.betweenness_centrality();
            let slow = naive_betweenness(&g);
            for (&id, &v) in &fast {
                let expected = slow.get(&id).copied().unwrap_or(0.0);
                assert!(
                    (v - expected).abs() < 1e-9,
                    "seed {seed} node {id}: brandes {v} != naive {expected}"
                );
            }
        }
    }

    #[test]
    fn closeness_chain_known_values() {
        // 1→2→3→4, incoming semantics, wf-improved scaling (n=4)
        let g = graph(&[(1, 2), (2, 3), (3, 4)], 4);
        let c = g.closeness_centrality();
        assert_eq!(c[&1], 0.0); // nobody reaches the root
        assert!((c[&2] - 1.0 / 3.0).abs() < 1e-12); // (1/1)*(1/3)
        assert!((c[&3] - 4.0 / 9.0).abs() < 1e-12); // (2/3)*(2/3)
        assert!((c[&4] - 0.5).abs() < 1e-12); // (3/6)*(3/3)
    }

    #[test]
    fn closeness_disconnected_scales_by_reachable_fraction() {
        // two disjoint chains 1→2 and 3→4 (n=4): node 2 is reached by 1
        // only, so the wf factor (r-1)/(n-1) = 1/3 scales its score down
        // from 1.0 to 1/3
        let g = graph(&[(1, 2), (3, 4)], 4);
        let c = g.closeness_centrality();
        assert!((c[&2] - 1.0 / 3.0).abs() < 1e-12);
        assert!((c[&4] - 1.0 / 3.0).abs() < 1e-12);
        assert_eq!(c[&1], 0.0);
        assert_eq!(c[&3], 0.0);
    }

    #[test]
    fn harmonic_chain_known_values() {
        let g = graph(&[(1, 2), (2, 3), (3, 4)], 4);
        let h = g.harmonic_centrality();
        assert_eq!(h[&1], 0.0);
        assert!((h[&2] - 1.0).abs() < 1e-12);
        assert!((h[&3] - 1.5).abs() < 1e-12); // 1/2 + 1
        assert!((h[&4] - 11.0 / 6.0).abs() < 1e-12); // 1/3 + 1/2 + 1
    }

    #[test]
    fn harmonic_robust_to_disconnection() {
        // unreachable pairs contribute 0 instead of infinite distance
        let g = graph(&[(1, 2), (3, 4)], 4);
        let h = g.harmonic_centrality();
        assert!((h[&2] - 1.0).abs() < 1e-12);
        assert!((h[&4] - 1.0).abs() < 1e-12);
        assert_eq!(h[&1], 0.0);
        assert_eq!(h[&3], 0.0);
    }

    #[test]
    fn degree_centralities_chain_known_values() {
        let g = graph(&[(1, 2), (2, 3), (3, 4)], 4);
        let d = g.degree_centrality();
        let din = g.in_degree_centrality();
        let dout = g.out_degree_centrality();
        // n=4, norm = 3
        assert!((d[&1] - 1.0 / 3.0).abs() < 1e-12); // out 1
        assert!((d[&2] - 2.0 / 3.0).abs() < 1e-12); // in 1 + out 1
        assert!((d[&4] - 1.0 / 3.0).abs() < 1e-12); // in 1
        assert_eq!(din[&1], 0.0);
        assert!((din[&4] - 1.0 / 3.0).abs() < 1e-12);
        assert!((dout[&1] - 1.0 / 3.0).abs() < 1e-12);
        assert_eq!(dout[&4], 0.0);
    }

    #[test]
    fn centralities_empty_and_singleton_score_zero() {
        let g: Graph<Dag, Node, (), i64> = Graph::new();
        assert!(g.closeness_centrality().is_empty());
        assert!(g.harmonic_centrality().is_empty());
        assert!(g.degree_centrality().is_empty());
        let g = graph(&[], 1);
        assert_eq!(g.closeness_centrality()[&1], 0.0);
        assert_eq!(g.harmonic_centrality()[&1], 0.0);
        assert_eq!(g.degree_centrality()[&1], 0.0);
        assert_eq!(g.in_degree_centrality()[&1], 0.0);
        assert_eq!(g.out_degree_centrality()[&1], 0.0);
    }

    /// Naive reference: all-pairs shortest distances by BFS from every
    /// source over **children** (independent code path from the
    /// parents-BFS implementation), then aggregate per target.
    fn naive_all_pairs(g: &Graph<Dag, Node, (), i64>) -> HashMap<(i64, i64), usize> {
        let ids = g.all_ids();
        let mut all: HashMap<(i64, i64), usize> = HashMap::new();
        for &s in &ids {
            // MR-6a (note 119 G2): shared distance helper
            let dist: HashMap<i64, usize> = g.bfs_distances(s, Dir::Out);
            for (&t, &d) in &dist {
                if s != t {
                    all.insert((s, t), d);
                }
            }
        }
        all
    }

    #[test]
    fn closeness_harmonic_match_naive_on_random_dags() {
        for seed in 1..=8u64 {
            let g: Graph<Dag, Node, (), i64> = random_dag(10, 0.2, seed);
            let ids = g.all_ids();
            let n = ids.len();
            let all = naive_all_pairs(&g);
            let fast_c = g.closeness_centrality();
            let fast_h = g.harmonic_centrality();
            for &v in &ids {
                // naive closeness: r = reachable count incl. v, s = sum of
                // distances from proper ancestors
                let ancestors: Vec<usize> = ids
                    .iter()
                    .filter(|&&u| u != v)
                    .filter_map(|&u| all.get(&(u, v)).copied())
                    .collect();
                let r = ancestors.len() + 1;
                let s: usize = ancestors.iter().sum();
                let expected_c = if s > 0 && n > 1 {
                    let rf = (r - 1) as f64;
                    (rf / s as f64) * (rf / (n - 1) as f64)
                } else {
                    0.0
                };
                let expected_h: f64 = ancestors.iter().map(|&d| 1.0 / d as f64).sum();
                assert!(
                    (fast_c[&v] - expected_c).abs() < 1e-9,
                    "seed {seed} node {v}: closeness {} != naive {expected_c}",
                    fast_c[&v]
                );
                assert!(
                    (fast_h[&v] - expected_h).abs() < 1e-9,
                    "seed {seed} node {v}: harmonic {} != naive {expected_h}",
                    fast_h[&v]
                );
            }
        }
    }

    #[test]
    fn degree_matches_weights_map_on_random_dags() {
        // independent source of truth: count edges from the weights map
        // (endpoints must exist), not from the payload parent/child lists
        for seed in 1..=8u64 {
            let g: Graph<Dag, Node, (), i64> = random_dag(10, 0.2, seed);
            let ids = g.all_ids();
            let n = ids.len();
            if n < 2 {
                continue;
            }
            let d = g.degree_centrality();
            let din = g.in_degree_centrality();
            let dout = g.out_degree_centrality();
            for &v in &ids {
                let mut in_d = 0usize;
                let mut out_d = 0usize;
                for &(a, b) in g.weights().keys() {
                    if g.get(a).is_none() || g.get(b).is_none() {
                        continue;
                    }
                    if b == v {
                        in_d += 1;
                    }
                    if a == v {
                        out_d += 1;
                    }
                }
                let norm = (n - 1) as f64;
                assert!(
                    (d[&v] - (in_d + out_d) as f64 / norm).abs() < 1e-9,
                    "seed {seed} node {v}: degree {} != naive {}",
                    d[&v],
                    (in_d + out_d) as f64 / norm
                );
                assert!((din[&v] - in_d as f64 / norm).abs() < 1e-9);
                assert!((dout[&v] - out_d as f64 / norm).abs() < 1e-9);
            }
        }
    }
}

// Tests déplacés depuis tests/centrality_dangling.rs (chantier A2, arbitrage
// #5, rebase sur master 41fd21c — PR #145) : les fixtures incohérentes (ids
// pendants) sont construites via le bypass crate-interne `adj_mut_raw`, les
// mutators structurels publics (`get_mut` + `add_parent`/`add_child`) ayant
// disparu avec l'adjacence dans `Graph::adj`.
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod dangling_ids_tests {
    //! Centralités sur graphes incohérents : les ids pendants doivent être
    //! **ignorés**, comme l'affirment les documentations de `src/centrality.rs`
    //! (« dangling parent ids are skipped », « dangling children are skipped »).
    //!
    //! Finding (revue 2026-12-29, préexistant à P6) : `bfs_distances`
    //! (src/traversal.rs) conserve les ids pendants dans sa map de distances —
    //! contrat documenté et épinglé de ce helper partagé
    //! (`bfs_helpers_dangling_ids_included_but_not_expanded`, src/model.rs) —
    //! mais `ancestor_distances` le réutilisait sans filtrer, et
    //! `accumulate_from` (Brandes) laissait les enfants pendants entrer dans
    //! dist/sigma/preds. Conséquence pré-fix, mesurée par sonde :
    //! - 1→2 + parent fictif 99 sur 2 : `harmonic_centrality(2) = 2.0` au lieu
    //!   de 1.0, `closeness_centrality(2) = 2.0` au lieu de 1.0 (au-delà de la
    //!   borne Wasserman–Faust) ;
    //! - 1→2→3 + enfant fictif 99 sur 2 : `betweenness_centrality(2) = 2.0` au
    //!   lieu de 1.0 (le pendant compté comme cible fantôme).
    //!
    //! Écrits d'abord contre le code non corrigé (protocole phase-0) : les tests
    //! de rejet ci-dessous ÉCHOUAIENT pré-fix avec exactement ces valeurs.
    //! `degree_centrality*` filtrait déjà les pendants (`self.get(p).is_some()`)
    //! — contrôles de cohérence inclus.

    use crate::constraints::Dag;
    use crate::model::{Graph, Node};
    use crate::random::random_dag;

    /// 1→2 avec un parent fictif 99 ajouté à 2 (bypass crate-interne :
    /// `adj_mut_raw`).
    fn graph_with_dangling_parent() -> Graph<Dag, Node, (), i64> {
        let mut g: Graph<Dag, Node, (), i64> = Graph::new();
        for id in [1, 2] {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.adj_mut_raw(2).unwrap().parents.push(99);
        g
    }

    /// 1→2→3 avec un enfant fictif 99 ajouté à 2.
    fn graph_with_dangling_child() -> Graph<Dag, Node, (), i64> {
        let mut g: Graph<Dag, Node, (), i64> = Graph::new();
        for id in [1, 2, 3] {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        g.adj_mut_raw(2).unwrap().children.push(99);
        g
    }

    #[test]
    fn harmonic_ignores_dangling_parents() {
        let g = graph_with_dangling_parent();
        let h = g.harmonic_centrality();
        // Seul le vrai parent 1 compte : 1/1 = 1.0. Pré-fix : 2.0 (99 compté).
        assert!(
            (h[&2] - 1.0).abs() < 1e-12,
            "harmonic(2) = {} au lieu de 1.0 (parent pendant 99 compté)",
            h[&2]
        );
        assert_eq!(h[&1], 0.0);
        // 99 n'est pas un nœud : absent des résultats.
        assert!(!h.contains_key(&99));
    }

    #[test]
    fn closeness_ignores_dangling_parents() {
        let g = graph_with_dangling_parent();
        let c = g.closeness_centrality();
        // r = 2 (1 et 2 atteignent 2), s = 1, n = 2 : (1/1)·(1/1) = 1.0.
        // Pré-fix : r = 3, s = 2 → 2.0 (au-delà de la borne Wasserman–Faust).
        assert!(
            (c[&2] - 1.0).abs() < 1e-12,
            "closeness(2) = {} au lieu de 1.0 (parent pendant 99 compté)",
            c[&2]
        );
        assert_eq!(c[&1], 0.0);
        assert!(!c.contains_key(&99));
    }

    #[test]
    fn betweenness_ignores_dangling_children() {
        let g = graph_with_dangling_child();
        let bc = g.betweenness_centrality();
        // Seule la paire (1,3) passe par 2 : 1.0. Pré-fix : 2.0 (l'enfant
        // pendant 99 compté comme cible fantôme dans l'accumulation Brandes).
        assert!(
            (bc[&2] - 1.0).abs() < 1e-12,
            "betweenness(2) = {} au lieu de 1.0 (enfant pendant 99 compté)",
            bc[&2]
        );
        assert_eq!(bc[&1], 0.0);
        assert_eq!(bc[&3], 0.0);
        assert!(!bc.contains_key(&99));
    }

    #[test]
    fn betweenness_normalized_ignores_dangling_children() {
        let g = graph_with_dangling_child();
        let bcn = g.betweenness_centrality_normalized();
        // n = 3 nœuds réels, norm = (n-1)(n-2) = 2 : 1.0/2 = 0.5.
        // Pré-fix : 2.0/2 = 1.0.
        assert!(
            (bcn[&2] - 0.5).abs() < 1e-12,
            "betweenness_normalized(2) = {} au lieu de 0.5",
            bcn[&2]
        );
    }

    /// Contrôle : `degree_centrality*` filtrait déjà les ids pendants
    /// (`self.get(p).is_some()`) — le comportement documenté y est tenu, pré
    /// et post-fix.
    #[test]
    fn degree_centralities_already_ignore_dangling() {
        let g = graph_with_dangling_parent();
        let din = g.in_degree_centrality();
        let dout = g.out_degree_centrality();
        let d = g.degree_centrality();
        // n = 2, norm = 1 : in(2) = 1 (seul le parent 1), out(1) = 1.
        assert!((din[&2] - 1.0).abs() < 1e-12, "in_degree(2) = {}", din[&2]);
        assert!(
            (dout[&1] - 1.0).abs() < 1e-12,
            "out_degree(1) = {}",
            dout[&1]
        );
        assert!((d[&2] - 1.0).abs() < 1e-12, "degree(2) = {}", d[&2]);
        assert_eq!(din[&1], 0.0);
        assert_eq!(dout[&2], 0.0);
    }

    /// Oracle invariant (le plus fort) : **ajouter des ids pendants ne doit
    /// changer aucune centralité** — sur des DAGs aléatoires cohérents, on
    /// injecte un parent pendant et un enfant pendant sur chaque nœud, puis on
    /// compare toutes les mesures avant/après. Pré-fix : harmonic, closeness et
    /// betweenness divergent ; post-fix : toutes identiques.
    #[test]
    fn dangling_ids_do_not_change_any_centrality_on_random_dags() {
        for seed in 1..=5u64 {
            let mut g = random_dag::<i64>(6, 0.3, seed);
            let before_h = g.harmonic_centrality();
            let before_c = g.closeness_centrality();
            let before_b = g.betweenness_centrality();
            let before_bn = g.betweenness_centrality_normalized();
            let before_d = g.degree_centrality();
            let before_din = g.in_degree_centrality();
            let before_dout = g.out_degree_centrality();

            // Injection d'ids pendants hors de l'espace des ids réels (1..=6).
            for id in g.all_ids() {
                g.adj_mut_raw(id).unwrap().parents.push(9001);
                g.adj_mut_raw(id).unwrap().children.push(9002);
            }

            let after_h = g.harmonic_centrality();
            let after_c = g.closeness_centrality();
            let after_b = g.betweenness_centrality();
            let after_bn = g.betweenness_centrality_normalized();
            let after_d = g.degree_centrality();
            let after_din = g.in_degree_centrality();
            let after_dout = g.out_degree_centrality();

            for (&id, &v) in &before_h {
                assert!(
                    (after_h[&id] - v).abs() < 1e-12,
                    "seed {seed} nœud {id} : harmonic {} → {} (le pendant a changé la mesure)",
                    v,
                    after_h[&id]
                );
            }
            for (&id, &v) in &before_c {
                assert!(
                    (after_c[&id] - v).abs() < 1e-12,
                    "seed {seed} nœud {id} : closeness {} → {}",
                    v,
                    after_c[&id]
                );
            }
            for (&id, &v) in &before_b {
                assert!(
                    (after_b[&id] - v).abs() < 1e-12,
                    "seed {seed} nœud {id} : betweenness {} → {}",
                    v,
                    after_b[&id]
                );
            }
            for (&id, &v) in &before_bn {
                assert!(
                    (after_bn[&id] - v).abs() < 1e-12,
                    "seed {seed} nœud {id} : betweenness_normalized {} → {}",
                    v,
                    after_bn[&id]
                );
            }
            for (&id, &v) in &before_d {
                assert!(
                    (after_d[&id] - v).abs() < 1e-12,
                    "seed {seed} nœud {id} : degree {} → {}",
                    v,
                    after_d[&id]
                );
            }
            for (&id, &v) in &before_din {
                assert!(
                    (after_din[&id] - v).abs() < 1e-12,
                    "seed {seed} nœud {id} : in_degree {} → {}",
                    v,
                    after_din[&id]
                );
            }
            for (&id, &v) in &before_dout {
                assert!(
                    (after_dout[&id] - v).abs() < 1e-12,
                    "seed {seed} nœud {id} : out_degree {} → {}",
                    v,
                    after_dout[&id]
                );
            }
        }
    }
}
