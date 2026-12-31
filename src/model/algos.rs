//! Algorithmes structurels de `Graph` : classification de contraintes
//! (`classify_constraints`, `classify_structure`, `classify_raw_structure`,
//! règle des ancêtres disjoints), ordres topologiques (Kahn, énumération,
//! générations, tri lexicographique), détection de cycles/diamants et
//! transformations (réduction transitive, contraction, opérations ensemblistes,
//! duplication de sous-arbre et meld).
//! Déplacé depuis `model/mod.rs` — chantier A4 lots 5a/5b (note vault 127).
//! Les helpers privés partagés avec du code restant dans `mod.rs` ou les
//! autres sous-modules (reachable, copy_*, edge_is_redundant, kuhn_augment…)
//! y restent : visibles depuis les descendants de `model`.

use std::collections::{HashMap, HashSet};

use super::{
    ConstraintClass, ContractError, Graph, LinkError, Node, NodeData, TopologicalSortsError,
    UnionError,
};
use crate::constraints::{Constraints, UniquePath};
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

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Copies ALL nodes into `out`, with links cleared (predicate
    /// constantly true) — the historical inline loop of the
    /// transitive-reduction pair.
    fn copy_all_nodes_into(&self, out: &mut Self)
    where
        N: Clone,
    {
        self.copy_nodes_into(out, |_| true);
    }

    /// Transitive reduction. In a multitree every edge is essential (there is a
    /// unique directed path between comparable nodes, so no edge is transitive),
    /// hence on a valid multitree this is the identity; on a general DAG it
    /// removes redundant edges. Useful as a test invariant:
    /// `assert_eq!(g, g.transitive_reduction())`.
    /// Ref: Kirsh CHI'94 (no diamond ⟺ unique path).
    ///
    /// An edge `id -> c` is redundant iff another child `w` of `id` reaches
    /// `c` — checked with a reachability query (early-exit BFS), **not** by
    /// enumerating paths: `paths_between` materializes all paths, which is
    /// exponential (2^k) on stacked diamonds of a general DAG (code-scanning
    /// alert #6). This keeps the reduction polynomial on any input.
    ///
    /// Known limit (P1 debt, plan note 106 MR 1 bounded sweep): like
    /// [`Graph::filter`], this infallible signature cannot refuse
    /// incoherent input — a kept link without a weight entry receives
    /// `E::default()` and a rejected re-application is ignored. Validate
    /// the source graph first when the input may be incoherent; the
    /// fail-closed variant is [`Graph::try_transitive_reduction`] (P1 MR 3).
    #[must_use]
    pub fn transitive_reduction(&self) -> Graph<C, N, E, Ix>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut out = Graph::new();
        // MR-6c (note 119 G3): node-copy loop mutualized into
        // `copy_all_nodes_into` and the redundancy check into
        // `edge_is_redundant` (byte-for-byte identical in both variants).
        // The re-link loop stays inline on purpose: unsorted order,
        // `let _ =` error ignoring and the `E::default()` fallback on a
        // missing weight entry are the infallible contract —
        // `try_transitive_reduction` re-links in sorted order and fails
        // closed with `MissingWeight`.
        self.copy_all_nodes_into(&mut out);
        for &id in self.nodes.keys() {
            for &c in self.children(id) {
                // keep edge id->c only if no other path id->...->c exists,
                // i.e. no other child w of id reaches c
                if !self.edge_is_redundant(id, c) {
                    if let Some(w) = self.weights.get(&(id, c)) {
                        let _ = out.link_weighted(id, c, w.clone());
                    } else {
                        let _ = out.link(id, c);
                    }
                }
            }
        }
        out
    }

    /// Fail-closed variant of [`Graph::transitive_reduction`] (P1 MR 3,
    /// plan note 111 item F): same redundancy check (early-exit BFS
    /// reachability, polynomial on any input), but incoherent input is
    /// **refused** instead of silently defaulted — a kept link without a
    /// weight entry returns [`LinkError::MissingWeight`] and a rejected
    /// re-application (e.g. `NodeNotFound` on a dangling child, `Cycle` on
    /// an incoherent source) propagates its [`LinkError`]. Nodes and
    /// children are re-applied in sorted order so the first error witness
    /// is deterministic.
    ///
    /// Boundary: like [`Graph::try_filter`], this does not replace
    /// [`Graph::validate_global`] and adds no `C: GlobalConstraints` bound.
    pub fn try_transitive_reduction(&self) -> Result<Graph<C, N, E, Ix>, LinkError<Ix>>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut out = Graph::new();
        // MR-6c (note 119 G3): node-copy loop mutualized into
        // `copy_all_nodes_into` and the redundancy check into
        // `edge_is_redundant` (see `transitive_reduction`). The re-link
        // loop stays inline on purpose: sorted ids/children give a
        // deterministic first-error witness and `?` / `MissingWeight` are
        // the fail-closed contract.
        self.copy_all_nodes_into(&mut out);
        let mut ids: Vec<Ix> = self.nodes.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            let mut children: Vec<Ix> = self.children(id).to_vec();
            children.sort_unstable();
            for c in children {
                // keep edge id->c only if no other path id->...->c exists,
                // i.e. no other child w of id reaches c
                if self.edge_is_redundant(id, c) {
                    continue;
                }
                match self.weights.get(&(id, c)) {
                    Some(w) => out.link_weighted(id, c, w.clone())?,
                    None => {
                        return Err(LinkError::MissingWeight {
                            origin: id,
                            destination: c,
                        });
                    }
                }
            }
        }
        Ok(out)
    }

    /// Contracts node `merge` into node `keep`: `merge` is removed and all
    /// its incident edges are redirected to `keep` (parents `p→merge` become
    /// `p→keep`, children `merge→c` become `keep→c`, weights preserved).
    ///
    /// Semantics (networkx `contracted_nodes` with `self_loops=False`):
    /// - edges **between** `keep` and `merge` (either direction) become
    ///   self-loops and are **dropped**;
    /// - a redirected edge that **already exists** (same endpoints) is
    ///   skipped — the existing edge is kept, weights are not summed;
    /// - the payload of `keep` is kept as-is (payload-level merging is
    ///   domain-specific and out of scope).
    ///
    /// **Atomic and constraint-checked**: the contraction runs on a clone
    /// and every redirected link is validated with the graph's `Constraints`
    /// (a contraction can create a cycle or a diamond); on any violation
    /// [`ContractError::InvalidLink`] is returned and `self` is left
    /// **unchanged**. An incident link without a weight entry (incoherent
    /// input) is also refused ([`LinkError::MissingWeight`]) instead of
    /// being silently dropped. O(V + E) plus the validation cost of the
    /// redirected links.
    pub fn contract_nodes(&mut self, keep: Ix, merge: Ix) -> Result<(), ContractError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        if keep == merge {
            return Err(ContractError::SameNode(keep));
        }
        if !self.nodes.contains_key(&keep) {
            return Err(ContractError::NodeNotFound(keep));
        }
        if !self.nodes.contains_key(&merge) {
            return Err(ContractError::NodeNotFound(merge));
        }
        // capture merge's incident edges (sorted for determinism) before
        // removal, weights included. Fail-closed: an incident link without
        // a weight entry (incoherent input) is refused instead of being
        // silently skipped. Edges between `keep` and `merge` are dropped by
        // semantics (self-loops) and need no weight lookup.
        let mut parents: Vec<Ix> = self.parents(merge).to_vec();
        let mut children: Vec<Ix> = self.children(merge).to_vec();
        parents.sort_unstable();
        children.sort_unstable();
        let mut parent_weights: Vec<(Ix, E)> = Vec::with_capacity(parents.len());
        for &p in &parents {
            if p == keep {
                continue; // keep↔merge edge: self-loop, dropped
            }
            let Some(w) = self.weights.get(&(p, merge)) else {
                return Err(ContractError::InvalidLink(LinkError::MissingWeight {
                    origin: p,
                    destination: merge,
                }));
            };
            parent_weights.push((p, w.clone()));
        }
        let mut child_weights: Vec<(Ix, E)> = Vec::with_capacity(children.len());
        for &c in &children {
            if c == keep {
                continue; // self-loop, dropped
            }
            let Some(w) = self.weights.get(&(merge, c)) else {
                return Err(ContractError::InvalidLink(LinkError::MissingWeight {
                    origin: merge,
                    destination: c,
                }));
            };
            child_weights.push((c, w.clone()));
        }

        // clone-on-write: any validation failure leaves self unchanged
        let mut g = self.clone();
        g.remove_node(merge).map_err(ContractError::InvalidLink)?;
        for (p, w) in parent_weights {
            match g.link_weighted(p, keep, w) {
                Ok(()) => {}
                Err(LinkError::AlreadyExists) => {} // duplicate: keep existing
                Err(e) => return Err(ContractError::InvalidLink(e)),
            }
        }
        for (c, w) in child_weights {
            match g.link_weighted(keep, c, w) {
                Ok(()) => {}
                Err(LinkError::AlreadyExists) => {} // duplicate: keep existing
                Err(e) => return Err(ContractError::InvalidLink(e)),
            }
        }
        *self = g;
        Ok(())
    }

    /// Disjoint union of `self` and `other`: a new graph containing every
    /// node and link of both, with payloads and weights cloned.
    ///
    /// **Id sets must be disjoint** ([`UnionError::NodeIdConflict`]
    /// otherwise, reporting the smallest conflicting id for determinism) — for conflict-renaming merges see [`Graph::meld`]
    /// (specialized to `Node` payloads under `UniquePath`). Every link of
    /// `other` is re-applied through the usual validation on the combined
    /// graph: the union is **fail-closed** ([`UnionError::InvalidLink`], no
    /// partial result), including a link of `other` without a weight entry
    /// ([`LinkError::MissingWeight`]) — never silently dropped or given a
    /// default weight. With disjoint id sets and individually valid inputs
    /// the combined graph is always valid (no path can span both graphs),
    /// so the validation mainly protects against incoherent (e.g.
    /// unvalidated-import) inputs.
    ///
    /// Ref: networkx `disjoint_union`.
    pub fn union(&self, other: &Graph<C, N, E, Ix>) -> Result<Graph<C, N, E, Ix>, UnionError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        // smallest conflicting id, for a deterministic error
        let mut conflict: Option<Ix> = None;
        for &id in other.nodes().keys() {
            if self.nodes.contains_key(&id) && conflict.is_none_or(|c| id < c) {
                conflict = Some(id);
            }
        }
        if let Some(id) = conflict {
            return Err(UnionError::NodeIdConflict(id));
        }
        let mut g = self.clone();
        // MR-6c élargi (note 119 G3): node-copy loop kept inline on purpose
        // — it iterates `other`'s nodes into a `self.clone()` base, a
        // different shape from `copy_ids_into` (used by
        // `intersection`/`difference`).
        for (&id, n) in other.nodes() {
            let mut n2 = n.clone();
            // chantier A2: no adjacency in the payload to clear — `add_node`
            // inserts a fresh empty `adj` entry, rebuilt by link_weighted below
            n2.set_id(id);
            g.add_node(n2);
        }
        // deterministic link order (ascending endpoints); adjacency is the
        // link source of truth and every link must carry its weight entry —
        // a weightless link of `other` (incoherent input) is refused with
        // LinkError::MissingWeight instead of being silently dropped. Edges
        // are sorted before any check so the first error is deterministic.
        let mut edge_list: Vec<(Ix, Ix)> = Vec::new();
        for &a in other.nodes().keys() {
            for &b in other.children(a) {
                edge_list.push((a, b));
            }
        }
        // MR-6c élargi (note 119 G3): sorted fail-closed re-application
        // mutualized into `reapply_edges_fail_closed` (shared with
        // `intersection`/`difference`); `union` differs only by the weight
        // source (`other`) and the error wrapping, both explicit here.
        // The edge-SELECTION loop above stays inline (all of `other`'s
        // links).
        Self::reapply_edges_fail_closed(&mut g, other, edge_list)
            .map_err(UnionError::InvalidLink)?;
        Ok(g)
    }

    /// Intersection of `self` and `other`: a new graph containing the nodes
    /// present in **both** graphs (by id) and the links present in both
    /// (same `(origin, dest)` pair). Payloads and weights are cloned from
    /// `self` (documented choice: `self` wins on shared elements).
    ///
    /// The result is a subgraph of `self` (and of `other`), so it is always
    /// valid when both inputs are: links are re-applied through
    /// [`Graph::link_weighted`] in ascending endpoint order (deterministic),
    /// which can only fail on **incoherent** inputs (e.g. unvalidated
    /// imports) — fail-closed, no partial result ([`LinkError`]).
    ///
    /// Ref: networkx `intersection`.
    pub fn intersection(
        &self,
        other: &Graph<C, N, E, Ix>,
    ) -> Result<Graph<C, N, E, Ix>, LinkError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        let mut g: Graph<C, N, E, Ix> = Graph::new();
        // common nodes, ascending id order (deterministic), payloads from self
        let mut common: Vec<Ix> = self
            .nodes()
            .keys()
            .filter(|id| other.nodes().contains_key(*id))
            .copied()
            .collect();
        common.sort_unstable();
        // MR-6c élargi (note 119 G3): node-copy loop mutualized into
        // `copy_ids_into` (byte-for-byte identical in `difference`).
        self.copy_ids_into(&mut g, &common);
        // common links (same endpoint pair in both graphs), weights from self.
        // Adjacency is the link source of truth on both sides; a common link
        // without a weight entry in `self` (incoherent input) is refused
        // instead of being silently dropped. Edges are sorted before any
        // check so the first error is deterministic.
        let mut edge_list: Vec<(Ix, Ix)> = Vec::new();
        for &a in self.nodes().keys() {
            for &b in self.children(a) {
                if other.has_child(a, b) {
                    edge_list.push((a, b));
                }
            }
        }
        // MR-6c élargi (note 119 G3): sorted fail-closed re-application
        // mutualized into `reapply_edges_fail_closed` (byte-for-byte
        // identical tail in `difference`; `union` reuses it with
        // weights_source = other + UnionError mapping). The edge-SELECTION
        // loop above stays inline: it encodes the intersection semantics.
        Self::reapply_edges_fail_closed(&mut g, self, edge_list)?;
        Ok(g)
    }

    /// Difference of `self` and `other`: a new graph containing the nodes
    /// of `self` **absent** from `other` (by id), and the links of `self`
    /// whose both endpoints survive. Payloads and weights are cloned from
    /// `self`.
    ///
    /// Note: a link of `self` between surviving endpoints cannot exist in
    /// `other` (otherwise `other` would contain those endpoints, which would
    /// then not survive) — so filtering on surviving endpoints is the whole
    /// semantics on coherent inputs.
    ///
    /// The result is a subgraph of `self`, so it is always valid when
    /// `self` is: links are re-applied through [`Graph::link_weighted`] in
    /// ascending endpoint order (deterministic), which can only fail on
    /// **incoherent** inputs — fail-closed, no partial result
    /// ([`LinkError`]).
    ///
    /// Together with [`Graph::intersection`] this partitions the **node
    /// set** of `self`: `self.difference(other)` and
    /// `self.intersection(other)` have disjoint id sets, and their
    /// [`Graph::union`] rebuilds the nodes of `self`. For **links**, a link
    /// of `self` with at least one endpoint in `other` but absent from
    /// `other`'s own links belongs to neither side (pendant links are
    /// dropped, same semantics as networkx).
    ///
    /// Ref: networkx `difference`.
    pub fn difference(
        &self,
        other: &Graph<C, N, E, Ix>,
    ) -> Result<Graph<C, N, E, Ix>, LinkError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        let mut g: Graph<C, N, E, Ix> = Graph::new();
        // nodes of self absent from other, ascending id order (deterministic)
        let mut kept: Vec<Ix> = self
            .nodes()
            .keys()
            .filter(|id| !other.nodes().contains_key(*id))
            .copied()
            .collect();
        kept.sort_unstable();
        // MR-6c élargi (note 119 G3): node-copy loop mutualized into
        // `copy_ids_into` (byte-for-byte identical in `intersection`).
        self.copy_ids_into(&mut g, &kept);
        // links of self with both endpoints surviving (see doc note above).
        // Adjacency is the link source of truth; a surviving link without a
        // weight entry (incoherent input) is refused instead of being
        // silently dropped. Edges are sorted before any check so the first
        // error is deterministic.
        let mut edge_list: Vec<(Ix, Ix)> = Vec::new();
        for &a in self.nodes().keys() {
            if other.nodes().contains_key(&a) {
                continue;
            }
            for &b in self.children(a) {
                if !other.nodes().contains_key(&b) {
                    edge_list.push((a, b));
                }
            }
        }
        // MR-6c élargi (note 119 G3): sorted fail-closed re-application
        // mutualized into `reapply_edges_fail_closed` (see `intersection`).
        // The edge-SELECTION loop above stays inline: it encodes the
        // difference semantics (surviving endpoints).
        Self::reapply_edges_fail_closed(&mut g, self, edge_list)?;
        Ok(g)
    }
}

/// Allocate `count` fresh node ids, all **strictly above** every id in
/// `taken`, in ascending order (F8, vault note 119).
///
/// The allocation is computed in the **Ix space** (max over `Ix: Ord`, then
/// successors), not through `to_usize` alone: `to_usize` wraps negative ids
/// (`-1i64 as usize` is `usize::MAX`) and `from_usize` saturates at the
/// type's max, so a `usize`-space maximum makes every fresh id collide with
/// an existing one — and the raw node insertion being an unconditional
/// `HashMap::insert`, the collision silently **replaces** the existing node
/// (data loss with `Ok` returned, or a `SelfLoop` when a link is remapped
/// onto itself).
///
/// Returns [`LinkError::IdSpaceExhausted`] when no id above the current
/// maximum exists (`max == Ix::MAX`) or can be computed (max ≥ 0 not
/// representable as `usize` — exotic 32-bit targets with `i64`/`u64` ids).
///
/// Relies on the documented [`IndexType::from_usize`] contract (saturating
/// at the type's max): `from_usize(usize::MAX)` is the type's maximum and
/// `from_usize(0)` is zero.
fn allocate_fresh_ids<Ix: IndexType>(
    taken: &HashSet<Ix>,
    count: usize,
) -> Result<Vec<Ix>, LinkError<Ix>> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let zero = Ix::from_usize(0);
    let ix_max = Ix::from_usize(usize::MAX);
    // Starting point of the monotone scan, in usize space.
    let mut k: usize = match taken.iter().max().copied() {
        None => 0,
        Some(m) if m == ix_max => {
            return Err(LinkError::IdSpaceExhausted { max_id: m });
        }
        // All taken ids are negative: zero is above every one of them.
        Some(m) if m < zero => 0,
        Some(m) => {
            if !m.is_representable_as_index() {
                // m ≥ 0 but not representable as usize (32-bit targets with
                // i64/u64 ids): from_usize cannot produce an id above m.
                return Err(LinkError::IdSpaceExhausted { max_id: m });
            }
            // m != ix_max and representable → to_usize(m) < usize::MAX.
            m.to_usize() + 1
        }
    };
    let mut out: Vec<Ix> = Vec::with_capacity(count);
    while out.len() < count {
        let cand = Ix::from_usize(k);
        if taken.contains(&cand) || out.contains(&cand) {
            if cand == ix_max {
                // from_usize saturates: every further k yields ix_max,
                // already taken → exhausted.
                return Err(LinkError::IdSpaceExhausted { max_id: ix_max });
            }
        } else {
            out.push(cand);
        }
        match k.checked_add(1) {
            Some(nk) => k = nk,
            None => {
                // k == usize::MAX was the last representable step.
                if out.len() < count {
                    return Err(LinkError::IdSpaceExhausted { max_id: ix_max });
                }
                break;
            }
        }
    }
    Ok(out)
}

/// Domain-specific operations available when the payload is the task [`Node`]
/// (subtree duplication and meld).
impl<C: Constraints, E, Ix: IndexType> Graph<C, Node<Ix>, E, Ix> {
    /// Deep-copies the subtree rooted at `src` and grafts the copy under
    /// `new_parent`; returns the id of the copy's root. The copy gets fresh ids
    /// (max id + 1, ...), keeps names/aliases but not completion state (a copied
    /// task starts incomplete). The graft link is validated like any other
    /// (`validate_new_link`): cycle/diamond errors are returned unchanged.
    /// Fresh ids are allocated in the Ix space, strictly above every id of
    /// `self` (F8, note 119); when no such id exists (maximum id == `Ix::MAX`)
    /// the operation fails with [`LinkError::IdSpaceExhausted`] and `self` is
    /// left unchanged.
    ///
    /// Internal links of the copy keep their **original weights**, read from
    /// `self` (not from an induced subgraph): a link without a weight entry
    /// (incoherent input) is refused with [`LinkError::MissingWeight`]
    /// instead of silently receiving `E::default()`. The only `E::default()`
    /// weight in this operation is the **new graft edge** `new_parent ->
    /// copy(src)`, which has no original weight to preserve.
    /// Ref: Furnas & Zacks, CHI'94 ("enriching and reusing hierarchical
    /// structure" — sharing subtrees between parents).
    pub fn duplicate_subtree(&mut self, src: Ix, new_parent: Ix) -> Result<Ix, LinkError<Ix>>
    where
        E: Clone + Default,
    {
        if self.get(src).is_none() {
            return Err(LinkError::NodeNotFound(src));
        }
        // Member ids: src plus its exact (on-the-fly) descendant set,
        // sorted — the fresh ids are assigned in this order, as before.
        let mut member_ids: Vec<Ix> = vec![src];
        member_ids.extend(self.descendant_ids(src));
        member_ids.sort_unstable();
        member_ids.dedup();
        let member_set: HashSet<Ix> = member_ids.iter().copied().collect();

        // Collect the internal links with their weights from the ORIGINAL
        // graph. Member ids are sorted and children are sorted before any
        // check, so the first reported error is deterministic, with the
        // witness in the original id space. Fail-closed on a weightless
        // link; children outside the member set (only possible on an
        // incoherent graph) are skipped, like the previous induced-subgraph
        // behaviour.
        let mut links: Vec<(Ix, Ix, E)> = Vec::new();
        for &old in &member_ids {
            if !self.nodes.contains_key(&old) {
                continue;
            }
            let mut children: Vec<Ix> = self.children(old).to_vec();
            children.sort_unstable();
            for c in children {
                if !member_set.contains(&c) {
                    continue;
                }
                let Some(w) = self.weights().get(&(old, c)) else {
                    return Err(LinkError::MissingWeight {
                        origin: old,
                        destination: c,
                    });
                };
                links.push((old, c, w.clone()));
            }
        }

        let mut id_map: HashMap<Ix, Ix> = HashMap::with_capacity(member_ids.len());
        // Fresh ids for the copy (F8, vault note 119): allocated in the
        // **Ix space**, strictly above every id of `self`, assigned in the
        // sorted member order (as before) — previously computed via
        // `to_usize` (wraps negative ids, and `max + 1` could overflow) +
        // `from_usize` (saturates), which made fresh ids collide and
        // silently replace existing nodes. Fail-closed:
        // `IdSpaceExhausted` leaves `self` unchanged.
        let taken: HashSet<Ix> = self.nodes.keys().copied().collect();
        let fresh_ids = allocate_fresh_ids(&taken, member_ids.len())?;
        for (i, &old) in member_ids.iter().enumerate() {
            let Some(&new) = fresh_ids.get(i) else {
                // unreachable: allocate_fresh_ids returns exactly count ids
                return Err(LinkError::IdSpaceExhausted { max_id: old });
            };
            id_map.insert(old, new);
        }
        // The copy gets fresh ids, so the graft link cannot create a cycle or a
        // diamond; only check that the parent exists (final link() validates).
        if self.get(new_parent).is_none() {
            return Err(LinkError::NodeNotFound(new_parent));
        }
        // Snapshot the payloads to copy BEFORE the transaction starts
        // (the transaction mutably borrows self): (fresh id, name, alias,
        // created). Completion state is deliberately not copied.
        let mut copies: Vec<(Ix, String, Option<String>, i64)> =
            Vec::with_capacity(member_ids.len());
        for old in &member_ids {
            let Some(n) = self.get(*old) else { continue };
            copies.push((id_map[old], n.name.clone(), n.alias.clone(), n.created));
        }

        // Atomic since the transaction MVP (phase 3): copies and links are
        // applied to a working clone and committed only if every link
        // validates — a mid-operation failure (e.g. the graft link rejected
        // by DateRooted on a date-named copy) leaves `self` unchanged.
        let mut tx = self.transaction();
        for (new_id, name, alias, created) in copies {
            tx.add_node_raw(Node {
                id: new_id,
                name,
                alias,
                created,
                completed: None,
            });
        }
        for (a, b, w) in links {
            // Both endpoints are members by construction: the mapping is
            // total, but stay panic-free on incoherent input.
            let (Some(&ma), Some(&mb)) = (id_map.get(&a), id_map.get(&b)) else {
                return Err(LinkError::NodeNotFound(a));
            };
            tx.link_weighted(ma, mb, w)?;
        }
        // The graft edge is new: it carries E::default() (documented above).
        let Some(&copy_root) = id_map.get(&src) else {
            return Err(LinkError::NodeNotFound(src));
        };
        tx.link(new_parent, copy_root)?;
        tx.commit();
        Ok(copy_root)
    }

    /// Union of `self` with `other`, staying a strict multitree: nodes of
    /// `other` are added (keeping their id, or a fresh id on conflict), then
    /// its links are applied through the usual validation **with their
    /// original weights**. Atomic: on any link error, `self` is left
    /// unchanged and the error is returned.
    ///
    /// A link of `other` without a weight entry (incoherent input, e.g. an
    /// unvalidated import) is refused with [`LinkError::MissingWeight`]
    /// rather than silently receiving `E::default()`; the witness is
    /// reported in `other`'s original id space. Links are collected sorted
    /// before the transaction starts, so the first reported error is
    /// deterministic. Fresh ids on conflict are assigned in **ascending
    /// original-id order** of `other`'s nodes, so the merged graph is
    /// deterministic across processes (D2, MR-5). Fresh ids are allocated in
    /// the Ix space, strictly above every id present in either graph (F8,
    /// note 119); when no such id exists (maximum id == `Ix::MAX`) the
    /// operation fails with [`LinkError::IdSpaceExhausted`] and `self` is
    /// left unchanged.
    /// Ref: Demaine et al., "Confluently Persistent Tries" (meld operation),
    /// here constrained to keep the no-diamond property.
    pub fn meld(&mut self, other: &Graph<C, Node<Ix>, E, Ix>) -> Result<(), LinkError<Ix>>
    where
        C: UniquePath,
        E: Clone,
    {
        // Collect the links of `other` with their weights BEFORE creating
        // the transaction. Edges are sorted first so the first reported
        // error is deterministic, with the witness in the original id
        // space. Fail-closed on incoherent input: a dangling endpoint is
        // NodeNotFound (existing contract), an existing link without a
        // weight entry is MissingWeight.
        let mut edge_list: Vec<(Ix, Ix)> = Vec::new();
        for &id in other.nodes().keys() {
            for &c in other.children(id) {
                edge_list.push((id, c));
            }
        }
        edge_list.sort_unstable();
        let mut links: Vec<(Ix, Ix, E)> = Vec::with_capacity(edge_list.len());
        for (a, b) in edge_list {
            if !other.nodes().contains_key(&b) {
                return Err(LinkError::NodeNotFound(b));
            }
            let Some(w) = other.weights().get(&(a, b)) else {
                return Err(LinkError::MissingWeight {
                    origin: a,
                    destination: b,
                });
            };
            links.push((a, b, w.clone()));
        }

        // Fresh ids on conflict (F8, vault note 119): allocated upfront in
        // the **Ix space**, strictly above every id present in either graph,
        // so they can never collide with a kept id — previously computed via
        // `to_usize` (wraps negative ids) + `from_usize` (saturates), which
        // made fresh ids collide and silently replace existing nodes.
        // Fail-closed: `IdSpaceExhausted` is returned before any mutation.
        let taken: HashSet<Ix> = self
            .nodes()
            .keys()
            .chain(other.nodes().keys())
            .copied()
            .collect();
        // Conflicts = ids of `other` already present in `self`. Detected
        // against `self` (not the evolving transaction): fresh ids are
        // strictly above every id of either graph, so a node of `other`
        // added earlier in the loop can never make a later id conflict.
        let conflicts: Vec<Ix> = other
            .all_ids()
            .iter()
            .copied()
            .filter(|id| self.nodes().contains_key(id))
            .collect();
        let fresh_ids = allocate_fresh_ids(&taken, conflicts.len())?;
        // Full id map upfront: kept ids map to themselves, conflicting ids
        // to their fresh id, assigned in **ascending original-id order**
        // (`all_ids` is sorted) so the merged graph is deterministic across
        // processes (D2, MR-5).
        let mut id_map: HashMap<Ix, Ix> = HashMap::with_capacity(other.nodes().len());
        for &id in other.all_ids().iter() {
            id_map.insert(id, id);
        }
        for (i, &old) in conflicts.iter().enumerate() {
            let Some(&new) = fresh_ids.get(i) else {
                // unreachable: allocate_fresh_ids returns exactly count ids
                return Err(LinkError::IdSpaceExhausted { max_id: old });
            };
            id_map.insert(old, new);
        }

        // Clone-on-write via the transaction MVP (phase 3): identical
        // behaviour to the previous hand-rolled clone — atomic on any link
        // error — now expressed through GraphTransaction.
        let mut tx = self.transaction();
        // Iterate `other`'s nodes in **ascending id order** (`all_ids` is
        // sorted); each node is added under its mapped id with its payload
        // preserved (documented behavior).
        for &id in other.all_ids().iter() {
            let Some(n) = other.nodes().get(&id) else {
                continue; // unreachable: all_ids lists exactly the node keys
            };
            let Some(&new_id) = id_map.get(&id) else {
                continue; // unreachable: id_map covers exactly all_ids
            };
            tx.add_node_raw(Node::<Ix> {
                id: new_id,
                name: n.name.clone(),
                alias: n.alias.clone(),
                created: n.created,
                completed: n.completed,
            });
        }
        for (a, b, w) in links {
            // get(), not indexing: a dangling endpoint id in `other`
            // (incoherent import) must return an error, not panic. The
            // witness stays in `other`'s original id space.
            let Some(&mapped_a) = id_map.get(&a) else {
                return Err(LinkError::NodeNotFound(a));
            };
            let Some(&mapped_b) = id_map.get(&b) else {
                return Err(LinkError::NodeNotFound(b));
            };
            tx.link_weighted(mapped_a, mapped_b, w)?;
        }
        tx.commit();
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod hardening_tests {
    use super::super::*;

    /// Chantier A2 (note 126): adjacency lives in `Graph::adj`, so the fixture
    /// helper returns the payload and its adjacency entry separately.
    fn node(id: i64, children: Vec<i64>) -> (Node, Adj<i64>) {
        (
            Node::new(id, format!("n{id}")),
            Adj {
                parents: Vec::new(),
                children,
            },
        )
    }

    /// Build a graph literal from `(payload, adjacency)` pairs (same-module
    /// test: direct access to the private `nodes`/`adj` fields).
    fn graph_from(parts: Vec<(i64, Node, Adj<i64>)>) -> Graph {
        let mut nodes = HashMap::new();
        let mut adj = HashMap::new();
        for (id, n, a) in parts {
            nodes.insert(id, n);
            adj.insert(id, a);
        }
        Graph {
            nodes,
            adj,
            weights: HashMap::new(),
            desc: HashMap::new(),
            anc: HashMap::new(),
            closure_valid: false,
            _constraints: PhantomData,
        }
    }

    /// Incoherent graph (e.g. hand-crafted or partially corrupted import):
    /// node 1 lists child 2 which does not exist. Algorithms must not panic.
    #[test]
    fn dangling_child_never_panics() {
        let (n1, a1) = node(1, vec![2, 3]);
        let (n3, a3) = node(3, vec![]);
        let g: Graph = graph_from(vec![(1, n1, a1), (3, n3, a3)]);
        assert!(!g.has_back_edge());
        assert!(!g.has_diamond());
        let problems = g.check_invariants();
        assert!(problems.iter().any(|p| p.contains("missing child 2")));
        // traversals are safe too
        let _ = g.topological_order();
        let _ = g.ancestor_ids(3);
        let _ = g.dag_longest_path_length(Some(1), |_, _| 1.0);
    }

    /// Regression (code-scanning alert #3): a cycle in a disconnected
    /// component that has no root must be detected even when another
    /// component has a root — check_invariants must not pass a cyclic graph.
    #[test]
    fn back_edge_in_disconnected_component_is_detected() {
        // Isolated root: no parents, no children.
        let (n1, a1) = node(1, vec![]);
        // Disconnected 2-cycle 2 <-> 3 with consistent parent backlinks:
        // no dangling id, and no root in this component.
        let n2 = Node::new(2, "n2");
        let a2 = Adj {
            parents: vec![3],
            children: vec![3],
        };
        let n3 = Node::new(3, "n3");
        let a3 = Adj {
            parents: vec![2],
            children: vec![2],
        };
        let g: Graph = graph_from(vec![(1, n1, a1), (2, n2, a2), (3, n3, a3)]);
        assert!(g.has_back_edge());
        let problems = g.check_invariants();
        assert!(problems.iter().any(|p| p.contains("cycle")));
    }

    /// Control: a valid multitree has no back edge and passes the audit.
    /// Built by struct literal so the test is independent of the `unchecked`
    /// feature (which skips link validation under `--all-features`).
    #[test]
    fn back_edge_absent_on_valid_multitree() {
        // 1 -> {2, 3}, 2 -> 4 : a valid multitree (no cycle, no diamond).
        let (n1, a1) = node(1, vec![2, 3]);
        let n2 = Node::new(2, "n2");
        let a2 = Adj {
            parents: vec![1],
            children: vec![4],
        };
        let n3 = Node::new(3, "n3");
        let a3 = Adj {
            parents: vec![1],
            children: vec![],
        };
        let n4 = Node::new(4, "n4");
        let a4 = Adj {
            parents: vec![2],
            children: vec![],
        };
        let g: Graph = graph_from(vec![(1, n1, a1), (2, n2, a2), (3, n3, a3), (4, n4, a4)]);
        assert!(!g.has_back_edge());
        assert!(g.check_invariants().is_empty());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod generations_and_dot_tests {
    use super::super::*;
    use crate::constraints::Dag;

    #[test]
    fn topological_generations_diamond() {
        // DAG with diamond: 1 -> {2,3} -> 4
        // Note: Graph<Multitree> would reject the diamond, so we use Graph<Dag>
        let mut g: Graph<Dag> = Graph::new();
        g.add_node(Node::new(1, "root"));
        g.add_node(Node::new(2, "a"));
        g.add_node(Node::new(3, "b"));
        g.add_node(Node::new(4, "leaf"));
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        g.link(3, 4).unwrap();

        let gens = g.topological_generations();
        assert_eq!(gens.len(), 3);
        assert_eq!(gens[0], vec![1]); // root
        assert_eq!(gens[1], vec![2, 3]); // middle layer
        assert_eq!(gens[2], vec![4]); // leaf (depth 2 via either path)
    }

    #[test]
    fn topological_generations_chain() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.add_node(Node::new(2, "n2"));
        g.add_node(Node::new(3, "n3"));
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();

        let gens = g.topological_generations();
        assert_eq!(gens.len(), 3);
        assert_eq!(gens[0], vec![1]);
        assert_eq!(gens[1], vec![2]);
        assert_eq!(gens[2], vec![3]);
    }

    #[test]
    fn topological_generations_empty() {
        let g: Graph = Graph::new();
        let gens = g.topological_generations();
        assert!(gens.is_empty() || (gens.len() == 1 && gens[0].is_empty()));
    }

    #[test]
    fn topological_generations_multiple_roots() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "r1"));
        g.add_node(Node::new(2, "r2"));
        g.add_node(Node::new(3, "child"));
        g.link(1, 3).unwrap();
        g.link(2, 3).unwrap();

        let gens = g.topological_generations();
        assert_eq!(gens.len(), 2);
        assert_eq!(gens[0], vec![1, 2]); // both roots, sorted by id
        assert_eq!(gens[1], vec![3]);
    }

    #[test]
    fn to_dot_basic() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "root"));
        g.add_node(Node::new(2, "child"));
        g.link(1, 2).unwrap();

        let dot = g.to_dot();
        assert!(dot.contains("digraph {"));
        assert!(dot.contains("\"1\" -> \"2\""));
        assert!(dot.contains("rankdir=TB"));
        assert!(dot.ends_with("}\n"));
    }

    #[test]
    fn to_dot_with_weights() {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link_weighted(1, 2, 42).unwrap();

        let dot = g.to_dot();
        assert!(dot.contains("\"1\" -> \"2\""));
        assert!(dot.contains("42"));
    }

    #[test]
    fn to_dot_empty() {
        let g: Graph = Graph::new();
        let dot = g.to_dot();
        assert!(dot.contains("digraph {"));
        assert!(dot.ends_with("}\n"));
    }

    // --- lexicographical_topological_sort ---

    #[test]
    fn lexicographical_topological_sort_by_name() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "zebra"));
        g.add_node(Node::new(2, "apple"));
        g.add_node(Node::new(3, "banana"));
        g.link(1, 3).unwrap();
        g.link(2, 3).unwrap();

        // Both 1 and 2 are roots; "apple" < "zebra" so 2 comes first
        let order = g.lexicographical_topological_sort(|n: &Node| n.name.clone());
        assert_eq!(order, vec![2, 1, 3]);
    }

    #[test]
    fn lexicographical_topological_sort_by_id() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(3, "c"));
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link(1, 3).unwrap();
        g.link(2, 3).unwrap();

        let order = g.lexicographical_topological_sort(|n: &Node| n.id);
        assert_eq!(order, vec![1, 2, 3]);
    }

    #[test]
    fn lexicographical_topological_sort_chain() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.add_node(Node::new(3, "c"));
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();

        let order = g.lexicographical_topological_sort(|n: &Node| n.name.clone());
        assert_eq!(order, vec![1, 2, 3]);
    }

    // --- edge_weight_mut ---

    #[test]
    fn edge_weight_mut_updates_in_place() {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link_weighted(1, 2, 10).unwrap();

        assert_eq!(g.edge_weight(1, 2), Some(&10));

        if let Some(w) = g.edge_weight_mut(1, 2) {
            *w = 42;
        }
        assert_eq!(g.edge_weight(1, 2), Some(&42));
    }

    #[test]
    fn edge_weight_mut_nonexistent_returns_none() {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "a"));
        assert!(g.edge_weight_mut(1, 99).is_none());
    }

    // --- to_graphml ---

    #[test]
    fn to_graphml_basic() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "root"));
        g.add_node(Node::new(2, "child"));
        g.link(1, 2).unwrap();

        let xml = g.to_graphml();
        assert!(xml.contains("<graphml"));
        assert!(xml.contains("<node id=\"1\">"));
        assert!(xml.contains("<node id=\"2\">"));
        assert!(xml.contains("<edge source=\"1\" target=\"2\"/>"));
        assert!(xml.contains("</graphml>"));
    }

    #[test]
    fn to_graphml_empty() {
        let g: Graph = Graph::new();
        let xml = g.to_graphml();
        assert!(xml.contains("<graphml"));
        assert!(xml.contains("</graphml>"));
    }

    // --- to_node_link_json ---

    #[test]
    fn to_node_link_json_basic() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "root"));
        g.add_node(Node::new(2, "child"));
        g.link(1, 2).unwrap();

        let json = g.to_node_link_json();
        assert!(json.contains("\"nodes\":["));
        assert!(json.contains("\"links\":["));
        assert!(json.contains("\"id\":1"));
        assert!(json.contains("\"id\":2"));
        assert!(json.contains("\"source\":1,\"target\":2"));
    }

    #[test]
    fn to_node_link_json_empty() {
        let g: Graph = Graph::new();
        let json = g.to_node_link_json();
        assert!(json.contains("\"nodes\":[]"));
        assert!(json.contains("\"links\":[]"));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod meld_tests {
    use super::super::*;

    /// Regression (code-scanning alert #13): on id conflict, the node of
    /// `other` must be added with a fresh id (documented behavior) and its
    /// payload preserved; non-conflicting nodes keep their id.
    #[test]
    fn meld_conflict_gets_fresh_id_and_keeps_payload() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "self-one"));

        let mut other: Graph = Graph::new();
        other.add_node(Node::new(1, "other-one"));
        other.add_node(Node::new(2, "other-two"));
        other.link(1, 2).unwrap();

        g.meld(&other).unwrap();

        assert_eq!(g.nodes().len(), 3);
        // Conflict on id 1: self's node is untouched…
        assert_eq!(g.nodes()[&1].name, "self-one");
        // …and other's node 1 is added under a fresh id (max id 2 + 1 = 3).
        assert_eq!(g.nodes()[&3].name, "other-one");
        // Non-conflicting node keeps its id.
        assert_eq!(g.nodes()[&2].name, "other-two");
        // The link of `other` is applied through the id mapping: 3 -> 2.
        assert_eq!(g.children(3).to_vec(), vec![2]);
        assert_eq!(g.parents(2).to_vec(), vec![3]);
    }

    /// Regression (alert #13, second vector): a dangling child id in `other`
    /// must return an error, not panic — and `self` stays unchanged (atomic).
    #[test]
    fn meld_dangling_child_errors_without_panic() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "self-one"));

        // Chantier A2: adjacency in `adj`, payload via `Node::new`.
        let mut nodes = HashMap::new();
        nodes.insert(1, Node::new(1, "other-one"));
        let adj = HashMap::from([(
            1,
            Adj {
                parents: vec![],
                children: vec![99],
            },
        )]);
        let other: Graph = Graph {
            nodes,
            adj,
            weights: HashMap::new(),
            desc: HashMap::new(),
            anc: HashMap::new(),
            closure_valid: false,
            _constraints: PhantomData,
        };

        let err = g.meld(&other).unwrap_err();
        assert_eq!(err, LinkError::NodeNotFound(99));
        // Atomic: self is unchanged.
        assert_eq!(g.nodes().len(), 1);
        assert_eq!(g.nodes()[&1].name, "self-one");
    }
}
