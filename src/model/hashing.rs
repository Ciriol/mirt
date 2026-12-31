//! Empreintes de graphe de `Graph` : `canonical_hash` (raffinement WL
//! bidirectionnel jusqu'au point fixe), `canonical_hash_fast` (2 rounds
//! exactement), `dfs_sequence_hash`, et leurs helpers privés
//! (`bottom_up_labels`, `wl_bidir_colors` — tous leurs appelants sont dans
//! ce module). Les noms `canonical_hash*` sont historiques : il s'agit
//! d'empreintes WL, pas de formes canoniques ni de preuves d'isomorphisme.
//! Les valeurs `u64` ne sont pas des identifiants cryptographiques ou
//! persistants garantis entre toolchains. Déplacé depuis `model/mod.rs` —
//! chantier A4 lot 4 (note vault 127).

use std::collections::{HashMap, HashSet};

use super::{Graph, NodeData};
use crate::constraints::{Constraints, UniquePath};
use crate::index::IndexType;

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// One bottom-up pass of WL-style labelling: each node's label hashes its
    /// (name, alias) and the **sorted** labels of its children. On a rooted
    /// tree this is an AHU-style labeling, O(V + E log E), not a general
    /// canonical-form or isomorphism proof. Since the bidirectional-WL rework
    /// the fingerprints below use `wl_bidir_colors` instead; this helper now
    /// only feeds `dfs_sequence_hash`.
    fn bottom_up_labels(&self) -> HashMap<Ix, u64> {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut label: HashMap<Ix, u64> = HashMap::new();
        // topological_order is parents-first; reversed = children-first (post-order)
        for id in self.topological_order().into_iter().rev() {
            // get(), not indexing: never panic on an incoherent graph
            let Some(n) = self.nodes.get(&id) else {
                continue;
            };
            let mut h = DefaultHasher::new();
            n.label_hash(&mut h);
            // get(), not indexing: dangling child ids are ignored rather
            // than panicking (they are reported by check_invariants)
            let mut child_labels: Vec<u64> = self
                .children(id)
                .iter()
                .filter_map(|c| label.get(c).copied())
                .collect();
            child_labels.sort_unstable();
            child_labels.hash(&mut h);
            label.insert(id, h.finish());
        }
        label
    }

    /// Bidirectional 1-WL colour refinement, shared by
    /// [`Graph::canonical_hash`] and [`Graph::canonical_hash_fast`]: the
    /// initial colour of each node is its `label_hash` (name, alias); each
    /// round sets `next[v] = H(color[v], sorted parent colours, sorted child
    /// colours)`. At most `max_rounds` rounds run, stopping early if the
    /// colouring reaches a fixpoint (defensive break — a fixpoint is stable
    /// under further rounds, so this only saves work).
    ///
    /// Adjacency is read via `Graph::parents`/`Graph::children` (chantier A2:
    /// empty slice for unknown ids, never panics); dangling parent/child ids
    /// are ignored by the `color.get` filter (they are reported by
    /// [`Graph::check_invariants`]).
    fn wl_bidir_colors(&self, max_rounds: usize) -> HashMap<Ix, u64> {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let ids = self.all_ids();
        let mut color: HashMap<Ix, u64> = ids
            .iter()
            .map(|&id| {
                let n = &self.nodes[&id];
                let mut h = DefaultHasher::new();
                n.label_hash(&mut h);
                (id, h.finish())
            })
            .collect();
        for _ in 0..max_rounds.max(1) {
            let mut next: HashMap<Ix, u64> = HashMap::with_capacity(ids.len());
            for &id in &ids {
                // Chantier A2: adjacency via Graph::parents/children (empty
                // slice for unknown ids, never panics); dangling ids are
                // ignored by the color.get filter (reported by
                // check_invariants)
                let mut parent_colors: Vec<u64> = self
                    .parents(id)
                    .iter()
                    .filter_map(|p| color.get(p).copied())
                    .collect();
                parent_colors.sort_unstable();
                let mut child_colors: Vec<u64> = self
                    .children(id)
                    .iter()
                    .filter_map(|c| color.get(c).copied())
                    .collect();
                child_colors.sort_unstable();
                let mut h = DefaultHasher::new();
                color[&id].hash(&mut h);
                parent_colors.hash(&mut h);
                child_colors.hash(&mut h);
                next.insert(id, h.finish());
            }
            if next == color {
                break;
            }
            color = next;
        }
        color
    }

    /// Fast WL fingerprint: **2 rounds of bidirectional WL refinement** —
    /// each round hashes the node's colour with the sorted colours of its
    /// parents *and* its children (see [`Graph::canonical_hash`]) — instead
    /// of iterating WL to its fixpoint (up to `n` rounds). Same invariance as
    /// [`Graph::canonical_hash`] (under id renumbering and neighbour order)
    /// within the same implementation and toolchain, and the same documented
    /// WL-1 limit (the biregular n=8 pair of `tests/hash_wl.rs` still
    /// collides), at O(V + E log E) for the 2 rounds.
    ///
    /// **Contract limit:** this is not a canonical form or an isomorphism
    /// proof: equal fingerprints do not imply isomorphic graphs. It is not a
    /// cryptographic identifier or a persistent identifier guaranteed to be
    /// stable across toolchains or releases. The `u64` uses `DefaultHasher`
    /// and the payload's `NodeData::label_hash`; use a canonical serialization
    /// and an appropriate cryptographic hash for content addressing.
    #[must_use]
    pub fn canonical_hash_fast(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let color = self.wl_bidir_colors(2);
        let mut finals: Vec<u64> = color.values().copied().collect();
        finals.sort_unstable();
        let mut h = DefaultHasher::new();
        finals.hash(&mut h);
        h.finish()
    }

    /// DFS-sequence hash: pre-order traversal from the roots (sorted by label),
    /// emitting one number per visited node = hash(label, child count) — a
    /// straight chain yields a simple monotonic run, a bifurcation is marked by
    /// the child count > 1, leaves by 0. The hash of the full sequence is the
    /// structural fingerprint. Requires a unique path between comparable nodes
    /// (the multitree unfolding is then a finite tree).
    #[must_use]
    pub fn dfs_sequence_hash(&self) -> u64
    where
        C: UniquePath,
    {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let label = self.bottom_up_labels();
        let mut roots = self.root_ids();
        roots.sort_by_key(|r| label.get(r).copied().unwrap_or(0));
        let mut stack: Vec<Ix> = roots.into_iter().rev().collect();
        let mut visited: HashSet<Ix> = HashSet::new();
        let mut seq: Vec<u64> = Vec::new();
        while let Some(id) = stack.pop() {
            if !visited.insert(id) {
                continue; // cross-link: already encoded once via its label
            }
            // never panic on an incoherent graph: an id without a payload
            // contributes nothing beyond its (absent) label
            if !self.nodes.contains_key(&id) {
                continue;
            }
            let mut h = DefaultHasher::new();
            label.get(&id).copied().unwrap_or(0).hash(&mut h);
            self.children(id).len().hash(&mut h);
            seq.push(h.finish());
            let mut kids = self.children(id).to_vec();
            kids.sort_by_key(|c| label.get(c).copied().unwrap_or(0));
            for c in kids.into_iter().rev() {
                stack.push(c);
            }
        }
        let mut h = DefaultHasher::new();
        seq.hash(&mut h);
        h.finish()
    }

    /// WL fingerprint of the multitree (the method name is historical),
    /// invariant under node-id renumbering and neighbour order within the
    /// same implementation and toolchain: **bidirectional 1-WL**
    /// (Weisfeiler & Lehman, 1968) colour refinement — initial colour =
    /// `label_hash(name, alias)` (so the fingerprint compares structure *and*
    /// names), then each round sets
    /// `next[v] = H(color[v], sorted parent colours, sorted child colours)`,
    /// for at most `n` rounds (`n` = node count); the loop stops early only
    /// on a fixpoint (defensive break, generically never taken). The returned
    /// value is `H(sorted final colours)`.
    ///
    /// **Contract limit:** no 1-WL variant is adequate in general — the
    /// biregular pair at n=8 (alternating C8 vs 2×C4, see `tests/hash_wl.rs`)
    /// gets the same fingerprint under every WL-1 refinement, this one
    /// included. Equal fingerprints therefore do not prove isomorphism. This
    /// is not a cryptographic identifier or a persistent identifier
    /// guaranteed to remain stable across toolchains or releases; use a
    /// canonical serialization and an appropriate cryptographic hash for
    /// content addressing.
    #[must_use]
    pub fn canonical_hash(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let color = self.wl_bidir_colors(self.nodes.len());
        let mut final_colors: Vec<u64> = color.values().copied().collect();
        final_colors.sort_unstable();
        let mut h = DefaultHasher::new();
        final_colors.hash(&mut h);
        h.finish()
    }
}
