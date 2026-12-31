//! Closure incrémentale de reachability (maps `desc`/`anc` + drapeau
//! `closure_valid`) : rebuild fail-closed, requêtes O(1) quand fraîche,
//! mise à jour incrémentale à chaque lien. Déplacé depuis `model/mod.rs` —
//! chantier A4 lot 2 (note vault 127).

use std::collections::{HashMap, HashSet};

use super::{Graph, NodeData};
use crate::constraints::{Constraints, GlobalConstraints};
use crate::index::IndexType;
use crate::traversal::Dir;
use crate::validation::ValidationError;

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// True when the incremental closure maps are in sync with `nodes`.
    /// For built-in constraints, freshness also certifies `validate_global`:
    /// every mutator that preserves freshness must preserve that validity.
    pub(crate) fn closure_fresh(&self) -> bool {
        self.closure_valid
    }

    /// Rebuild the full transitive closure (`desc`/`anc`) from scratch,
    /// **fail-closed**: the graph is validated first, and the closure is
    /// marked fresh only after a complete success.
    ///
    /// O(V·(V+E)) plus the validation cost. **Never called automatically**:
    /// `unlink`/`remove_node`/`compact_ids`/`add_node`/`get_mut` only mark
    /// the closure stale, and `Graph::new()` starts dormant — call this
    /// explicitly after those operations, after deserializing a graph (the
    /// closure fields are `#[serde(skip)]`), or whenever the O(1) checks are
    /// wanted; until then, constraint checks fall back to on-the-fly
    /// reachability.
    ///
    /// **Fail-closed contract** (plan P0 MR 2, replaces the old infallible
    /// `rebuild_closure`): on an incoherent or constraint-violating graph,
    /// the error is returned and the closure stays **stale** — no partial or
    /// wrongly-fresh state is ever exposed. The maps are built in local
    /// variables and assigned only after the validation and the construction
    /// both succeed.
    ///
    /// Built-in payload-update validation uses this freshness as a validity
    /// certificate. Any current or future mutator that keeps the closure fresh
    /// must therefore preserve global validity for built-in constraint sets,
    /// or mark the closure stale instead. External constraints still default
    /// to full validation on every payload update.
    ///
    /// # Errors
    /// [`ValidationError`] from [`Graph::validate_global`] (first violation,
    /// deterministic witness). The closure flag is left `false`.
    pub fn try_rebuild_closure(&mut self) -> Result<(), ValidationError<Ix>>
    where
        C: GlobalConstraints,
    {
        // 1. The closure is stale during the whole operation.
        self.closure_valid = false;
        // 2. Validate first: an incoherent graph never gets a fresh closure.
        self.validate_global()?;
        // 3. Build the maps in LOCAL variables...
        let mut desc: HashMap<Ix, HashSet<Ix>> = HashMap::with_capacity(self.nodes.len());
        let mut anc: HashMap<Ix, HashSet<Ix>> = HashMap::with_capacity(self.nodes.len());
        for &id in self.nodes.keys() {
            // forward BFS from id — MR-6a (note 119 G2): shared helper, now
            // reading the adjacency from `Graph::adj` (chantier A2)
            let out = self.bfs_reachable_set(id, Dir::Out);
            desc.insert(id, out);
            anc.insert(id, HashSet::new());
        }
        for (&id, d) in &desc {
            for &y in d {
                if let Some(a) = anc.get_mut(&y) {
                    a.insert(id);
                }
            }
        }
        // 4. ...and assign them only now, marking the closure fresh.
        self.desc = desc;
        self.anc = anc;
        self.closure_valid = true;
        Ok(())
    }

    /// `true` if `a` reaches `b` by a directed path (a != b). Uses the
    /// incremental closure when fresh, on-the-fly reachability otherwise.
    pub(crate) fn reaches(&self, a: Ix, b: Ix) -> bool {
        if a == b {
            return false;
        }
        if self.closure_fresh() {
            self.desc.get(&a).is_some_and(|s| s.contains(&b))
        } else {
            self.reachable(a, b)
        }
    }

    /// `true` if adding the edge `u -> v` would create a diamond (two distinct
    /// directed paths between some pair). Pre-add graph is a multitree, so any
    /// new diamond uses the new edge once: some `a` in `{u} ∪ ancestors(u)`
    /// must already reach some `b` in `{v} ∪ descendants(v)` (then
    /// a⇝u→v⇝b and a⇝b are two paths). Uses the incremental closure when
    /// fresh, on-the-fly sets otherwise.
    pub(crate) fn link_creates_diamond(&self, u: Ix, v: Ix) -> bool {
        // Disjoint-ancestor rule — the same rule as
        // `disjoint_ancestors_diamond` (diamond step of `classify_structure`),
        // specialized to a tentative edge on the pre-add graph: adding
        // u -> v creates a diamond iff some a ∈ {u} ∪ ancestors(u) already
        // reaches some b ∈ {v} ∪ descendants(v) (then a⇝u→v⇝b and a⇝b are
        // two distinct paths). P6 (lot 20, constat 3): the scan is written
        // once; only the descendant-set accessor differs between the fresh
        // incremental closure (hash-set lookup) and the on-the-fly BFS
        // fallback. The boolean result is order-independent (`any`).
        let fresh = self.closure_fresh();
        let empty: HashSet<Ix> = HashSet::new();
        let mut b_set: HashSet<Ix> = if fresh {
            self.desc.get(&v).unwrap_or(&empty).clone()
        } else {
            self.descendant_ids(v).into_iter().collect()
        };
        b_set.insert(v);
        let a_list: Vec<Ix> = if fresh {
            let mut a = self.anc.get(&u).unwrap_or(&empty).clone();
            a.insert(u);
            a.into_iter().collect()
        } else {
            let mut a = self.ancestor_ids(u);
            a.push(u);
            a
        };
        a_list.iter().any(|a| {
            if fresh {
                self.desc
                    .get(a)
                    .unwrap_or(&empty)
                    .iter()
                    .any(|b| b_set.contains(b))
            } else {
                self.descendant_ids(*a).iter().any(|b| b_set.contains(b))
            }
        })
    }

    /// Incremental transitive-closure update for a freshly added edge
    /// `origin -> dest`: every node that reaches `origin` now also reaches
    /// `dest` and everything `dest` reaches (and symmetrically for `anc`).
    #[cfg(not(feature = "unchecked"))]
    pub(super) fn update_closure_on_link(&mut self, origin: Ix, dest: Ix) -> bool {
        if !self.closure_fresh() {
            return false; // stale (e.g. after deserialization): checks fall back
        }
        // S = {dest} ∪ desc[dest]
        let mut s = self.desc.get(&dest).cloned().unwrap_or_default();
        s.insert(dest);
        // A = {origin} ∪ anc[origin]
        let mut a = self.anc.get(&origin).cloned().unwrap_or_default();
        a.insert(origin);
        // for x in A: desc[x] |= S
        let xs: Vec<Ix> = a.iter().copied().collect();
        for x in xs {
            self.desc.entry(x).or_default().extend(s.iter().copied());
        }
        // for y in S: anc[y] |= A
        for y in &s {
            self.anc.entry(*y).or_default().extend(a.iter().copied());
        }
        true
    }
}
