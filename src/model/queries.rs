//! Accès et requêtes sur `Graph` : accesseurs (nodes, weights, get, children,
//! parents, adj_entries, adj_mut_raw…), reachability, plus court ancêtre
//! commun (LCA), chemins, antichaînes et couvertures de chaînes (Dilworth),
//! profondeur/hauteur, sous-arbres induits, filter/try_filter, diff_subtrees.
//! Déplacé depuis `model/mod.rs` — chantier A4 lot 3 (note vault 127).
//! Les helpers privés encore appelés par du code restant dans `mod.rs` ou
//! `closure.rs` (reachable, copy_nodes_into, copy_all_nodes_into,
//! copy_ids_into, reapply_edges_fail_closed, edge_is_redundant) y restent :
//! visibles depuis les sous-modules descendants de `model`.

use std::collections::{HashMap, HashSet};

use super::{Adj, Graph, LinkError, NodeData, SubtreeDiff, kuhn_augment};
use crate::constraints::{Constraints, UniquePath};
use crate::index::IndexType;
use crate::traversal::Dir;

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Read-only access to the node map. Do not mutate through this reference
    /// in ways that would bypass link validation (see `link`/`unlink`).
    pub fn nodes(&self) -> &HashMap<Ix, N> {
        &self.nodes
    }

    /// Read-only access to the edge weights, keyed by `(origin, dest)`.
    pub fn weights(&self) -> &HashMap<(Ix, Ix), E> {
        &self.weights
    }

    /// Weight of the `origin -> dest` link, if the link exists.
    #[must_use]
    pub fn edge_weight(&self, origin: Ix, dest: Ix) -> Option<&E> {
        self.weights.get(&(origin, dest))
    }

    /// Mutable access to the weight of the `origin -> dest` link, if it exists.
    /// Allows in-place weight updates without unlink/relink.
    ///
    /// Equivalent to petgraph's `edge_weight_mut`.
    pub fn edge_weight_mut(&mut self, origin: Ix, dest: Ix) -> Option<&mut E> {
        self.weights.get_mut(&(origin, dest))
    }

    /// Get a node by id.
    pub fn get(&self, id: Ix) -> Option<&N> {
        self.nodes.get(&id)
    }

    /// Get a mutable node by id.
    ///
    /// **Deprecated** (P1 chantier A1, note 116 — doc-level deprecation,
    /// transition douce) : low-level **payload-only** bypass. Since chantier
    /// A2 (note 126) the adjacency lives in the graph (field `adj`), so the
    /// returned payload no longer exposes any structural mutator — it can only
    /// edit the payload. Use the validated operations ([`Graph::link`],
    /// [`Graph::unlink`], [`Graph::try_add_node`]) for structure, and the
    /// dedicated payload-mutation API (chantier A3, `update_payload`, which
    /// preserves the closure) for payload-only edits.
    ///
    /// **Deprecated low-level access** (A3-3, arbitrage note 126 #4):
    /// **the incremental closure is still invalidated conservatively before
    /// returning the reference**, even though the mutation is now
    /// payload-only: the flag can no longer be trusted, and queries fall back
    /// to on-the-fly reachability until an explicit
    /// [`Graph::try_rebuild_closure`]. Use [`Graph::update_payload`] for
    /// payload-only edits — it preserves the closure.
    #[deprecated(
        since = "0.18.0",
        note = "use `Graph::update_payload` for payload edits — it preserves the incremental closure; `get_mut` remains available as a low-level bypass that conservatively invalidates the closure"
    )]
    pub fn get_mut(&mut self, id: Ix) -> Option<&mut N> {
        // Conservative invalidation (plan P0 MR 2): the caller may mutate
        // structure through the returned reference, so the closure maps can
        // no longer be authoritative.
        self.closure_valid = false;
        self.nodes.get_mut(&id)
    }

    /// Apply `update` to the payload of node `id`, **preserving the
    /// incremental closure** (chantier A3, arbitrage mainteneur 2026-12-30
    /// note 126 #3 — replaces [`Graph::get_mut`] for payload edits).
    ///
    /// The structure is untouched (post-A2 a payload exposes no structural
    /// mutator anyway), so the reachability closure stays authoritative:
    /// unlike [`Graph::get_mut`], this does **not** set `closure_valid` to
    /// false, and subsequent reachability queries keep their O(1) closure
    /// lookup instead of falling back to on-the-fly BFS.
    ///
    /// Fail-closed on unknown id: returns [`LinkError::NodeNotFound`] and
    /// changes nothing. Never panics.
    ///
    /// Note: if the payload's [`NodeData::label_hash`] changes,
    /// [`Graph::canonical_hash`] changes accordingly (documented contract) —
    /// the *structural* closure is unaffected.
    ///
    /// Note: calling `NodeData::set_id` inside `update` desynchronizes the
    /// storage key from the payload id (`ValidationError::NodeIdMismatch`,
    /// caught by `validate_structure`) — the adjacency is untouched, so the
    /// structural closure remains valid.
    pub fn update_payload(
        &mut self,
        id: Ix,
        update: impl FnOnce(&mut N),
    ) -> Result<(), LinkError<Ix>> {
        let Some(n) = self.nodes.get_mut(&id) else {
            return Err(LinkError::NodeNotFound(id));
        };
        update(n);
        // Structure unchanged → the incremental closure stays authoritative.
        // Deliberately NO `self.closure_valid = false` here (contrast with
        // [`Graph::get_mut`], arbitrage note 126 #3).
        Ok(())
    }

    /// Child ids (outgoing links) of `id`, in insertion order. Read-only;
    /// returns an empty slice for an unknown id (never panics). This is the
    /// chantier A2 (note 126) replacement for `g.get(id).children()`: the
    /// adjacency now lives in the graph, not in the payload.
    #[must_use]
    pub fn children(&self, id: Ix) -> &[Ix] {
        self.adj.get(&id).map_or(&[], |a| a.children.as_slice())
    }

    /// Read-only crate-internal access to the whole adjacency map.
    /// **Low-level** (chantier A3, lot A3-1, arbitrage mainteneur
    /// 2026-12-30 « cache local des slices ») : lets validation code and hot
    /// loops bind/iterate entries directly instead of paying one
    /// `HashMap::get` per id through [`Graph::children`]/[`Graph::parents`].
    /// Dense invariant: keys are exactly the graph's node ids (one entry per
    /// node, maintained by construction — same key set as `nodes`).
    /// Read-only; mutation stays behind `adj_mut_raw` (`#[cfg(test)]`).
    #[must_use]
    pub(crate) fn adj_entries(&self) -> &HashMap<Ix, Adj<Ix>> {
        &self.adj
    }

    /// Parent ids (incoming links) of `id`, in insertion order. Read-only;
    /// returns an empty slice for an unknown id (never panics). See
    /// [`Graph::children`].
    #[must_use]
    pub fn parents(&self, id: Ix) -> &[Ix] {
        self.adj.get(&id).map_or(&[], |a| a.parents.as_slice())
    }

    /// Crate-internal raw mutable access to the adjacency entry of `id`
    /// (**low-level, test/fixture use only** — same role as the `get_mut`
    /// bypass had for adjacency before chantier A2): bypasses link
    /// validation, so it can build an incoherent graph. Returns `None` for
    /// an unknown id.
    ///
    /// **The incremental closure is invalidated conservatively before
    /// returning the reference** (same rule as [`Graph::get_mut`], P0 MR 2):
    /// queries fall back to on-the-fly reachability until an explicit
    /// [`Graph::try_rebuild_closure`]. Only compiled in test builds — the
    /// non-test raw path is [`Graph::apply_link_raw`].
    #[cfg(test)]
    pub(crate) fn adj_mut_raw(&mut self, id: Ix) -> Option<&mut Adj<Ix>> {
        self.closure_valid = false;
        self.adj.get_mut(&id)
    }

    /// Whether `origin -> child` link exists.
    #[must_use]
    pub fn has_child(&self, origin: Ix, dest: Ix) -> bool {
        self.children(origin).contains(&dest)
    }

    /// All node ids, sorted by id ascending.
    #[must_use]
    pub fn all_ids(&self) -> Vec<Ix> {
        let mut ids: Vec<Ix> = self.nodes.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Root node ids (no parents), sorted by id ascending.
    #[must_use]
    pub fn root_ids(&self) -> Vec<Ix> {
        let mut roots: Vec<Ix> = self
            .nodes
            .keys()
            .filter(|&id| self.parents(*id).is_empty())
            .copied()
            .collect();
        roots.sort_unstable();
        roots
    }

    /// Flat list of descendants (excluding the node itself), deduplicated and
    /// sorted by id.
    #[must_use]
    pub fn descendant_ids(&self, id: Ix) -> Vec<Ix> {
        // MR-6a (note 119 G2): inline BFS mutualized into the shared helper
        // (src/traversal.rs); sorted output unchanged. Chantier A2: the
        // helper reads `Graph::adj`.
        let mut out: Vec<Ix> = self.bfs_reachable_set(id, Dir::Out).into_iter().collect();
        out.sort_unstable();
        out
    }

    /// Flat list of ancestors (excluding the node itself), deduplicated and
    /// sorted by id.
    #[must_use]
    pub fn ancestor_ids(&self, id: Ix) -> Vec<Ix> {
        // MR-6a (note 119 G2): inline BFS mutualized into the shared helper
        // (src/traversal.rs); sorted output unchanged. Chantier A2: the
        // helper reads `Graph::adj`.
        let mut out: Vec<Ix> = self.bfs_reachable_set(id, Dir::In).into_iter().collect();
        out.sort_unstable();
        out
    }

    /// Leaf descendants (excluding the node itself), sorted by id.
    #[must_use]
    pub fn leaf_ids(&self, id: Ix) -> Vec<Ix> {
        self.descendant_ids(id)
            .into_iter()
            // same contract as before chantier A2: a dangling descendant id
            // (incoherent graph) is NOT a leaf
            .filter(|&d| self.nodes.contains_key(&d) && self.children(d).is_empty())
            .collect()
    }

    /// Whether `a` is a strict ancestor of `b` (a != b and b is a descendant of a).
    ///
    /// In a multitree the descendants of any node induce a tree, so there is a
    /// unique directed path between any two comparable nodes (no diamond, Kirsh
    /// CHI'94). Dually, the ancestors of any node induce a tree **when the
    /// component has a single root**; with several roots (allowed — a forest
    /// is a multitree) they induce a forest, and two nodes may then have
    /// several incomparable lowest common ancestors — see
    /// [`Graph::lowest_common_ancestors`].
    /// Ref: Kirsh, CHI'94 ("Celebrating Interdependence"); ancestry labeling
    /// schemes: Fraigniaud, arXiv:0909.2733 / arXiv:1407.5011.
    #[must_use]
    pub fn is_ancestor(&self, a: Ix, b: Ix) -> bool {
        a != b && self.reachable(a, b)
    }

    /// Whether `nodes` forms an **antichain**: no two distinct nodes of the
    /// subset are comparable (neither is an ancestor of the other).
    ///
    /// Duplicate ids in the input are ignored. Returns `false` if any id is
    /// not present in the graph (the subset cannot be verified). Empty and
    /// singleton subsets are antichains. O(k²) reachability queries for a
    /// subset of size k. Best-effort on incoherent graphs, no panic.
    ///
    /// Ref: Dilworth's theorem (poset width); networkx `is_antichain`.
    #[must_use]
    pub fn is_antichain(&self, nodes: &[Ix]) -> bool {
        let mut ids: Vec<Ix> = nodes.to_vec();
        ids.sort_unstable();
        ids.dedup();
        if ids.iter().any(|id| !self.nodes.contains_key(id)) {
            return false;
        }
        for (i, &a) in ids.iter().enumerate() {
            for &b in &ids[i + 1..] {
                if self.is_ancestor(a, b) || self.is_ancestor(b, a) {
                    return false;
                }
            }
        }
        true
    }

    /// Core of Dilworth's theorem on the poset induced by reachability:
    /// maximum bipartite matching on the comparability graph (strict
    /// transitive closure), plus König's alternating-reachability sets
    /// used to reconstruct both the maximum antichain and the minimum
    /// chain partition.
    ///
    /// Returns `(ids, match_l, match_r, in_l, in_r)`: `ids` are the node
    /// ids sorted ascending; `match_l[i]` / `match_r[j]` are the matching
    /// partners (positions in `ids`, `None` if unmatched); `in_l` / `in_r`
    /// mark the vertices reachable from unmatched left vertices by
    /// alternating paths (non-matching edges L→R, matching edges R→L).
    ///
    /// Deterministic: vertices and neighbours are processed in ascending
    /// id order, so the matching (and hence the outputs of
    /// [`Graph::max_antichain`] / [`Graph::min_chain_cover`]) is stable
    /// across runs.
    ///
    /// On an incoherent graph (dangling adjacency, e.g. via the
    /// [`Graph::get_mut`] bypass or unvalidated deserialization —
    /// `descendant_ids` includes dangling ids), those dangling ids are
    /// **ignored** rather than causing a panic: the result is the same as
    /// on the coherent subgraph.
    #[allow(clippy::type_complexity)]
    fn dilworth_matching(
        &self,
    ) -> (
        Vec<Ix>,
        Vec<Option<usize>>,
        Vec<Option<usize>>,
        Vec<bool>,
        Vec<bool>,
    ) {
        let mut ids = self.all_ids();
        ids.sort_unstable();
        let n = ids.len();
        let pos: HashMap<Ix, usize> = ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();

        // Comparability relation: comp[i] = positions of the strict
        // descendants of ids[i], ascending (deterministic neighbour order).
        // Dangling descendant ids (incoherent graph) are skipped, as for
        // dangling parents everywhere else: `descendant_ids` includes them,
        // `pos` does not — index with `get`, never `pos[&d]`.
        let mut comp: Vec<Vec<usize>> = Vec::with_capacity(n);
        for &id in &ids {
            let mut d: Vec<usize> = self
                .descendant_ids(id)
                .iter()
                .filter_map(|&d| pos.get(&d).copied())
                .collect();
            d.sort_unstable();
            comp.push(d);
        }

        // Maximum bipartite matching (Kuhn's augmenting paths).
        let mut match_l: Vec<Option<usize>> = vec![None; n];
        let mut match_r: Vec<Option<usize>> = vec![None; n];
        for i in 0..n {
            let mut seen = vec![false; n];
            kuhn_augment(i, &comp, &mut match_l, &mut match_r, &mut seen);
        }

        // König's alternating reachability from unmatched left vertices.
        let mut in_l = vec![false; n];
        let mut in_r = vec![false; n];
        let mut stack: Vec<(bool, usize)> = Vec::new(); // (is_left, position)
        for (i, m) in match_l.iter().enumerate() {
            if m.is_none() {
                in_l[i] = true;
                stack.push((true, i));
            }
        }
        while let Some((is_left, v)) = stack.pop() {
            if is_left {
                for &j in &comp[v] {
                    if match_l[v] != Some(j) && !in_r[j] {
                        in_r[j] = true;
                        stack.push((false, j));
                    }
                }
            } else if let Some(i) = match_r[v]
                && !in_l[i]
            {
                in_l[i] = true;
                stack.push((true, i));
            }
        }
        (ids, match_l, match_r, in_l, in_r)
    }

    /// A **maximum antichain** of the poset induced by the graph's
    /// reachability: the largest set of nodes pairwise incomparable (no
    /// directed path between any two of them).
    ///
    /// Computed via **Dilworth's theorem**: the maximum antichain size
    /// equals `n − m` where `m` is the maximum bipartite matching on the
    /// comparability graph (strict transitive closure); the antichain
    /// itself is reconstructed from König's minimum-cut alternating
    /// reachability. Returns the node ids sorted ascending (deterministic
    /// across runs).
    ///
    /// Dangling adjacency references (incoherent graph — [`Graph::get_mut`]
    /// bypass or unvalidated deserialization) are ignored, never a panic:
    /// the result equals the one on the coherent subgraph.
    ///
    /// Complexity: `O(n·(n+e))` for the transitive closure (one BFS per
    /// node) plus `O(n·m_c)` for the matching, where `m_c` is the number
    /// of comparable pairs — fine for small to medium graphs; the
    /// comparability relation is inherently dense on chain-like graphs.
    ///
    /// Ref: Dilworth (1950), *A decomposition theorem for partially ordered
    /// sets*, Annals of Mathematics 51(1), 161–166; König (1916) for the
    /// bipartite min-cut reconstruction.
    #[must_use]
    pub fn max_antichain(&self) -> Vec<Ix> {
        let (ids, _, _, in_l, in_r) = self.dilworth_matching();
        ids.iter()
            .enumerate()
            .filter(|(i, _)| in_l[*i] && !in_r[*i])
            .map(|(_, &id)| id)
            .collect()
    }

    /// A **minimum chain partition** of the poset induced by the graph's
    /// reachability: a partition of all nodes into the fewest possible
    /// chains (totally ordered subsets), the dual of
    /// [`Graph::max_antichain`] by Dilworth's theorem — both counts are
    /// equal (`n − m`, `m` = maximum bipartite matching on the
    /// comparability graph).
    ///
    /// Each returned chain is a list of node ids ordered by reachability
    /// (each node is a strict ancestor of the next); chains are ordered
    /// by their first element (deterministic across runs).
    ///
    /// Dangling adjacency references (incoherent graph — [`Graph::get_mut`]
    /// bypass or unvalidated deserialization) are ignored, never a panic:
    /// the result equals the one on the coherent subgraph.
    ///
    /// Complexity: same as [`Graph::max_antichain`] (shared computation).
    #[must_use]
    pub fn min_chain_cover(&self) -> Vec<Vec<Ix>> {
        let (ids, match_l, match_r, _, _) = self.dilworth_matching();
        let n = ids.len();
        // Matched edges (i → j) mean "j follows i in a chain": every node
        // has at most one successor (match_l) and one predecessor
        // (match_r), so the matched edges form disjoint chains. Chains
        // start at nodes with no predecessor; reachability order is
        // strictly increasing, so no cycle is possible on a valid DAG.
        let mut visited = vec![false; n];
        let mut chains: Vec<Vec<Ix>> = Vec::new();
        for (start, pred) in match_r.iter().enumerate() {
            if pred.is_some() {
                continue; // has a predecessor: not a chain start
            }
            let mut chain = Vec::new();
            let mut cur = start;
            loop {
                if visited[cur] {
                    break; // safety net; unreachable on a valid DAG
                }
                visited[cur] = true;
                chain.push(ids[cur]);
                match match_l[cur] {
                    Some(next) => cur = next,
                    None => break,
                }
            }
            chains.push(chain);
        }
        chains
    }

    /// All directed paths from `a` to `b` (each path is a list of node ids
    /// starting at `a` and ending at `b`). DFS enumeration, O(V + E).
    ///
    /// In a valid multitree there is at most one such path (uniqueness of the
    /// path between comparable nodes, Kirsh CHI'94), so the result has length
    /// 0 or 1; this function doubles as a path-query validation tool.
    /// Ref: arXiv:2208.04216 (learning multitrees with path queries).
    ///
    /// **Caveat**: on a general DAG (`Graph<Dag>` or an unvalidated import)
    /// the number of paths can be **exponential** in the graph size (stacked
    /// diamonds) — prefer [`Graph::is_ancestor`] when only existence matters.
    #[must_use]
    pub fn paths_between(&self, a: Ix, b: Ix) -> Vec<Vec<Ix>> {
        let mut paths = Vec::new();
        let mut path = vec![a];
        let mut on_path = HashSet::from([a]);
        self.dfs_paths(a, b, &mut path, &mut on_path, &mut paths);
        paths
    }

    /// Number of distinct directed paths from `from` to `to`, counted by
    /// dynamic programming over a topological order: `c[v] = Σ c[u]` over
    /// the parents `u` of `v`, with `c[from] = 1`. Complexity: O((V + E) log V)
    /// including the heap-based Kahn topological sort
    /// ([`Graph::topological_order`]); the DP itself is O(V + E).
    ///
    /// Conventions: `count_paths(a, a) = 1` (the length-0 path, consistent
    /// with [`Graph::paths_between`]); unknown endpoints score 0. Counts
    /// **saturate** at `u64::MAX` rather than panicking (stacked diamonds
    /// can produce astronomically many paths). On incoherent graphs with
    /// cycles the count is ill-defined but terminates (best-effort, no
    /// panic) — prefer this over [`Graph::paths_between`] whenever only the
    /// count matters, since enumeration can be exponential.
    #[must_use]
    pub fn count_paths(&self, from: Ix, to: Ix) -> u64 {
        if !self.nodes.contains_key(&from) || !self.nodes.contains_key(&to) {
            return 0;
        }
        let mut c: HashMap<Ix, u64> = HashMap::new();
        c.insert(from, 1);
        for v in self.topological_order() {
            if v == from {
                continue; // paths start here; do not accumulate into `from`
            }
            let mut total: u64 = 0;
            for &p in self.parents(v) {
                total = total.saturating_add(c.get(&p).copied().unwrap_or(0));
            }
            if total > 0 {
                c.insert(v, total);
            }
        }
        c.get(&to).copied().unwrap_or(0)
    }

    fn dfs_paths(
        &self,
        cur: Ix,
        b: Ix,
        path: &mut Vec<Ix>,
        on_path: &mut HashSet<Ix>,
        paths: &mut Vec<Vec<Ix>>,
    ) {
        if cur == b {
            paths.push(path.clone());
            return;
        }
        for &c in self.children(cur) {
            if on_path.contains(&c) {
                continue; // cycle guard (multitrees are acyclic)
            }
            on_path.insert(c);
            path.push(c);
            self.dfs_paths(c, b, path, on_path, paths);
            path.pop();
            on_path.remove(&c);
        }
    }

    /// Lowest common ancestor of `a` and `b`: the common ancestor closest to
    /// them.
    ///
    /// **Uniqueness requires the common ancestors to be comparable** — e.g. a
    /// single root per connected component: the descendants of any node then
    /// induce a tree (duality, Kirsh CHI'94) and the LCA is unique. With
    /// **several roots** (allowed in a multitree/forest, see
    /// [`crate::constraints::Multitree`]), two nodes can have several
    /// *incomparable* lowest common ancestors even though every pair of
    /// comparable nodes still has a unique path: in `1→3, 1→4, 2→3, 2→4` (a
    /// valid multitree — 1 and 2 have no common ancestor, hence no diamond),
    /// both 1 and 2 are lowest common ancestors of 3 and 4. In that case this
    /// method returns the **smallest-id** LCA (deterministic); use
    /// [`Graph::lowest_common_ancestors`] for the full set.
    ///
    /// Ref: Aho, Hopcroft & Ullman 1973 (LCA problem); Kirsh CHI'94.
    #[must_use]
    pub fn lowest_common_ancestor(&self, a: Ix, b: Ix) -> Option<Ix>
    where
        C: UniquePath,
    {
        if a == b {
            return self.get(a).map(|_| a);
        }
        if self.is_ancestor(a, b) {
            return Some(a);
        }
        if self.is_ancestor(b, a) {
            return Some(b);
        }
        // Delegate to the plural API and take its first element (the LCAs are
        // sorted by id, so this is the smallest-id LCA, as documented).
        //
        // A level-order BFS cannot implement this contract in a forest: the
        // lowest common ancestors of incomparable nodes can sit at **different**
        // BFS depths (e.g. `1→2→4, 3→4, 1→5, 3→5` — the LCAs of (5, 4) are
        // {1, 3}, at depths 2 and 1 from 4), so the first level hit is not
        // necessarily the one holding the smallest-id LCA (regression test:
        // `tests/lca_multi_root.rs`, `singular_lca_smallest_id_across_bfs_depths`).
        // The fast paths above keep the comparable case (unique LCA) cheap;
        // the incomparable case pays the plural API's cost for correctness.
        self.lowest_common_ancestors(a, b).first().copied()
    }

    /// All **lowest** common ancestors of `a` and `b`, sorted by id: the common
    /// ancestors that have no proper descendant which is also a common
    /// ancestor. Available for any constraint set `C`.
    ///
    /// In a strict multitree (`C: UniquePath`) with a **single root per
    /// component** the result has exactly one element and matches
    /// [`Graph::lowest_common_ancestor`]. With **several roots** (forests) or in a
    /// general DAG (criss-cross merges, multiple merge bases), several
    /// incomparable LCAs can exist even though every pair of comparable nodes has
    /// a unique path — this is exactly the strict/general realizability
    /// dichotomy of arXiv:2511.07965 (Lindeberg et al., extending Aho et al.
    /// from trees to DAGs). [`Graph::lowest_common_ancestor`] then returns the
    /// smallest-id element of this vector.
    #[must_use]
    pub fn lowest_common_ancestors(&self, a: Ix, b: Ix) -> Vec<Ix> {
        if a == b {
            return self.get(a).map(|_| vec![a]).unwrap_or_default();
        }
        if self.is_ancestor(a, b) {
            return vec![a];
        }
        if self.is_ancestor(b, a) {
            return vec![b];
        }
        let common = self.common_ancestors(a, b);
        let set: HashSet<Ix> = common.iter().copied().collect();
        let mut out: Vec<Ix> = common
            .into_iter()
            .filter(|&c| !set.iter().any(|&d| d != c && self.is_ancestor(c, d)))
            .collect();
        out.sort_unstable();
        out
    }

    /// Common ancestors of `a` and `b`, sorted by id.
    #[must_use]
    pub fn common_ancestors(&self, a: Ix, b: Ix) -> Vec<Ix> {
        let aa: HashSet<Ix> = self.ancestor_ids(a).into_iter().collect();
        let mut out: Vec<Ix> = self
            .ancestor_ids(b)
            .into_iter()
            .filter(|x| aa.contains(x))
            .collect();
        out.sort_unstable();
        out
    }

    /// Depth of `id`: length of the longest directed path from any root to `id`
    /// (0 for a root). Computed over a topological order (Kahn), O(V + E).
    #[must_use]
    pub fn depth(&self, id: Ix) -> usize {
        if self.get(id).is_none() {
            return 0;
        }
        // MR-6b (note 119 G1): the Kahn longest-path loop is mutualized into
        // `depth_map` (src/traversal.rs), shared with
        // `topological_generations`; lookup unchanged.
        self.depth_map().get(&id).copied().unwrap_or(0)
    }

    /// Height of `id`: length of the longest directed path from `id` down to a
    /// leaf (0 for a leaf). Iterative post-order DFS with memoization,
    /// O(V + E).
    ///
    /// Cycle-safe: on an incoherent graph (e.g. deserialized without
    /// validation) a back edge is skipped instead of being followed, so the
    /// traversal terminates instead of overflowing the stack; the returned
    /// value is then simply not meaningful. Dangling child ids count as
    /// leaves (height 0), as before.
    #[must_use]
    pub fn height(&self, id: Ix) -> usize {
        let mut memo: HashMap<Ix, usize> = HashMap::new();
        // (node, next child index) stack; `on_stack` marks the gray nodes so
        // a back edge can be skipped instead of followed (cycle guard).
        let mut on_stack: HashSet<Ix> = HashSet::from([id]);
        let mut stack: Vec<(Ix, usize)> = vec![(id, 0)];
        while let Some((cur, idx)) = stack.pop() {
            if memo.contains_key(&cur) {
                on_stack.remove(&cur);
                continue;
            }
            let children: Vec<Ix> = self.children(cur).to_vec();
            if idx < children.len() {
                stack.push((cur, idx + 1));
                let c = children[idx];
                if memo.contains_key(&c) || on_stack.contains(&c) {
                    continue; // already computed, or back edge (cycle): skip
                }
                on_stack.insert(c);
                stack.push((c, 0));
            } else {
                let h = if children.is_empty() {
                    0
                } else {
                    1 + children
                        .iter()
                        .map(|c| memo.get(c).copied().unwrap_or(0))
                        .max()
                        .unwrap_or(0)
                };
                memo.insert(cur, h);
                on_stack.remove(&cur);
            }
        }
        memo.get(&id).copied().unwrap_or(0)
    }

    /// Number of nodes in the subtree rooted at `id` (including `id`).
    #[must_use]
    pub fn subtree_size(&self, id: Ix) -> usize {
        self.descendant_ids(id).len() + 1
    }

    /// Induced sub-multitree of the descendants of `root` (including `root`):
    /// nodes and links restricted to that set. Any subset of a multitree is
    /// itself a multitree, so the result is always valid.
    /// Ref: Wikipedia, "Multitree" (reachable subgraph induces a tree).
    #[must_use]
    pub fn induced_subtree(&self, root: Ix) -> Graph<C, N, E, Ix>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut sub: HashSet<Ix> = HashSet::from([root]);
        sub.extend(self.descendant_ids(root));
        self.filter(|n| sub.contains(&n.id()))
    }

    /// Sub-multitree induced by a node predicate: keeps the nodes for which
    /// `pred` holds and the links whose both endpoints are kept (edge weights
    /// are preserved).
    ///
    /// Known limit (P1 debt, plan note 106 MR 1 bounded sweep): this
    /// infallible signature cannot refuse incoherent input. A kept link
    /// without a weight entry receives `E::default()` and a rejected
    /// re-application is ignored, where fail-closed would require a
    /// `Result`. Use [`Graph::validate_global`] on the source graph first
    /// when the input may be incoherent; the fail-closed variant is
    /// [`Graph::try_filter`] (P1 MR 3).
    /// Ref: Furnas & Zacks, CHI'94 (reusing hierarchical structure).
    #[must_use]
    pub fn filter(&self, pred: impl Fn(&N) -> bool) -> Graph<C, N, E, Ix>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut out = Graph::new();
        // MR-6c (note 119 G3): node-copy loop mutualized into
        // `copy_nodes_into` (byte-for-byte identical in the four rebuild
        // functions). The re-link loop below stays inline on purpose:
        // unsorted HashMap order, `let _ =` error ignoring and the
        // `E::default()` fallback on a missing weight entry are the
        // infallible contract — `try_filter` re-links in sorted order and
        // fails closed with `MissingWeight`.
        self.copy_nodes_into(&mut out, pred);
        for &id in self.nodes.keys() {
            if !out.nodes.contains_key(&id) {
                continue;
            }
            for &c in self.children(id) {
                if out.nodes.contains_key(&c) {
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

    /// Fail-closed variant of [`Graph::filter`] (P1 MR 3, plan note 111
    /// item F): same node/link selection, but incoherent input is **refused**
    /// instead of silently defaulted — a kept link without a weight entry
    /// returns [`LinkError::MissingWeight`] and a rejected re-application
    /// propagates its [`LinkError`] (e.g. `Cycle` on an incoherent source),
    /// where [`Graph::filter`] would invent `E::default()` or ignore the
    /// error. Nodes and children are re-applied in sorted order so the
    /// first error witness is deterministic.
    ///
    /// Boundary: this does not replace [`Graph::validate_global`] —
    /// structural checks (dangling references, asymmetry) remain its job;
    /// no new `C: GlobalConstraints` bound is introduced.
    pub fn try_filter(&self, pred: impl Fn(&N) -> bool) -> Result<Graph<C, N, E, Ix>, LinkError<Ix>>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut out = Graph::new();
        // MR-6c (note 119 G3): node-copy loop mutualized into
        // `copy_nodes_into` (see `filter`). The re-link loop below stays
        // inline on purpose: sorted ids/children give a deterministic
        // first-error witness and `?` / `MissingWeight` are the fail-closed
        // contract — `filter` ignores errors and defaults missing weights.
        self.copy_nodes_into(&mut out, pred);
        let mut ids: Vec<Ix> = self.nodes.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            if !out.nodes.contains_key(&id) {
                continue;
            }
            let mut children: Vec<Ix> = self.children(id).to_vec();
            children.sort_unstable();
            for c in children {
                if !out.nodes.contains_key(&c) {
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

    /// Difference between the subtrees rooted at `a` and `b` (by node/edge sets).
    /// Ref: arXiv:2208.04216 (comparing/reconstructing multitrees).
    #[must_use]
    pub fn diff_subtrees(&self, a: Ix, b: Ix) -> SubtreeDiff<Ix>
    where
        N: Clone,
        E: Clone + Default,
    {
        let sa = self.induced_subtree(a);
        let sb = self.induced_subtree(b);
        let na: HashSet<Ix> = sa.nodes.keys().copied().collect();
        let nb: HashSet<Ix> = sb.nodes.keys().copied().collect();
        let ea: HashSet<(Ix, Ix)> = sa
            .nodes
            .keys()
            .flat_map(|&id| {
                sa.children(id)
                    .iter()
                    .map(move |&c| (id, c))
                    .collect::<Vec<_>>()
            })
            .collect();
        let eb: HashSet<(Ix, Ix)> = sb
            .nodes
            .keys()
            .flat_map(|&id| {
                sb.children(id)
                    .iter()
                    .map(move |&c| (id, c))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut only_a: Vec<Ix> = na.difference(&nb).copied().collect();
        let mut only_b: Vec<Ix> = nb.difference(&na).copied().collect();
        only_a.sort_unstable();
        only_b.sort_unstable();
        let mut edges_only_a: Vec<(Ix, Ix)> = ea.difference(&eb).copied().collect();
        let mut edges_only_b: Vec<(Ix, Ix)> = eb.difference(&ea).copied().collect();
        edges_only_a.sort_unstable();
        edges_only_b.sort_unstable();
        SubtreeDiff {
            only_a,
            only_b,
            edges_only_a,
            edges_only_b,
        }
    }
}
