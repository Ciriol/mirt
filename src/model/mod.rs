//! In-memory multitree: nodes, directed links, validation and status
//! propagation. Mirrors the `multitree` package of the Go original.

use std::collections::{HashMap, HashSet, VecDeque};
#[cfg(test)]
use std::marker::PhantomData;

#[allow(unused_imports)] // liens intra-doc [`Multitree`] (lib) + usage cfg(test)
use crate::constraints::{Constraints, GlobalConstraints, Multitree, UniquePath};
#[cfg(feature = "dates")]
use crate::date;
use crate::index::IndexType;
#[cfg(test)]
use crate::traversal::Dir;
use crate::validation::ValidationError;

mod algos;
mod canonical;
mod closure;
mod graph;
mod hashing;
mod payload_update;
mod queries;
#[cfg(test)]
mod regression;
mod serde;
mod types;

pub use algos::classify_raw_structure;
#[allow(unused_imports)]
// utilisé par io.rs sous features readers (node-link-json/graphml) ; chemin crate::model::classify_structure préservé
pub(crate) use algos::classify_structure;
pub use canonical::{
    CanonicalError, CanonicalForm, DEFAULT_CANONICAL_WORK_LIMIT, MAX_CANONICAL_NODES,
};
pub(crate) use graph::Adj;
pub use graph::Graph;
pub use payload_update::PayloadUpdateError;
pub use types::{
    ConstraintClass, ContractError, DAY_START_OFFSET_HOURS, LinkError, Node, NodeData, NodeId,
    PayloadNode, Status, SubtreeDiff, TopologicalSortsError, UnionError,
};

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Whether `b` is reachable from `a` by following child links (early-exit BFS).
    ///
    /// MR-6a (note 119 G2): deliberately NOT mutualized into
    /// `bfs_reachable_set` — the early exit avoids allocating a full
    /// reachable set on this hot validation path (`reaches` → link checks).
    fn reachable(&self, a: Ix, b: Ix) -> bool {
        if a == b {
            return true;
        }
        let mut seen = HashSet::from([a]);
        let mut queue = VecDeque::from([a]);
        while let Some(cur) = queue.pop_front() {
            for &c in self.children(cur) {
                if c == b {
                    return true;
                }
                if seen.insert(c) {
                    queue.push_back(c);
                }
            }
        }
        false
    }

    // MR-6c (note 119 G3): mutualized helpers shared by the four
    // sub-graph rebuild functions (`filter`, `try_filter`,
    // `transitive_reduction`, `try_transitive_reduction`). Only the loops
    // that were byte-for-byte identical are mutualized here; the re-link
    // loops stay inline at each call site (a comment there says why):
    // they differ in iteration order (HashMap vs sorted, for a
    // deterministic first-error witness) and in error/weight policy
    // (ignore + `E::default()` fallback vs fail-closed `MissingWeight`).
    //
    // Shared by the four sub-graph rebuilds: `filter`/`try_filter` in
    // `queries.rs` and the transitive-reduction pair in `algos.rs` (via
    // `copy_all_nodes_into`). Private to the parent `model` module, visible
    // to its descendants.

    /// Copies the nodes satisfying `pred` into `out`, with links cleared.
    ///
    /// Byte-for-byte the node-copy loop `filter`/`try_filter` historically
    /// ran inline; the transitive-reduction pair uses
    /// [`Graph::copy_all_nodes_into`] (predicate constantly true).
    fn copy_nodes_into(&self, out: &mut Self, pred: impl Fn(&N) -> bool)
    where
        N: Clone,
    {
        for n in self.nodes.values() {
            if pred(n) {
                // chantier A2: the payload carries no adjacency, and
                // `add_node` creates a fresh empty `adj` entry — the old
                // `clear_links()` call is vacuous now.
                out.add_node(n.clone());
            }
        }
    }

    /// Redundancy check of the transitive-reduction pair: edge
    /// `origin -> child` is redundant iff another child `w` of `origin`
    /// reaches `child` (early-exit BFS reachability, polynomial on any
    /// input — see the `transitive_reduction` rustdoc).
    ///
    /// Byte-for-byte the check both variants historically ran inline. A
    /// missing origin cannot make an edge redundant (callers iterate over
    /// existing nodes); returning false keeps the edge so the fail-closed
    /// variant reports the incoherence instead of panicking here.
    fn edge_is_redundant(&self, origin: Ix, child: Ix) -> bool {
        if !self.nodes.contains_key(&origin) {
            return false;
        };
        self.children(origin)
            .iter()
            .any(|&w| w != child && self.reachable(w, child))
    }

    // MR-6c élargi (note 119 G3): helpers shared by the set-operation
    // rebuilds `union`, `intersection` and `difference`. As in MR-6c
    // strict, only byte-for-byte identical loop bodies are mutualized;
    // the edge-SELECTION loops stay inline at each call site (they encode
    // the set semantics), and `union`'s node-copy loop stays inline (it
    // iterates `other` into a `self.clone()` base — a different shape).

    /// Copies the nodes with the given ids from `self` into `g`: payloads
    /// cloned, links cleared, id re-set from the map key (normalizes an
    /// incoherent key/id mismatch to the key), in the given order.
    ///
    /// Byte-for-byte the node-copy loop shared by `intersection` and
    /// `difference` (ascending id order, `get` + skip on missing id).
    fn copy_ids_into(&self, g: &mut Self, ids: &[Ix])
    where
        N: Clone,
    {
        for &id in ids {
            let Some(n) = self.get(id) else {
                continue; // unreachable: id comes from self's own keys
            };
            let mut n2 = n.clone();
            // chantier A2: no adjacency in the payload to clear — `add_node`
            // inserts a fresh empty `adj` entry, rebuilt by link_weighted below
            n2.set_id(id);
            g.add_node(n2);
        }
    }

    /// Re-applies an edge list onto `g`, fail-closed: the list is sorted
    /// first (deterministic first-error witness), every edge must carry a
    /// weight entry in `weights_source` ([`LinkError::MissingWeight`]
    /// otherwise — never silently dropped or defaulted), then edges are
    /// re-applied through [`Graph::link_weighted`] in ascending order.
    ///
    /// Byte-for-byte the re-application tail shared by `intersection` and
    /// `difference` (weights from `self`); `union` reuses the same helper
    /// with `weights_source = other` and maps the error into
    /// [`UnionError::InvalidLink`] at its call site.
    fn reapply_edges_fail_closed(
        g: &mut Self,
        weights_source: &Self,
        mut edge_list: Vec<(Ix, Ix)>,
    ) -> Result<(), LinkError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        edge_list.sort_unstable();
        let mut links: Vec<(Ix, Ix, E)> = Vec::with_capacity(edge_list.len());
        for (a, b) in edge_list {
            let Some(w) = weights_source.weights().get(&(a, b)) else {
                return Err(LinkError::MissingWeight {
                    origin: a,
                    destination: b,
                });
            };
            links.push((a, b, w.clone()));
        }
        for (a, b, w) in links {
            g.link_weighted(a, b, w)?;
        }
        Ok(())
    }

    /// Audit of the multitree invariants; returns the list of problems found
    /// (empty = healthy). Checks: acyclicity, no diamonds, unique path
    /// between comparable nodes (equivalent to no diamond, Kirsh CHI'94), and
    /// that every link endpoint exists.
    /// Ref: arXiv:1709.05709 (diamond detection in multitrees).
    #[must_use]
    pub fn check_invariants(&self) -> Vec<String>
    where
        C: UniquePath,
    {
        let mut problems = Vec::new();
        // Chantier A3 (lot A3-1, arbitrage 2026-12-30 « cache local des
        // slices ») : itérer `adj` directement — invariant dense (clés ==
        // nœuds, maintenue par construction) — au lieu d'un get HashMap par
        // nœud via children()/parents(). Sémantique préservée : un nœud sans
        // entrée adj (incohérent, impossible par les chemins publics) ne
        // produisait déjà aucun problème (slice vide) ; l'ordre de collecte
        // n'est pas contractuel (Vec<String>, tests en .any() — l'itération
        // HashMap de nodes.keys() ne l'était déjà pas).
        for (id, a) in &self.adj {
            for &c in &a.children {
                if !self.nodes.contains_key(&c) {
                    problems.push(format!("node {id} has missing child {c}"));
                }
            }
            for &p in &a.parents {
                if !self.nodes.contains_key(&p) {
                    problems.push(format!("node {id} has missing parent {p}"));
                }
            }
        }
        if !problems.is_empty() {
            // traversal is unreliable with dangling links; report and stop
            return problems;
        }
        if self.has_back_edge() {
            problems.push("cycle detected (back edge)".to_string());
        }
        if self.has_diamond() {
            problems.push("diamond detected (two directed paths between two nodes)".to_string());
        }
        problems
    }

    /// Validate the whole graph against its constraint set `C`: the
    /// structural checks ([`crate::validation`]: node storage, adjacency
    /// symmetry, weights, acyclicity) then the constraint-specific rules
    /// ([`GlobalConstraints`]: diamond for [`crate::constraints::Multitree`],
    /// domain rule for [`crate::constraints::DateRooted`], nothing for
    /// [`crate::constraints::Dag`]).
    ///
    /// Structured alternative to [`Graph::check_invariants`] (which stays
    /// unchanged): returns the **first** violation as a [`ValidationError`]
    /// with a witness when possible, never panics on incoherent input (e.g.
    /// deserialized without validation), and does **not** touch the
    /// incremental closure (dormant by default, explicit
    /// [`Graph::try_rebuild_closure`] opt-in — the future `GraphBuilder` will
    /// apply the closure policy at `build()` time).
    ///
    /// Complexities: storage and adjacency checks are expected O(V + E); the
    /// weight check is O(E log E) (keys sorted for a deterministic witness);
    /// acyclicity is O(V log V + E) (DFS starts sorted for a deterministic
    /// witness); diamond detection is O(R · (V + E)) worst case with R roots
    /// (one DFS per root).
    pub fn validate_global(&self) -> Result<(), ValidationError<Ix>>
    where
        C: GlobalConstraints,
    {
        crate::validation::validate_structure(self)?;
        C::check_global(self)
    }
}

/// Domain-specific operations available when the payload is the task [`Node`]
/// (completion status, backpropagation and name-based sorting). Subtree
/// duplication and meld live in `algos.rs`.
impl<C: Constraints, E, Ix: IndexType> Graph<C, Node<Ix>, E, Ix> {
    /// status (see source).
    #[must_use]
    pub fn status(&self, id: Ix) -> Status {
        let Some(n) = self.get(id) else {
            return Status::Inactive;
        };
        if n.is_completed() {
            return Status::Completed;
        }
        if self
            .descendant_ids(id)
            .iter()
            .any(|&d| self.get(d).map(|x| x.is_completed()).unwrap_or(false))
        {
            return Status::InProgress;
        }
        Status::Inactive
    }

    /// Propagates completion status upward from `start`'s ancestors, exactly
    /// like the Go `backpropCompletion`: a node with at least one child is
    /// completed iff ALL its children are completed (taking the first
    /// child's completion time); otherwise it is not completed. Returns the
    /// list of (node id, new completed value) updates and applies them to
    /// the in-memory graph.
    pub fn backprop(&mut self, start: Ix) -> Vec<(Ix, Option<i64>)> {
        // Unknown start: nothing to propagate, never panic.
        if self.get(start).is_none() {
            return Vec::new();
        }
        let mut ancestors: HashSet<Ix> = HashSet::from([start]);
        ancestors.extend(self.ancestor_ids(start));

        // Kahn leaves-first over the ancestor subgraph: a node is ready once
        // all its children that are themselves ancestors have been processed.
        // MR-6b (note 119 G1): kept inline — reverse direction, ancestor-
        // subgraph restriction and `done`-set state differ from
        // `indeg_map`/`depth_map`.
        let mut child_count: HashMap<Ix, usize> = HashMap::new();
        for &a in &ancestors {
            // ancestor_ids can return dangling parent ids on an incoherent
            // graph — skip them (no entry), never panic.
            if !self.nodes.contains_key(&a) {
                continue;
            }
            child_count.insert(
                a,
                self.children(a)
                    .iter()
                    .filter(|c| ancestors.contains(c))
                    .count(),
            );
        }
        let mut queue: VecDeque<Ix> = child_count
            .iter()
            .filter(|(_, c)| **c == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut order: Vec<Ix> = Vec::new();
        // `done` guarantees each node is processed at most once: on an
        // incoherent graph a node can be re-queued (saturating decrement
        // below holds the count at 0).
        let mut done: HashSet<Ix> = HashSet::new();
        while let Some(n) = queue.pop_front() {
            if !done.insert(n) {
                continue;
            }
            order.push(n);
            for &p in self.parents(n) {
                if let Some(c) = child_count.get_mut(&p) {
                    // saturating: duplicate parent backlinks on an
                    // incoherent graph must not underflow
                    *c = c.saturating_sub(1);
                    if *c == 0 {
                        queue.push_back(p);
                    }
                }
            }
        }

        let mut updates = Vec::new();
        for n in order {
            let Some(node) = self.nodes.get(&n) else {
                continue;
            };
            let children = self.children(n);
            if children.is_empty() {
                continue; // leaves keep their own completion value
            }
            // get(): a dangling child id counts as not completed
            let all_done = children.iter().all(|c| {
                self.nodes
                    .get(c)
                    .map(|n| n.completed.is_some())
                    .unwrap_or(false)
            });
            if node.completed.is_some() != all_done {
                let new_val = if all_done {
                    // first child's completion time; dangling child -> None
                    children
                        .first()
                        .and_then(|c| self.nodes.get(c))
                        .and_then(|n| n.completed)
                } else {
                    None
                };
                updates.push((n, new_val));
                if let Some(node) = self.nodes.get_mut(&n) {
                    node.completed = new_val;
                }
            }
        }
        updates
    }

    /// Sorts every node's children by natural name order (like the Go CLI's
    /// `SortNodesByName` applied before rendering).
    pub fn sort_children_by_name(&mut self) {
        self.sort_children(crate::sort::SortMode::Name);
    }

    /// Sorts every node's children according to the given sort mode.
    pub fn sort_children(&mut self, mode: crate::sort::SortMode) {
        use crate::sort::SortMode;
        let names: HashMap<Ix, String> = self
            .nodes
            .iter()
            .map(|(k, v)| (*k, v.name.clone()))
            .collect();
        let ranks: HashMap<Ix, u8> = self
            .nodes
            .keys()
            .map(|&id| {
                let r = match self.status(id) {
                    Status::Inactive => 0,
                    Status::InProgress => 1,
                    Status::Completed => 2,
                };
                (id, r)
            })
            .collect();
        // Chantier A2: the children lists live in `self.adj`, not in the payloads.
        for a in self.adj.values_mut() {
            match mode {
                SortMode::Name => a.children.sort_by(|a_id, b| {
                    // get(): a dangling child id sorts as an empty name
                    // rather than panicking in the comparator
                    let na = names.get(a_id).map(String::as_str).unwrap_or("");
                    let nb = names.get(b).map(String::as_str).unwrap_or("");
                    crate::sort::natural_cmp(na, nb)
                }),
                SortMode::Id => a.children.sort_unstable(),
                SortMode::Status => a.children.sort_by_key(|c| {
                    // get(): a dangling child id sorts as rank 0
                    ranks.get(c).copied().unwrap_or(0)
                }),
            }
        }
    }
}

/// Kuhn's augmenting-path step for the maximum bipartite matching on the
/// comparability graph: try to match left vertex `i`, recursively
/// re-assigning already-matched left vertices when possible. `seen`
/// marks right vertices visited during this augmentation round.
/// Deterministic: neighbours are tried in ascending order.
fn kuhn_augment(
    i: usize,
    comp: &[Vec<usize>],
    match_l: &mut [Option<usize>],
    match_r: &mut [Option<usize>],
    seen: &mut [bool],
) -> bool {
    for &j in &comp[i] {
        if seen[j] {
            continue;
        }
        seen[j] = true;
        let augmenting = match match_r[j] {
            None => true,
            Some(i2) => kuhn_augment(i2, comp, match_l, match_r, seen),
        };
        if augmenting {
            match_r[j] = Some(i);
            match_l[i] = Some(j);
            return true;
        }
    }
    false
}

/// Date-node name check, all scales (D1, semantic zoom).
///
/// Recognizes every date scale shape: strict `YYYY-MM-DD`, bare year `YYYY`,
/// ISO week `YYYY-Www`, instants `YYYY-MM-DD[Tt]HH[:MM[:SS[.frac]]]` and deep
/// time `N BP` / `N ka` / `N Ma` (years / kilo-years / mega-years before
/// 1950). GEDCOM-modified names (`ABT 1900`) are **not** recognized: they
/// carry range semantics, not a scale (payloads parse them with
/// `date::scale::Stamp::parse`).
///
/// **Breaking (pre-1.0, maintainer-arbitrated 2026-12-29)**: names like
/// « 2026 » or « 2026-W03 » are now date names — `Node::is_date_node` accepts
/// them, `validate_node_name` reserves them, and `DateRooted` rejects links
/// whose destination bears such a name.
///
/// Deliberately implemented **without** the `time` crate so that the
/// "date format names are reserved" rule (`validate_node_name`) and the
/// `DateRooted` combinator behave identically in every feature
/// configuration. Calendar validation (leap years, ISO week-53 existence via
/// Sakamoto's algorithm) is hand-rolled; parity with the `time`-based
/// `date::parse_date` and `date::scale::Stamp::parse` is verified by dedicated
/// tests when the `dates` feature is enabled.
pub fn is_date_name(name: &str) -> bool {
    is_strict_day_name(name) || is_scaled_date_name(name)
}

/// Strict `YYYY-MM-DD` calendar date check (exact 10-byte shape, month 1-12,
/// day valid for the month, proleptic Gregorian leap years, year 0 included).
fn is_strict_day_name(name: &str) -> bool {
    let b = name.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: &[u8]| r.iter().all(|c| c.is_ascii_digit());
    if !digits(&b[0..4]) || !digits(&b[5..7]) || !digits(&b[8..10]) {
        return false;
    }
    let number = |r: &[u8]| r.iter().fold(0u32, |acc, c| acc * 10 + u32::from(c - b'0'));
    let year = number(&b[0..4]);
    let month = number(&b[5..7]);
    let day = number(&b[8..10]);
    if !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    day <= days_in_month
}

/// Multi-scale date name shapes, mirroring `date::scale::Stamp::parse`
/// (without the `time` crate): deep time, ISO week, instant, bare year.
fn is_scaled_date_name(name: &str) -> bool {
    if is_deep_time_name(name) {
        return true;
    }
    if is_iso_week_name(name) {
        return true;
    }
    let sep = name
        .find(|c: char| c.eq_ignore_ascii_case(&'T'))
        .filter(|&idx| is_strict_day_name(&name[..idx]));
    if let Some(idx) = sep {
        return is_time_of_day_name(&name[idx + 1..]);
    }
    is_bare_year_name(name)
}

/// Bare year: exactly 4 ASCII digits (`2026`).
fn is_bare_year_name(name: &str) -> bool {
    name.len() == 4 && name.bytes().all(|b| b.is_ascii_digit())
}

/// Deep time: digits + optional whitespace + unit `BP` / `ka` / `Ma`
/// (case-insensitive), non-negative integer fitting in `i64`.
fn is_deep_time_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    for suffix in ["ma", "ka", "bp"] {
        if let Some(num) = lower.strip_suffix(suffix) {
            let num = num.trim();
            return !num.is_empty()
                && num.bytes().all(|b| b.is_ascii_digit())
                && num.parse::<i64>().is_ok();
        }
    }
    false
}

/// ISO week: `YYYY-Www` (or `-w`), week 1..=weeks-in-ISO-year (52 or 53,
/// hand-rolled — see [`iso_weeks_in_year`]).
fn is_iso_week_name(name: &str) -> bool {
    let Some((y, w)) = name.split_once("-W").or_else(|| name.split_once("-w")) else {
        return false;
    };
    if y.len() != 4 || !y.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let (Ok(year), Ok(week)) = (y.parse::<i32>(), w.parse::<u8>()) else {
        return false;
    };
    (1..=iso_weeks_in_year(year)).contains(&week)
}

/// Time of day after the `T`/`t` separator, mirroring
/// `date::scale::Stamp::parse`: `HH` (hour), `HH:MM` (minute),
/// `HH:MM:SS` (second), `HH:MM:SS.frac` (sub-second, 1–9 digits).
/// Components are 1–3 digits parsing to `u8`; ranges: hour ≤ 23,
/// minute/second ≤ 59 (leap seconds refused); a fraction requires seconds.
fn is_time_of_day_name(t: &str) -> bool {
    let (hms, frac) = match t.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (t, None),
    };
    let colons = hms.matches(':').count();
    if colons > 2 || (frac.is_some() && colons < 2) {
        return false;
    }
    let mut it = hms.split(':');
    let Some(h) = it.next().and_then(|p| p.parse::<u8>().ok()) else {
        return false;
    };
    let m = match it.next() {
        Some(p) => match p.parse::<u8>() {
            Ok(v) => v,
            Err(_) => return false,
        },
        None => 0,
    };
    let s = match it.next() {
        Some(p) => match p.parse::<u8>() {
            Ok(v) => v,
            Err(_) => return false,
        },
        None => 0,
    };
    if h > 23 || m > 59 || s > 59 {
        return false;
    }
    match frac {
        None => true,
        Some(f) => !f.is_empty() && f.len() <= 9 && f.bytes().all(|b| b.is_ascii_digit()),
    }
}

/// ISO 8601 weeks in year `y` (52 or 53): 53 iff January 1st is a Thursday,
/// or a Wednesday in a leap year (proleptic Gregorian, year 0 included).
fn iso_weeks_in_year(y: i32) -> u8 {
    let jan1 = jan1_iso_weekday(y);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    if jan1 == 4 || (leap && jan1 == 3) {
        53
    } else {
        52
    }
}

/// Weekday of January 1st of year `y` (1 = Monday .. 7 = Sunday), proleptic
/// Gregorian. Sakamoto's algorithm with euclidean division so that year 0
/// (and negative years) are handled correctly.
fn jan1_iso_weekday(y: i32) -> u8 {
    let yy = i64::from(y) - 1; // January counts towards the previous year
    let w = (yy + yy.div_euclid(4) - yy.div_euclid(100) + yy.div_euclid(400) + 1).rem_euclid(7);
    // w: 0 = Sunday .. 6 = Saturday → ISO: 1 = Monday .. 7 = Sunday.
    if w == 0 { 7 } else { w as u8 }
}

/// Validate a date-scale node name (see [`is_date_name`]).
pub fn validate_date_node_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("date name is empty".to_string());
    }
    if !is_date_name(name) {
        return Err(format!("invalid date name: {name}"));
    }
    Ok(())
}

/// Node names: non-empty, at most 100 bytes (as in Go's `len`), not a date.
pub fn validate_node_name(name: &str) -> Result<(), String> {
    if is_date_name(name) {
        return Err("name reserved (date format)".to_string());
    }
    if name.is_empty() {
        return Err("name is empty".to_string());
    }
    if name.len() > 100 {
        return Err("name too long (>100 bytes)".to_string());
    }
    Ok(())
}

/// Validate an alias.
pub fn validate_node_alias(alias: &str) -> Result<(), String> {
    if alias.is_empty() {
        return Err("alias is empty".to_string());
    }
    if alias.len() > 100 {
        return Err("alias too long (>100 bytes)".to_string());
    }
    Ok(())
}

/// Today's date as `YYYY-MM-DD` in local time.
///
/// Only available with the `dates` feature (needs the `time` crate).
///
/// Fail-closed (P1 MR 2, plan note 111): propagates
/// [`date::DateError::LocalOffsetUnavailable`] instead of silently falling
/// back to UTC.
#[cfg(feature = "dates")]
pub fn today() -> Result<String, date::DateError> {
    date::today()
}

/// A tree parsed from indented text lines (for `import`), before insertion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeSpec {
    /// Node name.
    pub name: String,
    /// Child specs.
    pub children: Vec<TreeSpec>,
}

impl TreeSpec {
    /// Create an empty tree spec with the given root name.
    pub fn new(name: impl Into<String>) -> Self {
        TreeSpec {
            name: name.into(),
            children: Vec::new(),
        }
    }

    /// count (see source).
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(|c| c.count()).sum::<usize>()
    }
}
