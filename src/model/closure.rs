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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod closure_characterization_tests {
    //! Characterization tests for the incremental transitive closure
    //! (`desc` / `anc` / `closure_valid`) — phase 0 of the builder /
    //! global-validation plan (2026-12-21), **inverted by P0 MR 2**
    //! (2026-12-27): the closure starts dormant, is activated only by an
    //! explicit `try_rebuild_closure()` (fail-closed), and `unlink` /
    //! `remove_node` / `compact_ids` / **`add_node` / `get_mut`** mark it
    //! stale **without** rebuilding it (queries then fall back to on-the-fly
    //! BFS reachability). A fresh closure can therefore never stay
    //! authoritative on a desynchronized graph.

    use super::super::*;
    #[cfg(not(feature = "unchecked"))]
    use crate::constraints::Dag;

    /// Chain 1 -> 2 -> ... -> n built through the public API.
    fn chain(n: i64) -> Graph {
        let mut g: Graph = Graph::new();
        for id in 1..=n {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        for id in 1..n {
            g.link(id, id + 1).unwrap();
        }
        g
    }

    #[test]
    fn new_graph_starts_with_dormant_closure() {
        let g: Graph = Graph::new();
        assert!(!g.closure_valid);
        assert!(g.desc.is_empty());
        assert!(g.anc.is_empty());
        let d: Graph = Graph::default();
        assert!(
            !d.closure_valid,
            "Default derives from the same dormant state"
        );
    }

    #[test]
    fn links_alone_do_not_activate_the_incremental_closure() {
        // From `Graph::new()`, `update_closure_on_link` refuses to run while
        // the closure is stale, so link-by-link construction never activates
        // the incremental path: checks keep falling back to BFS.
        let g = chain(4);
        assert!(!g.closure_valid, "closure must stay dormant after links");
        // ... but queries still answer correctly through the BFS fallback.
        assert!(g.reaches(1, 4));
        assert!(!g.reaches(4, 1));
        assert!(g.is_ancestor(1, 3));
    }

    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn explicit_rebuild_activates_the_incremental_path() {
        let mut g = chain(3);
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);
        assert_eq!(g.desc.get(&1).unwrap(), &HashSet::from([2, 3]));

        // P0 MR 2 (inverted): a new node now INVALIDATES the closure...
        g.add_node(Node::new(4, "n4"));
        assert!(
            !g.closure_valid,
            "add_node invalidates the closure (P0 MR 2)"
        );
        // ...so the next link does NOT update it incrementally; queries fall
        // back to BFS and stay correct.
        g.link(3, 4).unwrap();
        assert!(!g.closure_valid);
        assert!(g.reaches(1, 4));
        // An explicit rebuild restores the incremental path...
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);
        assert_eq!(g.desc.get(&1).unwrap(), &HashSet::from([2, 3, 4]));
        assert_eq!(g.anc.get(&4).unwrap(), &HashSet::from([1, 2, 3]));
        // ...and a link on a fresh closure updates it incrementally again.
        g.add_node(Node::new(5, "n5"));
        g.try_rebuild_closure().unwrap();
        g.link(4, 5).unwrap();
        assert!(g.closure_valid);
        assert_eq!(g.desc.get(&1).unwrap(), &HashSet::from([2, 3, 4, 5]));
    }

    #[cfg(feature = "unchecked")]
    #[test]
    fn unchecked_link_marks_closure_stale_even_when_fresh() {
        let mut g = chain(3);
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);
        // P0 MR 2: add_node already invalidated the closure...
        g.add_node(Node::new(4, "n4"));
        assert!(!g.closure_valid);
        g.link(3, 4).unwrap();
        assert!(
            !g.closure_valid,
            "unchecked links always mark the closure stale"
        );
        // BFS fallback still answers correctly.
        assert!(g.reaches(1, 4));
    }

    #[test]
    fn unlink_marks_closure_stale_without_rebuilding() {
        let mut g = chain(3);
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);

        g.unlink(1, 2).unwrap();
        assert!(!g.closure_valid);
        // The maps are NOT rebuilt: they still hold pre-unlink reachability.
        assert!(g.desc.get(&1).unwrap().contains(&3), "stale map kept as-is");
        // Queries fall back to BFS and stay correct.
        assert!(!g.reaches(1, 3));
        assert!(g.reaches(2, 3));
    }

    #[test]
    fn remove_node_marks_closure_stale_without_rebuilding() {
        let mut g = chain(3);
        g.try_rebuild_closure().unwrap();

        g.remove_node(2).unwrap();
        assert!(!g.closure_valid);
        // desc[1] still lists the removed node 2: the maps are stale.
        assert!(g.desc.get(&1).unwrap().contains(&2));
        // BFS fallback: 1 no longer reaches anything.
        assert!(!g.reaches(1, 2));
        assert!(!g.reaches(1, 3));
    }

    #[test]
    fn compact_ids_marks_closure_stale() {
        let mut g: Graph = Graph::new();
        for id in [10, 20, 30] {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(10, 20).unwrap();
        g.link(20, 30).unwrap();
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);

        let map = g.compact_ids();
        assert!(!g.closure_valid);
        assert_eq!(map.get(&10), Some(&0));
        // BFS fallback on the renumbered graph.
        assert!(g.reaches(0, 2));
        assert!(g.is_ancestor(0, 2));
    }

    #[test]
    fn reaches_trusts_the_maps_when_closure_is_marked_fresh() {
        // Trust boundary: closure_valid = true means the maps are
        // authoritative, even when they are wrong (hand-crafted here).
        // P0 MR 2 note: the public API can no longer produce this state —
        // `try_rebuild_closure` validates first and every mutator
        // (`add_node`, `get_mut`, `unlink`, `remove_node`, `compact_ids`)
        // invalidates — so this remains an in-crate defense characterization
        // of `reaches()`'s contract only.
        let mut nodes = HashMap::new();
        nodes.insert(1, Node::new(1, "n1"));
        nodes.insert(2, Node::new(2, "n2"));
        // Real link 1 -> 2 exists in the adjacency (chantier A2: in `adj`)...
        let adj = HashMap::from([
            (
                1,
                Adj {
                    parents: vec![],
                    children: vec![2],
                },
            ),
            (
                2,
                Adj {
                    parents: vec![1],
                    children: vec![],
                },
            ),
        ]);
        let g: Graph = Graph {
            nodes,
            adj,
            weights: HashMap::new(),
            // ...but the closure maps claim the opposite.
            desc: HashMap::from([(1, HashSet::from([99])), (2, HashSet::new())]),
            anc: HashMap::from([(1, HashSet::new()), (2, HashSet::from([99]))]),
            closure_valid: true,
            _constraints: PhantomData,
        };
        assert!(g.reaches(1, 99), "marked-fresh maps are trusted");
        assert!(
            !g.reaches(1, 2),
            "real link ignored: the maps are authoritative"
        );
    }

    #[test]
    fn deserialized_graph_has_dormant_closure_and_bfs_fallback() {
        // Serde v2 (chantier A2, note 126): nodes map (payloads only) +
        // explicit link records with weights. Roundtrip through JSON now
        // works — the old format's tuple-keyed weight map was rejected by
        // serde_json ("key must be a string").
        let g = chain(3);
        let json = serde_json::to_string(&g).unwrap();
        let mut h: Graph = serde_json::from_str(&json).unwrap();

        // The closure fields are not serialized: the flag comes back false
        // (dormant). The maps carry only the empty per-node entries that
        // `add_node` inserts during the validated rebuild — exactly the state
        // of the same graph built through the public API (see the state_eq
        // assertion below): no reachability data is exposed.
        assert!(!h.closure_valid);
        assert_eq!(h.desc.len(), g.desc.len());
        assert!(h.desc.values().all(|s| s.is_empty()));
        assert_eq!(h.anc.len(), g.anc.len());
        assert!(h.anc.values().all(|s| s.is_empty()));
        // Adjacency is rebuilt by the validated path; parents are derived from
        // the children.
        assert_eq!(h.children(1), &[2]);
        assert_eq!(h.parents(2), &[1]);
        assert_eq!(h, g);
        assert!(
            h.state_eq(&g),
            "full-state roundtrip: closure maps and flag included"
        );
        // Queries still answer correctly via the BFS fallback...
        assert!(h.reaches(1, 3));
        assert!(h.is_ancestor(1, 2));
        // ...and the fail-closed rebuild now SUCCEEDS (links carry weights).
        h.try_rebuild_closure().unwrap();
        assert!(h.closure_valid);
        // On a COHERENT graph (public API), the rebuild restores the O(1) path.
        let mut k = chain(3);
        k.try_rebuild_closure().unwrap();
        assert!(k.closure_valid);
        assert_eq!(k.desc.get(&1).unwrap(), &HashSet::from([2, 3]));
        assert!(k.reaches(1, 3));
    }

    #[test]
    fn serde_v2_deserialize_is_fail_closed() {
        // Structural refusals — enforced even under the `unchecked` feature
        // (node existence and payload/id consistency are always checked).
        // Link to an unknown id -> refused.
        let bad = r#"{"nodes":{"1":{"id":1,"name":"n1","alias":null,"created":0,"completed":null}},"links":[{"origin":1,"dest":99,"weight":null}]}"#;
        assert!(serde_json::from_str::<Graph>(bad).is_err());
        // Payload id != map key -> refused.
        let bad = r#"{"nodes":{"1":{"id":2,"name":"n1","alias":null,"created":0,"completed":null}},"links":[]}"#;
        assert!(serde_json::from_str::<Graph>(bad).is_err());
        // Diamond under Dag -> accepted (Dag allows diamonds; under
        // `unchecked` the constraint checks are skipped anyway).
        let ok = r#"{"nodes":{"1":{"id":1,"name":"n1","alias":null,"created":0,"completed":null},"2":{"id":2,"name":"n2","alias":null,"created":0,"completed":null},"3":{"id":3,"name":"n3","alias":null,"created":0,"completed":null},"4":{"id":4,"name":"n4","alias":null,"created":0,"completed":null}},"links":[{"origin":1,"dest":2,"weight":null},{"origin":1,"dest":3,"weight":null},{"origin":2,"dest":4,"weight":null},{"origin":3,"dest":4,"weight":null}]}"#;
        let g: Graph<crate::constraints::Dag> = serde_json::from_str(ok).unwrap();
        assert_eq!(g.parents(4), &[2, 3]);
    }

    /// MAJOR fix 2026-12-31 (maintainer review): the derived `HashMap`
    /// deserialization of `GraphWire.nodes` silently kept the LAST payload
    /// on a duplicate JSON key, so `try_add_node` never saw the duplicate
    /// and the documented "duplicate id refused" contract was violated.
    /// The wire deserializer now refuses any duplicate id immediately
    /// (`ValidationError::DuplicateId`), before reconstruction.
    #[test]
    fn serde_v2_duplicate_node_id_is_refused() {
        let dup = r#"{"nodes":{"1":{"id":1,"name":"first","alias":null,"created":0,"completed":null},"1":{"id":1,"name":"second","alias":null,"created":0,"completed":null}},"links":[]}"#;
        match serde_json::from_str::<Graph>(dup) {
            Err(e) => assert!(
                e.to_string().contains("duplicate node id 1"),
                "unexpected error message: {e}"
            ),
            Ok(g) => panic!(
                "duplicate node id silently accepted ({} node(s) kept)",
                g.all_ids().len()
            ),
        }
    }

    /// Constraint refusals at import — only meaningful without the
    /// `unchecked` feature, which skips `Constraints::check_link`
    /// (cycle/diamond) by design.
    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn serde_v2_deserialize_refuses_constraint_violations() {
        // Cycle under Multitree -> refused.
        let bad = r#"{"nodes":{"1":{"id":1,"name":"n1","alias":null,"created":0,"completed":null},"2":{"id":2,"name":"n2","alias":null,"created":0,"completed":null}},"links":[{"origin":1,"dest":2,"weight":null},{"origin":2,"dest":1,"weight":null}]}"#;
        assert!(serde_json::from_str::<Graph>(bad).is_err());
        // Diamond under Multitree -> refused.
        let bad = r#"{"nodes":{"1":{"id":1,"name":"n1","alias":null,"created":0,"completed":null},"2":{"id":2,"name":"n2","alias":null,"created":0,"completed":null},"3":{"id":3,"name":"n3","alias":null,"created":0,"completed":null},"4":{"id":4,"name":"n4","alias":null,"created":0,"completed":null}},"links":[{"origin":1,"dest":2,"weight":null},{"origin":1,"dest":3,"weight":null},{"origin":2,"dest":4,"weight":null},{"origin":3,"dest":4,"weight":null}]}"#;
        assert!(serde_json::from_str::<Graph>(bad).is_err());
    }

    #[test]
    fn serde_v2_output_is_deterministic_and_link_sorted() {
        // Dag (not Multitree): the fixture 1 -> {2, 3}, 2 -> 3 is a diamond,
        // which Multitree refuses by construction.
        let build = || {
            let mut g: Graph<crate::constraints::Dag> = Graph::new();
            for id in 1..=3 {
                g.add_node(Node::new(id, format!("n{id}")));
            }
            g.link(2, 3).unwrap();
            g.link(1, 3).unwrap();
            g.link(1, 2).unwrap();
            g
        };
        let json = serde_json::to_string(&build()).unwrap();
        // Deterministic output (note 126 #5): two independently built,
        // identical graphs serialize to the exact same string (nodes sorted
        // by id, links sorted by (origin, dest)).
        assert_eq!(json, serde_json::to_string(&build()).unwrap());
        // links sorted by (origin, dest): 1->2, 1->3, 2->3
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let origins: Vec<i64> = v["links"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| (l["origin"].as_i64().unwrap(), l["dest"].as_i64().unwrap()))
            .map(|(o, d)| o * 10 + d)
            .collect();
        assert_eq!(origins, vec![12, 13, 23]);
        // no adjacency keys in the node payloads
        assert!(v["nodes"]["1"].get("children").is_none());
        assert!(v["nodes"]["1"].get("parents").is_none());
    }

    #[test]
    fn add_node_silently_replaces_an_existing_id() {
        let mut g = chain(2); // 1 -> 2
        g.add_node(Node::new(1, "replaced"));

        // The payload is replaced...
        assert_eq!(g.get(1).unwrap().name, "replaced");
        // ...and the adjacency of the old node is lost: 1 no longer lists
        // child 2, while 2 still lists parent 1 (asymmetric, incoherent).
        assert!(!g.has_child(1, 2));
        assert!(g.parents(2).contains(&1));
    }

    #[test]
    fn add_node_invalidates_a_fresh_closure() {
        // P0 MR 2 (inverted characterization): add_node marks the closure
        // stale BEFORE inserting — for a fresh id as for a replacement.
        let mut g = chain(2);
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);
        assert_eq!(g.desc.get(&1).unwrap(), &HashSet::from([2]));

        // Fresh id: invalidated too (conservative, uniform rule).
        g.add_node(Node::new(3, "n3"));
        assert!(!g.closure_valid, "add_node invalidates even for a fresh id");
        // BFS fallback stays correct.
        assert!(g.reaches(1, 2));
        assert!(!g.reaches(1, 3));

        // Replacement: invalidated as well; the stale maps are no longer
        // authoritative (old code kept the flag fresh with desynchronized
        // maps — see the P0 probe in tests/p0_closure_integrity.rs).
        g.try_rebuild_closure().unwrap();
        g.add_node(Node::new(1, "replaced"));
        assert!(!g.closure_valid, "add_node replace invalidates the closure");
        assert!(
            !g.reaches(1, 2),
            "BFS fallback: the replaced node 1 lists no children"
        );
    }

    #[test]
    #[allow(deprecated)] // épingle volontairement la sémantique de get_mut (A3-3)
    fn get_mut_invalidates_the_closure_conservatively() {
        // P0 MR 2 (inverted characterization): get_mut marks the closure
        // stale BEFORE returning &mut N — even for a payload-only mutation.
        let mut g = chain(2); // 1 -> 2
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);

        // Payload-only mutation: invalidated all the same (conservative rule;
        // a dedicated payload API can optimize this in P1).
        g.get_mut(1).unwrap().name = "renamed".to_string();
        assert!(
            !g.closure_valid,
            "payload-only get_mut invalidates (P0 MR 2)"
        );

        // Structural hand-edit through get_mut: creates the cycle 1 <-> 2,
        // bypassing link validation entirely. The closure is stale, so
        // queries fall back to BFS and answer CORRECTLY (old code trusted
        // the stale maps and answered wrongly — the note-105 defect).
        g.try_rebuild_closure().unwrap(); // fresh again on the coherent graph
        assert!(g.closure_valid);
        g.adj_mut_raw(2).unwrap().children.push(1);
        g.adj_mut_raw(1).unwrap().parents.push(2);
        assert!(!g.closure_valid);
        assert!(g.reaches(2, 1), "BFS fallback sees the hand-edited link");
        // Structural audits still detect the incoherence.
        assert!(g.has_back_edge());
        assert!(!g.check_invariants().is_empty());
    }

    #[test]
    fn try_rebuild_closure_is_fail_closed_on_an_incoherent_graph() {
        // P0 MR 2: an invalid graph never gets a fresh closure — the error is
        // returned, the flag stays false and no partial maps are exposed.
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.add_node(Node::new(2, "n2"));
        // Incoherent (P0 MR 1): symmetric link without a weight entry,
        // built through the get_mut bypass.
        g.adj_mut_raw(1).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(1);
        assert!(g.validate_global().is_err());

        let err = g.try_rebuild_closure().unwrap_err();
        assert!(matches!(
            err,
            ValidationError::MissingWeight { from: 1, to: 2 }
        ));
        assert!(!g.closure_valid, "flag stays false on failure");
        assert!(
            g.desc.values().all(|s| s.is_empty()) && g.anc.values().all(|s| s.is_empty()),
            "no reachability data exposed (only the empty per-node entries add_node inserts)"
        );
        // BFS fallback still answers correctly.
        assert!(g.reaches(1, 2));

        // After repairing the graph (real validated link), the rebuild
        // succeeds and restores the incremental path.
        g.adj_mut_raw(1).unwrap().children.retain(|&c| c != 2);
        g.adj_mut_raw(2).unwrap().parents.retain(|&p| p != 1);
        g.link(1, 2).unwrap();
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);
        assert_eq!(g.desc.get(&1).unwrap(), &HashSet::from([2]));
    }

    // ── Moved from tests/p0_closure_integrity.rs (chantier A2, arbitrage #5):
    // the hand-edited adjacency fixtures need the crate-internal raw bypass
    // `adj_mut_raw`. Link-behavior probes are gated on `not(unchecked)`.

    /// Defect (note 105): fresh closure + raw-adjacency bypass adding 2 -> 3
    /// without invalidation → link(3, 1) ACCEPTED the cycle 1->2->3->1 in
    /// Graph<Dag> (the stale maps claimed 1 does not reach 3).
    /// Fixture: nodes 1, 2, 3 with initial link 1 -> 2, fresh closure, then
    /// 2 -> 3 added via the raw bypass, then link(3, 1).
    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn stale_closure_after_raw_edit_no_longer_accepts_a_cycle() {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.try_rebuild_closure().unwrap(); // fresh closure
        // Bypass: add 2 -> 3 through the raw adjacency path — invalidates
        // the closure.
        g.adj_mut_raw(2).unwrap().children.push(3);
        g.adj_mut_raw(3).unwrap().parents.push(2);
        // link(3, 1) closes the cycle 1 -> 2 -> 3 -> 1: REFUSED with the exact
        // variant, and the graph is left unchanged (validation runs first).
        assert_eq!(g.link(3, 1), Err(LinkError::Cycle));
        assert!(
            !g.has_child(3, 1),
            "refused link leaves the graph unchanged"
        );
        // The hand-edited graph is incoherent (asymmetric 2->3), but no cycle
        // was introduced by the refused link.
        assert!(!g.has_back_edge());
    }

    /// Plan MR 2 §1: get_mut invalidates conservatively BEFORE returning
    /// &mut N, even for a payload-only mutation. The flag itself is asserted
    /// in `get_mut_invalidates_the_closure_conservatively`; here the
    /// behavioral consequence.
    #[cfg(not(feature = "unchecked"))]
    #[test]
    #[allow(deprecated)] // épingle volontairement la sémantique de get_mut (A3-3)
    fn get_mut_payload_only_mutation_also_invalidates() {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.try_rebuild_closure().unwrap();
        g.get_mut(1).unwrap().name = "renamed".to_string(); // payload-only
        g.adj_mut_raw(2).unwrap().children.push(3);
        g.adj_mut_raw(3).unwrap().parents.push(2);
        assert_eq!(
            g.link(3, 1),
            Err(LinkError::Cycle),
            "cycle must be refused even after a payload-only get_mut"
        );
    }

    /// A3-3 (arbitrage note 126 #3) : update_payload applique la mutation
    /// payload et préserve la closure incrémentale (contrast with get_mut).
    #[test]
    fn update_payload_applies_and_preserves_the_closure() {
        let mut g: Graph = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_fresh());

        g.update_payload(2, Clone::clone, |n| n.name = "renamed".to_string())
            .expect("nœud 2 présent");
        assert_eq!(g.get(2).unwrap().name, "renamed");
        // Structure inchangée → la closure reste authoritative (contrast
        // get_mut qui la marque stale conservativement).
        assert!(
            g.closure_fresh(),
            "update_payload doit préserver la closure (arbitrage A3 #3)"
        );
        assert!(g.reaches(1, 3), "requête closure toujours O(1)");
    }

    /// A3-3 : update_payload est fail-closed sur id inconnu (never panics).
    #[test]
    fn update_payload_unknown_id_is_refused_fail_closed() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "n1"));
        assert_eq!(
            g.update_payload(99, Clone::clone, |n| n.name = "x".to_string()),
            Err(PayloadUpdateError::NodeNotFound(99))
        );
        assert_eq!(g.get(1).unwrap().name, "n1", "rien n'a changé");
    }

    /// A3-3 : label_hash entre dans le calcul de wl_fingerprint (sans
    /// garantie d'unicité) ; la closure structurelle est préservée.
    #[test]
    fn update_payload_label_change_updates_wl_fingerprint_but_not_closure() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link(1, 2).unwrap();
        g.try_rebuild_closure().unwrap();
        let before = g.wl_fingerprint();
        g.update_payload(1, Clone::clone, |n| n.name = "z".to_string())
            .expect("nœud 1 présent");
        assert_ne!(
            g.wl_fingerprint(),
            before,
            "label_hash entre dans wl_fingerprint (contrat documenté)"
        );
        assert!(g.closure_fresh(), "closure structurelle préservée");
    }

    /// P0 MR 2 exit criterion: on an invalid graph the error is returned and
    /// no fresh (or partial) closure state is exposed. Feature-independent
    /// (validate_global checks weights under `unchecked` too), so the `Dag`
    /// type is fully qualified: the module's `Dag` import is gated
    /// `not(unchecked)`.
    #[test]
    fn try_rebuild_closure_refuses_an_incoherent_graph_fail_closed() {
        let mut g: Graph<crate::constraints::Dag> = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.add_node(Node::new(2, "n2"));
        // Incoherent (P0 MR 1): symmetric link without a weight entry.
        g.adj_mut_raw(1).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(1);
        assert_eq!(
            g.try_rebuild_closure(),
            Err(ValidationError::MissingWeight { from: 1, to: 2 })
        );
        // BFS fallback still answers correctly after the refusal.
        assert!(g.is_ancestor(1, 2));
        // After repairing the graph, the rebuild succeeds (idempotent).
        g.adj_mut_raw(1).unwrap().children.retain(|&c| c != 2);
        g.adj_mut_raw(2).unwrap().parents.retain(|&p| p != 1);
        g.link(1, 2).unwrap();
        g.try_rebuild_closure().unwrap();
        g.try_rebuild_closure().unwrap();
        assert!(g.is_ancestor(1, 2));
    }
}
