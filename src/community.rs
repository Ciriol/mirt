//! Community utilities on the undirected projection: modularity score and
//! community detection.
//!
//! The modularity of a partition (Newman & Girvan 2004) measures how much
//! more edge density falls inside communities than expected by chance —
//! the objective that community-detection algorithms maximize.
//! [`Graph::modularity`] evaluates a user-supplied partition (compare
//! partitions, validate a detection run), [`Graph::label_propagation_communities`]
//! (Raghavan et al. 2007) and [`Graph::louvain_communities`] (Blondel et al.
//! 2008) detect communities and return partitions compatible with
//! [`Graph::modularity`].
//!
//! Semantics: everything is computed on the **undirected projection** of the
//! graph (edge direction ignored), matching networkx for undirected graphs.
//! In a DAG the projection is a simple graph — reciprocal edges would form a
//! cycle — so each directed edge contributes exactly one undirected edge.
//! Both detectors are **deterministic given their `seed`** and best-effort on
//! incoherent graphs (no panic).
//!
//! Refs: Newman & Girvan, "Finding and evaluating community structure in
//! networks", *Phys. Rev. E* 69, 2004; Raghavan, Albert & Kumara,
//! *Phys. Rev. E* 76, 2007 (label propagation); Blondel, Guillaume,
//! Lambiotte & Lefebvre, *J. Stat. Mech.* 2008 (Louvain); networkx
//! `modularity` / `label_propagation_communities` / `louvain_communities`.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};
use crate::projection::UndirectedProjection;
use crate::random::Rng;

/// Error returned by [`Graph::modularity`] when the partition does not
/// match the graph's node set exactly.
///
/// `#[non_exhaustive]`: new variants may be added in minor releases
/// (P1 API contract, plan note 111).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ModularityError<Ix: IndexType = i64> {
    /// Graph nodes missing from the partition.
    #[error("partition is missing graph nodes: {0:?}")]
    MissingNodes(Vec<Ix>),
    /// Partition entries referencing nodes absent from the graph.
    /// The ids are sorted in ascending order, so the witness is
    /// deterministic across processes (P5, review 2026-12-29).
    #[error("partition references unknown nodes: {0:?}")]
    UnknownNodes(Vec<Ix>),
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Modularity Q of `partition` on the undirected projection of the graph.
    ///
    /// `partition` maps every node id to a community id (any `usize`
    /// labels). Returns [`ModularityError::MissingNodes`] /
    /// [`ModularityError::UnknownNodes`] if it does not cover the graph's
    /// node set exactly.
    ///
    /// Formula (community form): `Q = Σ_c [ l_c/m − (d_c/2m)² ]`, where for
    /// each community `c`, `l_c` is its internal edge count, `d_c` the sum
    /// of its nodes' undirected degrees, and `m` the total undirected edge
    /// count. Properties: `Q(all-in-one) = 0`, `Q(singletons) ≤ 0`, and
    /// good community structure scores towards 1. Returns `Ok(0.0)` for
    /// edgeless graphs (modularity is undefined there; all partitions are
    /// equivalent).
    ///
    /// Complexity: O(V + E). Best-effort on incoherent graphs (dangling
    /// children are skipped, no panic). The sum is accumulated in ascending
    /// community id order, so the floating-point rounding is deterministic
    /// across processes (D3, MR-5).
    pub fn modularity(&self, partition: &HashMap<Ix, usize>) -> Result<f64, ModularityError<Ix>> {
        let ids = self.all_ids();
        let id_set: HashSet<Ix> = ids.iter().copied().collect();
        let missing: Vec<Ix> = ids
            .iter()
            .copied()
            .filter(|id| !partition.contains_key(id))
            .collect();
        if !missing.is_empty() {
            return Err(ModularityError::MissingNodes(missing));
        }
        let mut unknown: Vec<Ix> = partition
            .keys()
            .copied()
            .filter(|id| !id_set.contains(id))
            .collect();
        // Sort the witness: iterating the caller's HashMap `partition` made
        // the Vec order depend on its randomized RandomState (P5, review
        // 2026-12-29 — 10 distinct orders over 10 runs pre-fix).
        unknown.sort_unstable();
        if !unknown.is_empty() {
            return Err(ModularityError::UnknownNodes(unknown));
        }

        // Undirected projection via the shared helper: each directed edge
        // becomes one undirected edge (a DAG projection is simple).
        let proj = UndirectedProjection::of(self);
        let m = proj.edge_count() as u64;
        if m == 0 {
            return Ok(0.0);
        }

        // l_c: internal edges per community, each undirected edge counted
        // once (v < w).
        let mut internal: HashMap<usize, u64> = HashMap::new();
        for &v in proj.nodes() {
            let Some(nb) = proj.neighbors(&v) else {
                continue;
            };
            for &w in nb {
                if v < w && partition[&v] == partition[&w] {
                    *internal.entry(partition[&v]).or_insert(0) += 1;
                }
            }
        }

        // d_c: sum of undirected degrees per community
        let mut d: HashMap<usize, u64> = HashMap::new();
        for &id in proj.nodes() {
            *d.entry(partition[&id]).or_insert(0) += proj.degree(&id) as u64;
        }

        let m_f = m as f64;
        // Accumulate in **ascending community id order**: float addition is
        // not associative, so iterating the HashMap `d` directly made `q`
        // depend on the randomized iteration order (D3, MR-5 — 4 distinct
        // roundings observed over 40 runs pre-fix). Sorting the entries first
        // makes the sum order — and therefore the rounding — deterministic.
        let mut entries: Vec<(usize, u64)> = d.iter().map(|(&c, &dc)| (c, dc)).collect();
        entries.sort_unstable_by_key(|(c, _)| *c);
        let mut q = 0.0;
        for (c, dc) in entries {
            let lc = internal.get(&c).copied().unwrap_or(0) as f64;
            let dc_f = dc as f64;
            q += lc / m_f - (dc_f / (2.0 * m_f)).powi(2);
        }
        Ok(q)
    }

    /// Label propagation community detection (Raghavan et al. 2007) on the
    /// **undirected projection**: every node starts with its own label, then
    /// repeatedly adopts the most frequent label among its neighbors
    /// (asynchronous updates in a seeded shuffled order; ties broken by
    /// smallest label; isolated nodes keep their label). Rounds stop when no
    /// label changes or after 100 rounds (label propagation can oscillate on
    /// some graphs).
    ///
    /// Returns a partition (node id → community label) compatible with
    /// [`Graph::modularity`], deterministically relabeled 0..K by smallest
    /// member id. **Deterministic given `seed`** (same seed → same partition).
    /// Best-effort on incoherent graphs, no panic.
    ///
    /// Ref: Raghavan, Albert & Kumara, "Near linear time algorithm to detect
    /// community structures in large-scale networks", *Phys. Rev. E* 76,
    /// 2007; networkx `label_propagation_communities`.
    pub fn label_propagation_communities(&self, seed: u64) -> HashMap<Ix, usize> {
        let proj = UndirectedProjection::of(self);
        let mut ids: Vec<Ix> = proj.nodes().copied().collect();
        ids.sort();
        let n = ids.len();
        if n == 0 {
            return HashMap::new();
        }
        let mut rng = Rng::new(seed);
        let mut label: HashMap<Ix, usize> = ids.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        for _round in 0..100 {
            let mut order = ids.clone();
            rng.shuffle(&mut order);
            let mut changed = false;
            for &v in &order {
                let mut counts: HashMap<usize, usize> = HashMap::new();
                if let Some(nb) = proj.neighbors(&v) {
                    for &u in nb {
                        if let Some(&l) = label.get(&u) {
                            *counts.entry(l).or_insert(0) += 1;
                        }
                    }
                }
                if counts.is_empty() {
                    continue; // isolated node: keep its own label
                }
                // most frequent label; ties broken by smallest label
                let mut best: Option<(usize, usize)> = None; // (count, label)
                for (&l, &c) in &counts {
                    let better = match best {
                        None => true,
                        Some((bc, bl)) => c > bc || (c == bc && l < bl),
                    };
                    if better {
                        best = Some((c, l));
                    }
                }
                match best {
                    Some((_, l)) if label.get(&v) != Some(&l) => {
                        label.insert(v, l);
                        changed = true;
                    }
                    _ => {}
                }
            }
            if !changed {
                break;
            }
        }
        relabel_partition(label, &ids)
    }

    /// Louvain community detection (Blondel et al. 2008) on the **undirected
    /// projection**: repeated rounds of local moving (each node joins the
    /// neighboring community with the best modularity gain, in a seeded
    /// shuffled order) followed by aggregation of communities into super-nodes
    /// (weighted graph, self-loops for internal edges), until no aggregation
    /// reduces the node count.
    ///
    /// Returns a partition (node id → community label) compatible with
    /// [`Graph::modularity`], deterministically relabeled 0..K by smallest
    /// member id. **Deterministic given `seed`**. Best-effort on incoherent
    /// graphs, no panic. Edgeless graphs yield the singleton partition.
    ///
    /// Ref: Blondel, Guillaume, Lambiotte & Lefebvre, "Fast unfolding of
    /// communities in large networks", *J. Stat. Mech.* 2008; networkx
    /// `louvain_communities`.
    pub fn louvain_communities(&self, seed: u64) -> HashMap<Ix, usize> {
        let proj = UndirectedProjection::of(self);
        let mut ids: Vec<Ix> = proj.nodes().copied().collect();
        ids.sort();
        let n = ids.len();
        if n == 0 {
            return HashMap::new();
        }
        let mut rng = Rng::new(seed);
        // Level-0 weighted graph from the projection (unit weights).
        let index: HashMap<Ix, usize> = ids.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        let mut g = WeightedGraph::new(n);
        for &v in &ids {
            let Some(nb) = proj.neighbors(&v) else {
                continue;
            };
            let mut nb_sorted: Vec<Ix> = nb.iter().copied().collect();
            nb_sorted.sort();
            for w in nb_sorted {
                if v < w {
                    let (a, b) = (index[&v], index[&w]);
                    g.add_edge(a, b, 1.0);
                }
            }
        }
        // map: original node index -> current-level node index
        let mut map: Vec<usize> = (0..n).collect();
        let mut comm: Vec<usize> = (0..n).collect();
        for _level in 0..100 {
            local_moving(&g, &mut comm, &mut rng);
            let k = distinct_count(&comm);
            if k == g.n {
                break; // no aggregation possible
            }
            let (g2, map2) = aggregate(&g, &comm, &map);
            g = g2;
            map = map2;
            comm = (0..g.n).collect();
        }
        // Final partition: original node -> community of its current-level node.
        let mut label: HashMap<Ix, usize> = HashMap::new();
        for (i, &v) in ids.iter().enumerate() {
            label.insert(v, comm[map[i]]);
        }
        relabel_partition(label, &ids)
    }
}

/// Internal weighted undirected graph for the Louvain aggregation hierarchy.
/// Self-loops (internal edges of a community) are stored in `adj[i][i]` and
/// count **twice** in the degree, once in the edge total — the standard
/// convention preserving modularity across aggregation levels.
struct WeightedGraph {
    n: usize,
    adj: Vec<BTreeMap<usize, f64>>,
}

impl WeightedGraph {
    fn new(n: usize) -> Self {
        Self {
            n,
            adj: vec![BTreeMap::new(); n],
        }
    }

    fn add_edge(&mut self, a: usize, b: usize, w: f64) {
        if a == b {
            *self.adj[a].entry(a).or_insert(0.0) += w;
        } else {
            *self.adj[a].entry(b).or_insert(0.0) += w;
            *self.adj[b].entry(a).or_insert(0.0) += w;
        }
    }

    /// Weighted degree: incident weights, self-loop counted twice.
    fn degree(&self, i: usize) -> f64 {
        let s: f64 = self.adj[i].values().sum();
        s + self.adj[i].get(&i).copied().unwrap_or(0.0)
    }

    /// Twice the total edge weight (self-loops counted once in the total).
    fn m2(&self) -> f64 {
        (0..self.n).map(|i| self.degree(i)).sum()
    }
}

/// One Louvain local-moving phase on `g`: repeated passes over the nodes in
/// seeded shuffled order; each node is removed from its community and
/// re-inserted into the candidate community (own, neighboring, or a fresh
/// singleton) with the best modularity gain. Returns when a pass makes no
/// move or after 100 passes.
///
/// Gain of inserting node `i` (degree `k_i`) into community `D` after removal:
/// `b_D / m - d_D * k_i / (2 m²)`, where `b_D` is the weight from `i` to `D`
/// and `d_D` the degree sum of `D` — derived from
/// `Q = Σ_c [l_c/m - (d_c/2m)²]`; the removal gain is constant across
/// candidates, so comparing insert gains is exact. Ties keep the current
/// community, then the smallest id, then prefer existing communities over a
/// fresh singleton.
fn local_moving(g: &WeightedGraph, comm: &mut [usize], rng: &mut Rng) {
    let m2 = g.m2();
    if m2 <= 0.0 {
        return;
    }
    let m = m2 / 2.0;
    // degree sum per community
    let mut d: HashMap<usize, f64> = HashMap::new();
    for (i, &c) in comm.iter().enumerate() {
        *d.entry(c).or_insert(0.0) += g.degree(i);
    }
    let mut next_comm = comm.iter().copied().max().map_or(0, |m| m + 1);
    for _pass in 0..100 {
        let mut order: Vec<usize> = (0..g.n).collect();
        rng.shuffle(&mut order);
        let mut moved = false;
        for &i in &order {
            let k_i = g.degree(i);
            let c = comm[i];
            // weight from i to each community (self-loop excluded)
            let mut w_to: BTreeMap<usize, f64> = BTreeMap::new();
            for (&j, &w) in &g.adj[i] {
                if j != i {
                    *w_to.entry(comm[j]).or_insert(0.0) += w;
                }
            }
            let a = w_to.get(&c).copied().unwrap_or(0.0);
            // remove i from c
            if let Some(e) = d.get_mut(&c) {
                *e -= k_i;
            }
            // candidate gains (insert gain relative to the removed state)
            let gain = |b: f64, d_d: f64| b / m - d_d * k_i / (2.0 * m * m);
            let mut best_gain = gain(a, d.get(&c).copied().unwrap_or(0.0));
            let mut best = c;
            for (&dd, &b) in &w_to {
                if dd == c {
                    continue;
                }
                let gd = gain(b, d.get(&dd).copied().unwrap_or(0.0));
                if gd > best_gain {
                    best_gain = gd;
                    best = dd;
                }
            }
            // fresh singleton candidate (gain 0), only if strictly better
            if 0.0 > best_gain {
                best = next_comm;
                next_comm += 1;
            }
            if best != c {
                moved = true;
            }
            comm[i] = best;
            *d.entry(best).or_insert(0.0) += k_i;
        }
        if !moved {
            break;
        }
    }
}

/// Aggregate `g` according to `comm`: each community becomes a super-node,
/// inter-community edges sum their weights, internal edges become self-loops.
/// Returns the new graph and the updated `map` (original node -> new level
/// node). Community ids are relabeled 0..K by smallest member index.
fn aggregate(g: &WeightedGraph, comm: &[usize], map: &[usize]) -> (WeightedGraph, Vec<usize>) {
    // relabel communities 0..K by smallest member index (deterministic)
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &c) in comm.iter().enumerate() {
        members.entry(c).or_default().push(i);
    }
    let mut keys: Vec<usize> = members.keys().copied().collect();
    keys.sort_by_key(|&c| members[&c][0]);
    let new_id: HashMap<usize, usize> = keys
        .iter()
        .enumerate()
        .map(|(new, &old)| (old, new))
        .collect();
    let k = keys.len();
    let mut g2 = WeightedGraph::new(k);
    for i in 0..g.n {
        for (&j, &w) in &g.adj[i] {
            if j < i {
                continue; // each undirected edge once (self-loop: j == i)
            }
            let (ci, cj) = (new_id[&comm[i]], new_id[&comm[j]]);
            g2.add_edge(ci, cj, w);
        }
    }
    let map2: Vec<usize> = map.iter().map(|&node| new_id[&comm[node]]).collect();
    (g2, map2)
}

/// Number of distinct community ids.
fn distinct_count(comm: &[usize]) -> usize {
    comm.iter().collect::<HashSet<_>>().len()
}

/// Deterministic relabeling of a partition to 0..K, communities ordered by
/// their smallest member id.
fn relabel_partition<Ix: IndexType>(label: HashMap<Ix, usize>, ids: &[Ix]) -> HashMap<Ix, usize> {
    let mut groups: BTreeMap<usize, Vec<Ix>> = BTreeMap::new();
    for &v in ids {
        if let Some(&l) = label.get(&v) {
            groups.entry(l).or_default().push(v);
        }
    }
    let mut keys: Vec<usize> = groups.keys().copied().collect();
    keys.sort_by_key(|&l| groups[&l].iter().min().copied());
    let new_id: HashMap<usize, usize> = keys
        .iter()
        .enumerate()
        .map(|(new, &old)| (old, new))
        .collect();
    ids.iter()
        .filter_map(|&v| label.get(&v).map(|&l| (v, new_id[&l])))
        .collect()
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

    /// Two undirected triangles joined by a bridge, as a valid DAG (all
    /// edges point forward): 1→2, 1→3, 2→3 | 3→4 | 4→5, 4→6, 5→6.
    fn two_triangles() -> Graph<Dag, Node, (), i64> {
        graph(&[(1, 2), (1, 3), (2, 3), (3, 4), (4, 5), (4, 6), (5, 6)], 6)
    }

    fn partition_of(pairs: &[(i64, usize)]) -> HashMap<i64, usize> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn two_triangles_bridge_scores_five_fourteenths() {
        let g = two_triangles();
        // communities {1,2,3} and {4,5,6}: m=7, l_c=3 each, d_c=7 each
        // Q = 2 × (3/7 − (7/14)²) = 5/14
        let p = partition_of(&[(1, 0), (2, 0), (3, 0), (4, 1), (5, 1), (6, 1)]);
        let q = g.modularity(&p).expect("valid partition");
        assert!((q - 5.0 / 14.0).abs() < 1e-12, "Q = {q}");
    }

    #[test]
    fn all_in_one_scores_zero() {
        let g = two_triangles();
        let p = partition_of(&[(1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0)]);
        assert_eq!(g.modularity(&p).expect("valid partition"), 0.0);
    }

    #[test]
    fn singletons_score_negative() {
        let g = two_triangles();
        let p = partition_of(&[(1, 0), (2, 1), (3, 2), (4, 3), (5, 4), (6, 5)]);
        // Q = −Σ (d_i/2m)² = −(4×(2/14)² + 2×(3/14)²) = −17/98
        let q = g.modularity(&p).expect("valid partition");
        assert!((q - (-17.0 / 98.0)).abs() < 1e-12, "Q = {q}");
        assert!(q < 0.0);
    }

    #[test]
    fn path_graph_split_scores_one_sixth() {
        // 1→2→3→4, partition {1,2} | {3,4}: m=3, l_c=1 each, d_c=3 each
        // Q = 2 × (1/3 − (3/6)²) = 1/6
        let g = graph(&[(1, 2), (2, 3), (3, 4)], 4);
        let p = partition_of(&[(1, 0), (2, 0), (3, 1), (4, 1)]);
        let q = g.modularity(&p).expect("valid partition");
        assert!((q - 1.0 / 6.0).abs() < 1e-12, "Q = {q}");
    }

    #[test]
    fn partition_must_cover_the_node_set_exactly() {
        let g = two_triangles();
        let missing = partition_of(&[(1, 0), (2, 0), (3, 0), (4, 1), (5, 1)]);
        assert!(matches!(
            g.modularity(&missing),
            Err(ModularityError::MissingNodes(v)) if v == vec![6]
        ));
        let mut unknown = partition_of(&[(1, 0), (2, 0), (3, 0), (4, 1), (5, 1), (6, 1)]);
        unknown.insert(99, 2);
        assert!(matches!(
            g.modularity(&unknown),
            Err(ModularityError::UnknownNodes(v)) if v == vec![99]
        ));
    }

    #[test]
    fn edgeless_graph_scores_zero() {
        let g = graph(&[], 3);
        let p = partition_of(&[(1, 0), (2, 1), (3, 2)]);
        assert_eq!(g.modularity(&p).expect("valid partition"), 0.0);
    }

    /// Naive reference: the double-sum definition
    /// Q = (1/2m) Σ_{i,j} [ A_ij − k_i·k_j/(2m) ] · δ(c_i, c_j),
    /// including the i == j terms, on the undirected projection.
    fn naive_modularity(g: &Graph<Dag, Node, (), i64>, partition: &HashMap<i64, usize>) -> f64 {
        let ids = g.all_ids();
        let mut adj: HashSet<(i64, i64)> = HashSet::new();
        let mut deg: HashMap<i64, u64> = ids.iter().map(|&id| (id, 0)).collect();
        for &v in &ids {
            if g.get(v).is_none() {
                continue;
            };
            for &w in g.children(v) {
                if !ids.contains(&w) {
                    continue;
                }
                let key = if v < w { (v, w) } else { (w, v) };
                if adj.insert(key) {
                    *deg.get_mut(&v).expect("v in ids") += 1;
                    *deg.get_mut(&w).expect("w in ids") += 1;
                }
            }
        }
        let m = adj.len() as f64;
        if m == 0.0 {
            return 0.0;
        }
        let mut sum = 0.0;
        for &i in &ids {
            for &j in &ids {
                if partition[&i] != partition[&j] {
                    continue;
                }
                let a = if i != j && adj.contains(&(if i < j { (i, j) } else { (j, i) })) {
                    1.0
                } else {
                    0.0
                };
                let ki = deg[&i] as f64;
                let kj = deg[&j] as f64;
                sum += a - ki * kj / (2.0 * m);
            }
        }
        sum / (2.0 * m)
    }

    #[test]
    fn matches_naive_on_random_dags_and_partitions() {
        for seed in 1..=8u64 {
            let g: Graph<Dag, Node, (), i64> = random_dag(10, 0.2, seed);
            // deterministic pseudo-random partition: 3 communities spread
            // by a hash of the node id
            let p: HashMap<i64, usize> = g
                .all_ids()
                .iter()
                .map(|&id| {
                    let h = (id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                    (id, (h >> 32) as usize % 3)
                })
                .collect();
            let fast = g.modularity(&p).expect("valid partition");
            let slow = naive_modularity(&g, &p);
            assert!(
                (fast - slow).abs() < 1e-9,
                "seed {seed}: community-form {fast} != naive {slow}"
            );
            // invariant: the all-in-one partition always scores exactly 0
            let all: HashMap<i64, usize> = g.all_ids().iter().map(|&id| (id, 0)).collect();
            assert_eq!(g.modularity(&all).expect("valid partition"), 0.0);
        }
    }

    /// Both detectors must recover the known optimum of the two-triangles
    /// graph: communities {1,2,3} and {4,5,6}, Q = 5/14.
    fn assert_two_triangles_optimum(g: &Graph<Dag, Node, (), i64>, p: &HashMap<i64, usize>) {
        assert_eq!(p[&1], p[&2]);
        assert_eq!(p[&2], p[&3]);
        assert_eq!(p[&4], p[&5]);
        assert_eq!(p[&5], p[&6]);
        assert_ne!(p[&1], p[&4]);
        let q = g.modularity(p).expect("valid partition");
        assert!((q - 5.0 / 14.0).abs() < 1e-9, "Q = {q}");
    }

    #[test]
    fn louvain_finds_two_triangles_optimum() {
        let g = two_triangles();
        for seed in 1..=5u64 {
            let p = g.louvain_communities(seed);
            assert_two_triangles_optimum(&g, &p);
        }
    }

    #[test]
    fn label_propagation_finds_two_triangles_optimum() {
        let g = two_triangles();
        for seed in 1..=5u64 {
            let p = g.label_propagation_communities(seed);
            assert_two_triangles_optimum(&g, &p);
        }
    }

    #[test]
    fn communities_deterministic_given_seed() {
        let g: Graph<Dag, Node, (), i64> = random_dag(12, 0.3, 7);
        assert_eq!(g.louvain_communities(42), g.louvain_communities(42));
        assert_eq!(
            g.label_propagation_communities(42),
            g.label_propagation_communities(42)
        );
    }

    #[test]
    fn louvain_never_worse_than_singletons() {
        // local moving only accepts non-decreasing modularity moves, so the
        // final partition must score at least the initial singleton one
        for seed in 1..=8u64 {
            let g: Graph<Dag, Node, (), i64> = random_dag(10, 0.3, seed);
            let p = g.louvain_communities(seed);
            let q = g.modularity(&p).expect("valid partition");
            let singletons: HashMap<i64, usize> = g
                .all_ids()
                .iter()
                .enumerate()
                .map(|(i, &v)| (v, i))
                .collect();
            let q_sing = g.modularity(&singletons).expect("valid partition");
            assert!(
                q >= q_sing - 1e-9,
                "seed {seed}: louvain Q {q} < singletons Q {q_sing}"
            );
        }
    }

    #[test]
    fn communities_empty_and_edgeless() {
        let g: Graph<Dag, Node, (), i64> = Graph::new();
        assert!(g.louvain_communities(1).is_empty());
        assert!(g.label_propagation_communities(1).is_empty());

        // edgeless: every node keeps its own community
        let g = graph(&[], 3);
        let lv = g.louvain_communities(1);
        let lp = g.label_propagation_communities(1);
        for p in [&lv, &lp] {
            assert_eq!(p.len(), 3);
            assert_ne!(p[&1], p[&2]);
            assert_ne!(p[&2], p[&3]);
            assert_eq!(g.modularity(p).expect("valid partition"), 0.0);
        }
    }
}
