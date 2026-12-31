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

// Gated `not(unchecked)` (pattern maison, ex. modules de tests de
// validation aux alentours) : le domaine de contrat sondé suppose la
// construction **validée** — `random_multitree` est sans diamant par
// construction parce que chaque arête passe par `check_link`, et
// `link(3, 1)` refuse le cycle — or sous la feature `unchecked`,
// `link_weighted` saute justement `check_link` (CI `--all-features` :
// précondition « diamant présent » et fixture (d) en échec, corrigé
// 2026-12-29). La sonde tourne en config défaut et features cochées.
// (Commentaire simple `//` et non `///` : le module porte déjà des docs
// internes `//!`, un doc externe déclencherait clippy::mixed_attributes_style.)
#[cfg(all(test, not(feature = "unchecked")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod lot_diamond_agree_tests {
    //! Anti-dérive (finding 2026-12-29, note vault 125) : épingle l'ACCORD
    //! entre les deux détecteurs de diamants délibérément distincts de
    //! mirt-core — `Graph::link_creates_diamond` (par lien : intersection
    //! `anc(u)∪{u}` × `desc(v)∪{v}`, utilisé par `Multitree::check_link`
    //! pour refuser une arête qui fermerait un diamant) et
    //! `Graph::find_diamond` (global : DFS 3 couleurs ancré sur les
    //! racines, utilisé par `check_global` / `check_invariants`). Une
    //! correction appliquée à l'un sans l'autre (dérive) n'est détectée
    //! nulle part ailleurs : ces tests échouent dans ce cas.
    //!
    //! Domaine de contrat commun : `check_link` (src/constraints.rs) teste
    //! le cycle (`reaches(dest, origin)`) AVANT le diamant — on ne sonde
    //! donc que des ajouts **acycliques** (`!g.reaches(v, u)`) sur des
    //! graphes **sans diamant** (précondition assertée). Sous ces deux
    //! préconditions, les deux détecteurs doivent rendre le même verdict
    //! pour chaque paire candidate `(u, v)` : l'ajout `u -> v` crée un
    //! diamant si et seulement si le détecteur global en trouve un sur le
    //! graphe augmenté.

    use super::*;
    use crate::random::random_multitree;

    /// Ajoute l'arête `u -> v` par bypass interne (même mécanique que les
    /// fixtures existantes : `adj_mut_raw`, l'équivalent chantier A2 de
    /// l'ancien `get_mut` + mutators `add_child`/`add_parent`), sans passer
    /// par la validation de `link`.
    fn bypass_link<Ix: IndexType>(g: &mut Graph<Multitree, Node<Ix>, (), Ix>, u: Ix, v: Ix) {
        g.adj_mut_raw(u).unwrap().children.push(v);
        g.adj_mut_raw(v).unwrap().parents.push(u);
    }

    /// Sonde une paire de graphes : énumère les paires ordonnées candidates
    /// (u != v, pas d'arête déjà présente, ajout **acyclique** — domaine de
    /// contrat de `check_link`, qui check le cycle AVANT le diamant), puis
    /// pour chaque paire (échantillonnée au pas `stride` pour n >= 32) :
    /// `link_creates_diamond(u, v)` doit prédire exactement ce que
    /// `find_diamond()` observe sur le graphe augmenté de l'arête u -> v
    /// (ajoutée par bypass). Retourne le nombre de paires sondées.
    ///
    /// Précondition fail-closed assertée : le graphe doit être **sans
    /// diamant** (sinon la sonde ne prouverait rien).
    fn probe_graph(
        g: &Graph<Multitree, Node<i64>, (), i64>,
        n: usize,
        seed: u64,
        p: f64,
        label: &str,
    ) -> usize {
        assert!(
            g.find_diamond().is_none(),
            "précondition cassée : diamant présent ({label} seed={seed}, n={n}, p={p})"
        );
        let mut pairs: Vec<(i64, i64)> = Vec::new();
        for u in 1..=(n as i64) {
            for v in 1..=(n as i64) {
                if u != v && !g.has_child(u, v) && !g.reaches(v, u) {
                    pairs.push((u, v));
                }
            }
        }
        // n = 32 : échantillonnage déterministe des paires (pas fixe) pour
        // garder le test bien sous 5 s ; n = 8/16 : toutes les paires.
        let stride = if n >= 32 { 8 } else { 1 };
        let mut checked = 0usize;
        for (u, v) in pairs.iter().copied().step_by(stride) {
            let per_link = g.link_creates_diamond(u, v);
            let mut g2 = g.clone();
            bypass_link(&mut g2, u, v);
            let global = g2.find_diamond().is_some();
            assert_eq!(
                per_link, global,
                "désaccord détecteurs ({label} u={u}, v={v}, seed={seed}, n={n}, p={p})"
            );
            checked += 1;
        }
        checked
    }

    /// Borne basse de couverture (arbitrage mainteneur 2026-12-29, Q2) :
    /// 2760 paires sondées à la livraison (compte déterministe : seeds/n/p/
    /// stride fixes). La borne attrape un effondrement SILENCIEUX de
    /// couverture (filtre de paires ou stride rétréci) sans casser sur une
    /// évolution légitime du générateur ou du PRNG — contrairement à un
    /// compte exact pinné.
    const MIN_PAIRES_SONDEES: usize = 2000;

    /// Paramètres de la sonde seedée (partagés par les variantes dormante
    /// et closure fraîche) : 4 seeds x 3 tailles x 2 densités = 24 graphes.
    const SEEDS: [u64; 4] = [42, 7, 123, 2026];
    const NS: [usize; 3] = [8, 16, 32];
    const PS: [f64; 2] = [0.2, 0.5];

    /// Sonde différentielle sur graphes seedés, closure **dormante** (chemin
    /// on-the-fly de `link_creates_diamond`, lignes ~840-851) : le
    /// générateur [`random_multitree`] construit sous contraintes
    /// `Multitree` via `link` — chaque arête passe par `check_link` qui
    /// refuse les diamants — donc le graphe est **sans diamant par
    /// construction** (précondition ré-assertée dans `probe_graph`).
    ///
    /// `add_node` marque la closure stale et rien ne la rebuild pendant la
    /// construction : c'est bien le chemin on-the-fly qui est exercé ici.
    /// La variante closure fraîche est le test suivant.
    #[test]
    fn diamond_detectors_agree_on_seeded_multitrees() {
        let mut checked = 0usize;
        for seed in SEEDS {
            for n in NS {
                for p in PS {
                    let g = random_multitree::<i64>(n, p, seed);
                    checked += probe_graph(&g, n, seed, p, "dormant");
                }
            }
        }
        assert!(
            checked >= MIN_PAIRES_SONDEES,
            "couverture effondrée : {checked} paires sondées (< {MIN_PAIRES_SONDEES})"
        );
    }

    /// Variante **closure fraîche** (arbitrage mainteneur 2026-12-29, Q1) :
    /// mêmes 24 graphes seedés, mais `try_rebuild_closure()` est appelé
    /// avant le sondage — `link_creates_diamond` prend alors son chemin
    /// **closure fraîche** (maps `desc`/`anc` précalculées, lignes ~824-839),
    /// qui est le fast path de production après un rebuild explicite
    /// (check cycle O(1) en moyenne documenté). Cette variante épingle
    /// l'accord de CE chemin avec `find_diamond`, closes la limite
    /// documentée à la livraison de la sonde dormante seule.
    ///
    /// Note : `find_diamond` n'utilise pas la closure (DFS sur les
    /// enfants) et le bypass sur `g2` invalide sa closure sans effet sur
    /// le verdict global — la propriété sondée reste bien définie.
    #[test]
    fn diamond_detectors_agree_on_seeded_multitrees_fresh_closure() {
        let mut checked = 0usize;
        for seed in SEEDS {
            for n in NS {
                for p in PS {
                    let mut g = random_multitree::<i64>(n, p, seed);
                    g.try_rebuild_closure().unwrap();
                    checked += probe_graph(&g, n, seed, p, "fresh");
                }
            }
        }
        assert!(
            checked >= MIN_PAIRES_SONDEES,
            "couverture effondrée (fresh) : {checked} paires sondées (< {MIN_PAIRES_SONDEES})"
        );
    }

    /// Fixtures classiques construites à la main via l'API publique —
    /// attendus vérifiés contre le comportement actuel de
    /// `link_creates_diamond` et `find_diamond` (mêmes verdicts des deux
    /// détecteurs, comme sur la sonde seedée).
    #[test]
    fn diamond_detectors_agree_on_classic_fixtures() {
        // (a) Chaîne 1 -> 2 -> 3, candidat 1 -> 3 : 1 atteint déjà 3 par
        // 1 -> 2 -> 3 ; l'arête directe donnerait deux chemins distincts
        // 1 ⇝ 3 (diamant).
        let mut g: Graph<Multitree, Node, ()> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        assert!(g.link_creates_diamond(1, 3));
        let mut g2 = g.clone();
        bypass_link(&mut g2, 1, 3);
        assert!(g2.find_diamond().is_some());

        // (b) Arbre 1 -> 2, 1 -> 3, candidat 2 -> 3 : deux chemins
        // distincts 1 ⇝ 3 (1 -> 3 direct et 1 -> 2 -> 3).
        let mut g: Graph<Multitree, Node, ()> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        assert!(g.link_creates_diamond(2, 3));
        let mut g2 = g.clone();
        bypass_link(&mut g2, 2, 3);
        assert!(g2.find_diamond().is_some());

        // (c) Deux chaînes disjointes 1 -> 2 et 3 -> 4, candidat 2 -> 3 :
        // le graphe résultant 1 -> 2 -> 3 -> 4 est une simple chaîne, sans
        // diamant — les deux détecteurs doivent rendre false / None.
        let mut g: Graph<Multitree, Node, ()> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(3, 4).unwrap();
        assert!(!g.link_creates_diamond(2, 3));
        let mut g2 = g.clone();
        bypass_link(&mut g2, 2, 3);
        assert!(g2.find_diamond().is_none());

        // (d) Candidat 3 -> 1 sur la chaîne 1 -> 2 -> 3 : EXCLU par la
        // précondition `!reaches(v, u)` — il créerait un cycle
        // (3 -> 1 -> 2 -> 3), pas un diamant. C'est le contrat de
        // `check_link` : cycle d'abord, diamant ensuite.
        let mut g: Graph<Multitree, Node, ()> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        assert!(
            g.reaches(1, 3),
            "3 -> 1 créerait un cycle : hors du domaine de contrat sondé"
        );
        assert!(matches!(g.link(3, 1), Err(LinkError::Cycle)));
    }
}

/// Moved from tests/model.rs and tests/p0_algo_panics.rs (chantier A2,
/// arbitrage #5): incoherent fixtures (dangling child / hand-edited cycle)
/// need the crate-internal raw adjacency bypass `adj_mut_raw`. The tests
/// still call the same public API they originally tested.
#[cfg(all(test, not(feature = "unchecked")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod a2_migrated_fixture_tests {
    use super::*;
    use crate::constraints::Dag;

    fn node(id: NodeId, name: &str) -> Node {
        Node::new(id, name)
    }

    fn graph_with(links: &[(NodeId, NodeId)], names: &[(NodeId, &str)]) -> Graph {
        let mut g = Graph::new();
        for (id, name) in names {
            g.add_node(node(*id, name));
        }
        for &(a, b) in links {
            g.link(a, b).unwrap();
        }
        g
    }

    // Valid multitree: 1->{2,7}, 2->4, 6->3, 3->5, cross link 4->5.
    fn p1_graph() -> Graph {
        graph_with(
            &[(1, 2), (1, 7), (2, 4), (6, 3), (3, 5), (4, 5)],
            &[
                (1, "root"),
                (2, "a"),
                (3, "b"),
                (4, "c"),
                (5, "d"),
                (6, "root2"),
                (7, "e"),
            ],
        )
    }

    fn dag_with(links: &[(NodeId, NodeId)], n: NodeId) -> Graph<Dag> {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=n {
            g.add_node(node(id, &format!("n{id}")));
        }
        for &(a, b) in links {
            g.link(a, b).unwrap();
        }
        g
    }

    #[test]
    fn check_invariants_healthy_and_broken() {
        let g = p1_graph();
        assert!(g.check_invariants().is_empty());
        // break it: add a dangling child manually through the raw adjacency
        // bypass (chantier A2: the payload mutators are gone)
        let mut bad = g.clone();
        bad.adj_mut_raw(1).unwrap().children.push(999);
        assert!(bad.check_invariants().iter().any(|p| p.contains("999")));
    }

    #[test]
    fn max_antichain_ignores_dangling_descendants() {
        // Incoherent graph built through the raw adjacency bypass (same way
        // as hand edits / unvalidated imports): node 1 has a dangling child
        // 99. `descendant_ids` includes dangling ids; Dilworth must not panic
        // and must ignore them — same result as the coherent graph 1 -> 2.
        let mut g = dag_with(&[(1, 2)], 2);
        g.adj_mut_raw(1).unwrap().children.push(99);
        let coherent = dag_with(&[(1, 2)], 2);
        assert_eq!(g.max_antichain(), coherent.max_antichain());
        assert_eq!(g.min_chain_cover(), coherent.min_chain_cover());
        assert_eq!(g.max_antichain(), vec![2]);
        assert_eq!(g.min_chain_cover(), vec![vec![1, 2]]);
    }

    /// Lot 20, constat P3 n°1 — `dilworth_matching` (chemin de `max_antichain`
    /// / `min_chain_cover`) ne doit pas paniquer sur un graphe incohérent
    /// avec descendant **pendant** : `descendant_ids` s'appuie sur
    /// `bfs_reachable_set` dont le contrat inclut les ids dangling dans le
    /// résultat, donc `pos[&d]` paniquait (« no entry found for key ») alors
    /// que `pos` ne contient que les ids réels du graphe. Post-fix : les ids
    /// dangling sont ignorés (`filter_map(pos.get)`), même résultat que le
    /// graphe cohérent 1→2 : antichaîne `[2]`, couverture `[[1, 2]]`.
    #[test]
    fn probe_dilworth_dangling_descendant_never_panics() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link(1, 2).unwrap();
        g.adj_mut_raw(1).unwrap().children.push(99); // enfant pendant
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            (g.max_antichain(), g.min_chain_cover())
        }));
        match result {
            Ok((a, cover)) => {
                assert_eq!(
                    a,
                    vec![2],
                    "PROBE lot20: ids pendants ignorés → antichaîne [2], obtenu {a:?}"
                );
                assert_eq!(
                    cover,
                    vec![vec![1, 2]],
                    "PROBE lot20: ids pendants ignorés → couverture [[1, 2]], obtenue {cover:?}"
                );
            }
            Err(_) => panic!(
                "PROBE lot20: max_antichain/min_chain_cover a paniqué (pos[&d] sur id dangling) au lieu d'ignorer l'id"
            ),
        }
    }

    #[test]
    fn classify_forest_as_multitree() {
        // forest: two disjoint chains (1 -> 2, 3 -> 4 -> 5) + one isolated node
        let links = [(1, 2), (3, 4), (4, 5)];
        let g = dag_with(&links, 6);
        assert_eq!(g.classify_constraints(), ConstraintClass::Multitree);
        // same raw node/link lists through the public raw-input classifier
        assert_eq!(
            crate::classify_raw_structure(&[1, 2, 3, 4, 5, 6], &links),
            ConstraintClass::Multitree
        );
        // a forest containing a diamond still classifies as Dag …
        let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4), (5, 6)], 6);
        assert!(matches!(
            g.classify_constraints(),
            ConstraintClass::Dag { .. }
        ));
        // … and a forest containing a cycle classifies as Cyclic (cycle built
        // by raw adjacency injection, the documented use case for
        // classification)
        let mut g = dag_with(&[(1, 2), (3, 4)], 4);
        g.adj_mut_raw(2).unwrap().children.push(1); // 2 -> 1 closes the cycle 1->2->1
        assert!(matches!(
            g.classify_constraints(),
            ConstraintClass::Cyclic { .. }
        ));
    }

    /// Asserts a cycle witness is real: every consecutive pair (and
    /// last->first) must be an actual link of the graph.
    fn assert_valid_cycle_witness(g: &Graph<Dag>, cycle: &[NodeId]) {
        assert!(!cycle.is_empty());
        for w in cycle.windows(2) {
            assert!(
                g.has_child(w[0], w[1]),
                "witness step {} -> {} must be a real link",
                w[0],
                w[1]
            );
        }
        assert!(
            g.has_child(*cycle.last().unwrap(), cycle[0]),
            "witness must close the loop"
        );
    }

    #[test]
    fn classify_cycle_with_witness() {
        // Incoherent (cyclic) graph built by raw adjacency injection — the
        // documented use case for classification (unvalidated data).
        let mut g = dag_with(&[(1, 2), (2, 3)], 3);
        g.adj_mut_raw(3).unwrap().children.push(1); // 3 -> 1 closes the cycle 1->2->3->1
        match g.classify_constraints() {
            ConstraintClass::Cyclic { cycle } => {
                assert_valid_cycle_witness(&g, &cycle);
                assert_eq!(cycle.len(), 3);
            }
            other => panic!("expected Cyclic, got {other:?}"),
        }
    }

    #[test]
    fn classify_self_loop() {
        let mut g = dag_with(&[], 1);
        g.adj_mut_raw(1).unwrap().children.push(1); // 1 -> 1
        match g.classify_constraints() {
            ConstraintClass::Cyclic { cycle } => {
                assert_eq!(cycle, vec![1]);
            }
            other => panic!("expected Cyclic, got {other:?}"),
        }
    }
}

/// Moved from tests/p0_weight_integrity.rs and tests/transaction.rs
/// (chantier A2, arbitrage #5): the incoherent fixtures (weightless or
/// dangling links) need the crate-internal raw adjacency bypass
/// `adj_mut_raw` — the public API validates every link and always stores a
/// weight. The tests still call the same public API they originally tested.
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod p0_weight_integrity_tests {
    use super::*;
    use crate::constraints::Multitree;

    /// Builds a `Multitree` graph with `i32` weights from (id, name) nodes and
    /// (origin, dest, weight) links.
    fn weighted_graph(
        nodes: &[(i64, &str)],
        links: &[(i64, i64, i32)],
    ) -> Graph<Multitree, Node, i32> {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        for &(id, name) in nodes {
            g.add_node(Node::new(id, name));
        }
        for &(o, d, w) in links {
            g.link_weighted(o, d, w).expect("valid weighted link");
        }
        g
    }

    /// Incoherent graph: one symmetric weightless link `1 -> 2` through the
    /// raw adjacency bypass (the way incoherent graphs arise in practice:
    /// hand edits, unvalidated imports).
    fn weightless_link_graph() -> Graph<Multitree, Node, i32> {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.add_node(Node::new(2, "n2"));
        g.adj_mut_raw(1).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(1);
        g
    }

    #[test]
    fn meld_refuses_a_weightless_link_atomically() {
        // Fail-closed: a weightless link of `other` (incoherent input) is
        // refused with a deterministic witness in `other`'s id space, and the
        // original graph is strictly unchanged.
        let mut a = weighted_graph(&[(1, "root")], &[]);
        let before = a.clone();
        let b = weightless_link_graph();
        let err = a.meld(&b).unwrap_err();
        assert_eq!(
            err,
            LinkError::MissingWeight {
                origin: 1,
                destination: 2,
            }
        );
        assert_eq!(a, before, "meld must be atomic on error");
        // Deterministic witness: same input, same error.
        let mut a2 = weighted_graph(&[(1, "root")], &[]);
        assert_eq!(a2.meld(&b).unwrap_err(), err);
    }

    #[test]
    fn duplicate_subtree_refuses_a_weightless_internal_link_atomically() {
        // Fail-closed: an internal link of the copied subtree without a weight
        // entry is refused; the original graph is strictly unchanged.
        let mut g = weighted_graph(&[(1, "r"), (2, "a"), (3, "b")], &[(1, 2, 10)]);
        // Make the internal link 2 -> 3 weightless through the raw bypass.
        g.add_node(Node::new(3, "b2"));
        g.adj_mut_raw(2).unwrap().children.push(3);
        g.adj_mut_raw(3).unwrap().parents.push(2);
        let before = g.clone();
        let err = g.duplicate_subtree(2, 1).unwrap_err();
        assert_eq!(
            err,
            LinkError::MissingWeight {
                origin: 2,
                destination: 3,
            }
        );
        assert_eq!(g, before, "duplicate_subtree must be atomic on error");
    }

    #[test]
    fn validate_global_rejects_a_link_without_weight() {
        // Defect (note 105): two symmetric payloads carrying 1 -> 2 with no
        // entry in `weights` passed validate_global (only weight -> link was
        // checked, not link -> weight).
        let g = weightless_link_graph();
        assert_eq!(
            g.validate_global(),
            Err(ValidationError::MissingWeight { from: 1, to: 2 })
        );
    }

    #[test]
    fn unlink_on_dangling_adjacency_returns_err_without_panicking() {
        // Defect (note 105): unlink(1, 99) panicked on `.expect("dest in
        // graph")` after a dangling adjacency was created through the bypass.
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.adj_mut_raw(1).unwrap().children.push(99);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| g.unlink(1, 99)));
        match result {
            Ok(Err(LinkError::NodeNotFound(99))) => {} // structured error
            Ok(other) => panic!("expected NodeNotFound(99), got {other:?}"),
            Err(_) => panic!("unlink(1, 99) panicked on a dangling adjacency"),
        }
    }

    // --- Bounded sweep (plan MR 1 §5): neighbouring transformations that
    // --- enumerated the weight table now refuse weightless links fail-closed.

    #[test]
    fn union_refuses_a_weightless_link_of_the_other_graph() {
        // Disjoint id sets (union requires them), weightless link in `other`.
        let a = weighted_graph(&[(10, "a")], &[]);
        let b = weightless_link_graph();
        assert_eq!(
            a.union(&b).unwrap_err(),
            UnionError::InvalidLink(LinkError::MissingWeight {
                origin: 1,
                destination: 2,
            })
        );
    }

    #[test]
    fn intersection_refuses_a_weightless_common_link() {
        let a = weightless_link_graph();
        let b = weightless_link_graph();
        assert_eq!(
            a.intersection(&b).unwrap_err(),
            LinkError::MissingWeight {
                origin: 1,
                destination: 2,
            }
        );
    }

    #[test]
    fn difference_refuses_a_weightless_surviving_link() {
        let a = weightless_link_graph();
        let b: Graph<Multitree, Node, i32> = Graph::new(); // nothing removed
        assert_eq!(
            a.difference(&b).unwrap_err(),
            LinkError::MissingWeight {
                origin: 1,
                destination: 2,
            }
        );
    }

    #[test]
    fn contract_nodes_refuses_a_weightless_incident_link() {
        // keep=1, merge=2; the weightless incident link is 4 -> 2 (a parent
        // of merge different from keep — edges between keep and merge are
        // dropped by semantics and need no weight).
        let mut g = weighted_graph(&[(1, "k"), (2, "m"), (3, "c"), (4, "p")], &[(2, 3, 7)]);
        g.adj_mut_raw(4).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(4);
        let before = g.clone();
        assert_eq!(
            g.contract_nodes(1, 2).unwrap_err(),
            ContractError::InvalidLink(LinkError::MissingWeight {
                origin: 4,
                destination: 2,
            })
        );
        assert_eq!(g, before, "contract_nodes must be atomic on error");
    }

    /// Moved from tests/transaction.rs: `other` with a dangling child
    /// (incoherent import via the raw bypass): meld must error and leave
    /// self unchanged.
    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn meld_remains_atomic_through_the_transaction() {
        let mut g: Graph<Multitree> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        let before = g.nodes().clone();

        let mut other: Graph<Multitree> = Graph::new();
        for id in 10..=11 {
            other.add_node(Node::new(id, format!("n{id}")));
        }
        other.link(10, 11).unwrap();
        other.adj_mut_raw(11).unwrap().children.push(99); // dangling

        assert!(g.meld(&other).is_err());
        assert_eq!(g.nodes(), &before, "meld leaked partial writes");
        assert!(g.get(10).is_none());
    }
}
