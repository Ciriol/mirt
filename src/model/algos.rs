//! Algorithmes structurels de `Graph` : classification de contraintes
//! (`classify_constraints`, `classify_structure`, `classify_raw_structure`,
//! règle des ancêtres disjoints), ordres topologiques (Kahn, énumération,
//! générations, tri lexicographique) et détection de cycles/diamants.
//! Déplacé depuis `model/mod.rs` — chantier A4 lot 5a (note vault 127).
//! Les helpers privés partagés avec du code restant dans `mod.rs` ou les
//! autres sous-modules (reachable, copy_*, edge_is_redundant, kuhn_augment…)
//! y restent : visibles depuis les descendants de `model`.

use std::collections::{HashMap, HashSet};

use super::{ConstraintClass, Graph, NodeData, TopologicalSortsError};
use crate::constraints::Constraints;
use crate::index::IndexType;

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Classifies the graph's structure against the constraint sets: which
    /// of [`crate::constraints::Multitree`] / [`crate::constraints::Dag`] the structure satisfies, or whether it
    /// contains a directed cycle (outside mirt's perimeter).
    ///
    /// Returns a [`ConstraintClass`] with a **witness** when the strict
    /// multitree invariants do not hold: the diamond pair `(a, b)` with two
    /// distinct paths `a -> b`, or one detected cycle in link order. The
    /// classification is deterministic (ascending id order).
    ///
    /// On a graph built through the validated API the result always matches
    /// the graph's own constraint parameter `C`; the method is meant for
    /// **imported / deserialized / otherwise unvalidated** data, to choose
    /// the right `Graph<C>` type — see also the auto-dispatched readers
    /// (`auto_from_node_link_json`, `auto_from_graphml`, feature-gated in
    /// the `io` module).
    ///
    /// Complexity: `O(n + e)` for the cycle check, plus the diamond check
    /// (ancestor sets in topological order + pairwise parent intersections,
    /// `O(Σ k_x² · |anc|)` over multi-parent nodes `x`).
    #[must_use]
    pub fn classify_constraints(&self) -> ConstraintClass<Ix> {
        // Links are read from the graph adjacency (`adj`, chantier A2) —
        // consistent with to_graphml / has_child, and meaningful on incoherent
        // graphs (e.g. hand-mutated fixtures) where the weights table may
        // diverge from the adjacency.
        let nodes: Vec<Ix> = self.nodes().keys().copied().collect();
        let mut links: Vec<(Ix, Ix)> = Vec::new();
        for &id in self.nodes().keys() {
            for &c in self.children(id) {
                links.push((id, c));
            }
        }
        classify_structure(&nodes, &links)
    }

    /// Topological order of all nodes (Kahn's algorithm), parents before
    /// children, ties broken by ascending id. O((V + E) log V).
    ///
    /// On an incoherent graph (e.g. deserialized without validation, with a
    /// cycle), Kahn's algorithm cannot emit the nodes inside the cycle:
    /// they are appended at the end in ascending id order, so the result
    /// always contains every node exactly once and the traversal terminates.
    #[must_use]
    pub fn topological_order(&self) -> Vec<Ix> {
        // P6 (lot 20, constat 2): the Kahn + min-heap skeleton is mutualized
        // into `kahn_order` (src/traversal.rs), shared with
        // `lexicographical_topological_sort`. Here the heap key is the id
        // itself: smallest id first, without re-sorting the frontier at
        // every step; cycle nodes are appended in ascending id order.
        self.kahn_order(|id, _| id)
    }

    /// All topological orders of the graph, enumerated by backtracking over
    /// Kahn's algorithm (at each step, any in-degree-0 node may come next).
    ///
    /// **The number of topological sorts can be exponential** (an
    /// antichain of k nodes has k! orders) — `limit` is a mandatory guard:
    /// the function returns at most `limit` sorts and fails with
    /// [`TopologicalSortsError::LimitExceeded`] as soon as a
    /// (limit + 1)-th sort would be produced. `limit = 0` therefore always
    /// fails on any graph (even empty, which has exactly one — empty —
    /// sort). Enumeration order is deterministic (ascending node id at each
    /// choice).
    ///
    /// On incoherent graphs with cycles, branches that dead-end (no
    /// available node before completion) are abandoned; the result may be
    /// incomplete but the traversal always terminates (best-effort, no
    /// panic). Recursion depth equals the node count, like
    /// [`Graph::paths_between`].
    pub fn all_topological_sorts(
        &self,
        limit: usize,
    ) -> Result<Vec<Vec<Ix>>, TopologicalSortsError> {
        // in-degree over existing parents only (dangling parents ignored —
        // best effort on incoherent graphs). MR-6b (note 119 G1): kept
        // inline — this variant deliberately differs from `indeg_map`
        // (which counts all parent backlinks).
        let mut indeg: HashMap<Ix, usize> = HashMap::new();
        let mut available: std::collections::BTreeSet<Ix> = std::collections::BTreeSet::new();
        for &v in self.nodes.keys() {
            let d = self
                .parents(v)
                .iter()
                .filter(|&&p| self.nodes.contains_key(&p))
                .count();
            indeg.insert(v, d);
            if d == 0 {
                available.insert(v);
            }
        }
        let mut out = Vec::new();
        let mut current = Vec::new();
        self.enum_sorts(&mut indeg, &mut available, &mut current, &mut out, limit)?;
        Ok(out)
    }

    /// Backtracking enumeration core of [`Graph::all_topological_sorts`].
    fn enum_sorts(
        &self,
        indeg: &mut HashMap<Ix, usize>,
        available: &mut std::collections::BTreeSet<Ix>,
        current: &mut Vec<Ix>,
        out: &mut Vec<Vec<Ix>>,
        limit: usize,
    ) -> Result<(), TopologicalSortsError> {
        if current.len() == self.nodes.len() {
            if out.len() >= limit {
                return Err(TopologicalSortsError::LimitExceeded { limit });
            }
            out.push(current.clone());
            return Ok(());
        }
        // BTreeSet iterates in ascending id order — deterministic enumeration
        let candidates: Vec<Ix> = available.iter().copied().collect();
        for v in candidates {
            available.remove(&v);
            current.push(v);
            let mut decremented: Vec<Ix> = Vec::new();
            let mut newly: Vec<Ix> = Vec::new();
            for &c in self.children(v) {
                if c == v {
                    continue; // self-loop guard (incoherent graphs)
                }
                if let Some(e) = indeg.get_mut(&c)
                    && *e > 0
                {
                    *e -= 1;
                    decremented.push(c);
                    if *e == 0 {
                        available.insert(c);
                        newly.push(c);
                    }
                }
            }
            self.enum_sorts(indeg, available, current, out, limit)?;
            // undo the choice
            for &c in &newly {
                available.remove(&c);
            }
            for &c in &decremented {
                if let Some(e) = indeg.get_mut(&c) {
                    *e += 1;
                }
            }
            current.pop();
            available.insert(v);
        }
        Ok(())
    }

    /// Topological generations (layers): nodes grouped by their depth in the
    /// DAG. Generation 0 contains all roots (nodes with no predecessors),
    /// generation `n` contains nodes whose longest path from any root has
    /// length `n`. Within each generation, nodes are sorted by ascending id.
    ///
    /// Equivalent to networkx `topological_generations` / rustworkx `layers()`.
    /// Useful for layered rendering (TUI, SVG export) and level-based
    /// algorithms. O(V + E).
    #[must_use]
    pub fn topological_generations(&self) -> Vec<Vec<Ix>> {
        // MR-6b (note 119 G1): Kahn longest-path loop mutualized into
        // `depth_map` (src/traversal.rs), shared with `depth`; the grouping
        // below is unchanged.
        let depth: HashMap<Ix, usize> = self.depth_map();
        // Group by depth, sort each generation by ascending id. Only real
        // nodes are grouped: a dangling child id can receive a depth entry
        // above but must not appear in the output.
        let max_depth = depth
            .iter()
            .filter(|(id, _)| self.nodes.contains_key(*id))
            .map(|(_, &d)| d)
            .max()
            .unwrap_or(0);
        let mut generations: Vec<Vec<Ix>> = vec![Vec::new(); max_depth + 1];
        for (&id, &d) in &depth {
            if self.nodes.contains_key(&id) {
                generations[d].push(id);
            }
        }
        // Nodes not reached (incoherent graph with cycles) go to generation 0
        for &id in self.nodes.keys() {
            if !depth.contains_key(&id) {
                generations[0].push(id);
            }
        }
        for generation in &mut generations {
            generation.sort_unstable();
        }
        generations
    }

    /// Lexicographical topological sort: topological order where ties are
    /// broken by a user-provided key extracted from the node payload.
    ///
    /// Equivalent to networkx `lexicographical_topological_sort(G, key)`.
    /// Nodes are emitted parents-before-children; when multiple nodes are
    /// available (indegree 0), the one with the smallest key comes first.
    /// On an incoherent graph (cycle), the nodes Kahn's algorithm cannot emit
    /// are appended at the end sorted by (key, id), so every node appears
    /// exactly once. O((V + E) log V).
    #[must_use]
    pub fn lexicographical_topological_sort<K: Ord>(&self, key: impl Fn(&N) -> K) -> Vec<Ix> {
        // P6 (lot 20, constat 2): same Kahn + min-heap skeleton
        // (`kahn_order`, src/traversal.rs) as `topological_order`; the heap
        // key is the payload key, so the smallest key comes first and a key
        // tie falls back to the heap's id order. Cycle nodes are appended at
        // the end sorted by (key, id), so every node appears exactly once.
        self.kahn_order(|_, n| key(n))
    }

    /// True if the directed graph contains a back edge (a cycle). The DFS
    /// state is shared across all starts: roots first, then any unvisited
    /// node, so a cycle in a disconnected component without a root (possible
    /// in an imported/incoherent graph) is still detected.
    #[must_use]
    pub fn has_back_edge(&self) -> bool {
        self.find_cycle().is_some()
    }

    /// First directed cycle found, as a witness node on the cycle.
    /// Iterative DFS over all components (roots first, then any unvisited
    /// node, so a cycle in a rootless disconnected component is still
    /// found). `None` when the graph is acyclic. Never panics on
    /// incoherent input: dangling ids are marked finished and skipped.
    pub(crate) fn find_cycle(&self) -> Option<Ix> {
        // A back edge is an edge to a node still on the current stack
        // (gray); nodes finished by a previous start (black) are cross
        // edges, not cycles. The witness is the gray node hit by the back
        // edge — it lies on the cycle. P6 (lot 20, constat 3): the iterative
        // 3-color DFS is mutualized into `dfs3` (src/traversal.rs), shared
        // with `find_diamond` and `immediate_dominators`. Starts are sorted
        // (roots first, then any unvisited node, so rootless components are
        // still covered) and the color map is SHARED across starts: the
        // witness is deterministic for a given graph. Dangling ids are
        // marked finished so a later edge to them is not misread as a back
        // edge.
        let mut starts = self.root_ids();
        let mut rest: Vec<Ix> = self.nodes.keys().copied().collect();
        rest.sort_unstable();
        starts.extend(rest);
        self.dfs3(
            &starts,
            false,
            // A3-1 (arbitrage 2026-12-30 « cache local des slices ») : un
            // seul get HashMap par visite — `adj` directement (invariant
            // dense : clés == nœuds, donc `None` exactement pour les ids
            // pendants, comme le nodes.get d'avant ; jamais de panic sur
            // entrée incohérente, les ids pendants sont skippés). Évite le
            // double get nodes.get + children(→ adj.get) introduit par A2.
            |cur| self.adj.get(&cur).map(|a| a.children.clone()),
            |_| Some(2),
            |_, _, nxt| Some(nxt),
            |_, _, _| None,
            |_| {},
        )
    }

    /// True if the DAG contains a diamond (a node reachable by two directed
    /// paths from a common ancestor, detected as a black node revisited
    /// within a single root's DFS).
    #[must_use]
    pub fn has_diamond(&self) -> bool {
        self.find_diamond().is_some()
    }

    /// First diamond found, as a witness pair `(root, node)`: `node` is
    /// reached by two distinct directed paths from `root` (a black node
    /// revisited within a single root's DFS). `None` when the graph has no
    /// diamond. DFS starts are the roots only: meaningful on acyclic graphs
    /// (every component then has a root). Never panics on incoherent input.
    pub(crate) fn find_diamond(&self) -> Option<(Ix, Ix)> {
        // P6 (lot 20, constat 3): built on the shared 3-color DFS core `dfs3`
        // (src/traversal.rs). The color map is FRESH per root: a black node
        // revisited within a single root's DFS means two distinct directed
        // paths from that root — the witness is (root, node). Dangling ids
        // keep their gray color, so a later edge to them is a back-edge
        // skip, not a diamond.
        self.dfs3(
            &self.root_ids(),
            true,
            // A3-1 (arbitrage 2026-12-30 « cache local des slices ») : un
            // seul get HashMap par visite — `adj` directement (invariant
            // dense : clés == nœuds, donc `None` exactement pour les ids
            // pendants, comme le nodes.get d'avant ; jamais de panic sur
            // entrée incohérente, les ids pendants sont skippés). Évite le
            // double get nodes.get + children(→ adj.get) introduit par A2.
            |cur| self.adj.get(&cur).map(|a| a.children.clone()),
            |_| None,
            |_, _, _| None,
            |r, _, nxt| Some((r, nxt)),
            |_| {},
        )
    }
}

/// Classifies a raw node/link list without building a graph.
///
/// This is the public raw-input counterpart of [`Graph::classify_constraints`].
/// It returns whether the structure satisfies [`crate::constraints::Multitree`],
/// only [`crate::constraints::Dag`], or contains a directed cycle, with a
/// deterministic witness for the latter two cases. A self-loop is reported as
/// a cyclic singleton.
///
/// Unlike [`crate::builder::GraphBuilder`], this classifier is **tolerant**:
/// link endpoints outside `nodes` are added to the structure, and duplicate
/// node ids and links are deduplicated. It only classifies the supplied
/// structure; it does not validate payloads or construct a validated graph.
/// Use `GraphBuilder` when fail-closed construction is required.
///
/// Disconnected structures (forests) classify as
/// [`ConstraintClass::Multitree`]: the invariants are per component and
/// connectivity is not required.
///
/// Nodes and adjacency lists are processed in ascending id order, so the result
/// is deterministic and independent of input ordering. The cycle check is
/// `O(n + e)`; diamond detection additionally computes ancestor sets in
/// topological order, as documented on [`Graph::classify_constraints`].
#[must_use]
pub fn classify_raw_structure<Ix: IndexType>(
    nodes: &[Ix],
    links: &[(Ix, Ix)],
) -> ConstraintClass<Ix> {
    classify_structure(nodes, links)
}

/// Structural constraint classification over a raw node/link list:
/// which constraint set the structure satisfies, with a witness when it
/// does not satisfy the strict multitree invariants.
///
/// Tolerates incoherent inputs (link endpoints outside the declared node
/// list are added to the node set; duplicate links are deduplicated).
/// Deterministic: nodes, parents and children are processed in ascending
/// id order, so the returned witnesses are stable across runs.
///
/// Algorithm:
/// 1. **Cycle** — Kahn's topological sort; if nodes remain, each remaining
///    node has a remaining parent (Kahn invariant), so walking up parents
///    from the smallest remaining node must loop: the loop, reversed,
///    is a witness cycle in link order.
/// 2. **Diamond** (acyclic only) — the disjoint-ancestor rule used by
///    [`Graph::link_weighted`]: a diamond exists iff some node `x` has two
///    parents `p1 != p2` whose ancestor-OR-self sets intersect; any common
///    element `a` gives two distinct paths `a -> x` (via `p1` and via
///    `p2`). Ancestor sets are computed in topological order.
/// 3. Otherwise the structure is a strict multitree.
pub(crate) fn classify_structure<Ix: IndexType>(
    nodes: &[Ix],
    links: &[(Ix, Ix)],
) -> ConstraintClass<Ix> {
    // Node set: declared nodes + link endpoints (tolerates incoherent input).
    let mut ids: Vec<Ix> = nodes.to_vec();
    for &(a, b) in links {
        ids.push(a);
        ids.push(b);
    }
    ids.sort_unstable();
    ids.dedup();

    // Adjacency, sorted and deduplicated (determinism).
    let mut children: HashMap<Ix, Vec<Ix>> = ids.iter().map(|&id| (id, Vec::new())).collect();
    let mut parents: HashMap<Ix, Vec<Ix>> = ids.iter().map(|&id| (id, Vec::new())).collect();
    for &(a, b) in links {
        if let Some(v) = children.get_mut(&a) {
            v.push(b);
        }
        if let Some(v) = parents.get_mut(&b) {
            v.push(a);
        }
    }
    for v in children.values_mut() {
        v.sort_unstable();
        v.dedup();
    }
    for v in parents.values_mut() {
        v.sort_unstable();
        v.dedup();
    }

    // 1. Cycle detection (Kahn). `topo` collects the processing order.
    let mut indeg: HashMap<Ix, usize> = ids
        .iter()
        .map(|&id| {
            let d = parents.get(&id).map_or(0, Vec::len);
            (id, d)
        })
        .collect();
    let mut queue: Vec<Ix> = ids
        .iter()
        .filter(|&&id| indeg.get(&id).copied().unwrap_or(0) == 0)
        .copied()
        .collect();
    let mut topo: Vec<Ix> = Vec::with_capacity(ids.len());
    let mut qi = 0;
    while qi < queue.len() {
        let u = queue[qi];
        qi += 1;
        topo.push(u);
        if let Some(chs) = children.get(&u) {
            for &v in chs {
                if let Some(d) = indeg.get_mut(&v) {
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        queue.push(v);
                    }
                }
            }
        }
    }

    if topo.len() < ids.len() {
        // Cycle: every unprocessed node has an unprocessed parent (Kahn
        // invariant), so walking up parents from the smallest unprocessed
        // node must loop. The walked path follows parent edges (reversed
        // links); reversing the loop segment gives the cycle in link order.
        let remaining: HashSet<Ix> = ids
            .iter()
            .filter(|id| indeg.get(*id).copied().unwrap_or(0) > 0)
            .copied()
            .collect();
        let start = remaining.iter().min().copied().unwrap_or(ids[0]);
        let mut path: Vec<Ix> = Vec::new();
        let mut pos: HashMap<Ix, usize> = HashMap::new();
        let mut cur = start;
        let cycle = loop {
            if let Some(&p) = pos.get(&cur) {
                // Loop closed: reverse the segment to get link order
                // (walk followed parent edges, i.e. reversed links).
                break path[p..].iter().rev().copied().collect::<Vec<Ix>>();
            }
            pos.insert(cur, path.len());
            path.push(cur);
            // Smallest remaining parent (parents are sorted). Unreachable
            // fallback `cur` itself: the Kahn invariant guarantees a
            // remaining parent exists for every remaining node.
            let mut next = cur;
            if let Some(ps) = parents.get(&cur) {
                for &p in ps {
                    if remaining.contains(&p) {
                        next = p;
                        break;
                    }
                }
            }
            cur = next;
        };
        return ConstraintClass::Cyclic { cycle };
    }

    // 2. Diamond detection (the graph is acyclic here) — the disjoint-ancestor
    // rule, mutualized into `disjoint_ancestors_diamond` (P6, lot 20,
    // constat 3; the same rule as `link_creates_diamond`, applied to a
    // tentative edge).
    if let Some((a, x)) = disjoint_ancestors_diamond(&ids, &parents, &topo) {
        return ConstraintClass::Dag { diamond: (a, x) };
    }

    ConstraintClass::Multitree
}

/// Disjoint-ancestor rule (diamond detection), shared by
/// [`classify_structure`] (step 2) and — specialized to a tentative edge —
/// by [`Graph::link_creates_diamond`]: a diamond exists iff some node `x`
/// has two parents `p1 != p2` whose ancestor-OR-self sets intersect; any
/// common element `a` gives two distinct paths `a -> x` (via `p1` and via
/// `p2`).
///
/// `ids` must be the sorted node list, `parents` the sorted deduplicated
/// parent lists, and `topo` a topological order of the (acyclic) graph.
/// Ancestor-OR-self sets are computed in topological order:
/// `anc[v] = {v} ∪ ⋃ anc[parents of v]`. Returns the first witness `(a, x)`
/// (smallest common ancestor of the parent pair); deterministic because
/// `ids` and the parent lists are sorted.
fn disjoint_ancestors_diamond<Ix: IndexType>(
    ids: &[Ix],
    parents: &HashMap<Ix, Vec<Ix>>,
    topo: &[Ix],
) -> Option<(Ix, Ix)> {
    // Ancestor-OR-self sets in topological order: anc[v] = {v} ∪ ⋃ parents' anc.
    let mut anc: HashMap<Ix, HashSet<Ix>> = HashMap::new();
    for &v in topo {
        let mut s = HashSet::new();
        s.insert(v);
        if let Some(ps) = parents.get(&v) {
            for &p in ps {
                if let Some(ap) = anc.get(&p) {
                    s.extend(ap.iter().copied());
                }
            }
        }
        anc.insert(v, s);
    }
    // Disjoint-ancestor rule: a diamond exists iff some node has two
    // parents whose ancestor-OR-self sets intersect.
    for &x in ids {
        let Some(ps) = parents.get(&x) else {
            continue;
        };
        for i in 0..ps.len() {
            for j in (i + 1)..ps.len() {
                let (pi, pj) = (ps[i], ps[j]);
                let common = match (anc.get(&pi), anc.get(&pj)) {
                    (Some(a), Some(b)) => a.intersection(b).min().copied(),
                    _ => None,
                };
                if let Some(a) = common {
                    return Some((a, x));
                }
            }
        }
    }
    None
}
