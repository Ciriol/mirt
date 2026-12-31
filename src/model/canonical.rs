//! Canonical forms for unweighted directed graphs.
//!
//! The implementation uses individualization-refinement. It first refines
//! vertex colors from [`NodeData::label_hash`] and directed neighborhood
//! signatures, then individualizes a vertex of the **smallest** non-singleton
//! color cell until the coloring is discrete, and returns the
//! lexicographically smallest leaf form. For isomorphic inputs, refinement
//! and target-cell choices correspond and every individualization branch is
//! explored (minus the proven pruning below), so equal leaf forms expose an
//! isomorphism of the colored representation.
//!
//! Three reductions keep the search tractable on common inputs. Every
//! decision they make depends only on isomorphism-invariant data (color
//! ranks, cell sizes, component structure), never on vertex ids, so
//! canonicity is preserved:
//!
//! - **Component decomposition**: weakly connected components are canonized
//!   independently and their forms sorted, so forests of independent
//!   subgraphs never branch across components.
//! - **Smallest target cell**: individualizing the smallest non-singleton
//!   cell (ties broken by color rank) minimizes the branching factor at
//!   every search node.
//! - **Transposition pruning**: when the transposition of two vertices of
//!   the target cell preserves the current colors and both adjacency
//!   matrices, individualizing either vertex yields isomorphic subtrees, so
//!   one representative per transposition class is enough. This collapses
//!   highly symmetric inputs such as empty or complete graphs to a single
//!   path.
//!
//! No other pruning heuristic is used: the worst-case search remains
//! exponential. Public entry points therefore use an explicit **work
//! budget** ([`DEFAULT_CANONICAL_WORK_LIMIT`]) that counts every significant
//! unit of work — search states, refinement signature entries, transposition
//! comparisons, form cells — not just states, so the budget coarsely bounds
//! wall-clock work and fails closed with
//! [`CanonicalError::WorkLimitExceeded`], never a silent WL fallback.
//! Inputs larger than [`MAX_CANONICAL_NODES`] are rejected up front with
//! [`CanonicalError::TooManyNodes`] **before** any dense matrix is
//! allocated, so the fail-closed `Result` contract also holds against
//! memory exhaustion.
//!
//! Background: McKay & Piperno, *Practical Graph Isomorphism, II* (2014),
//! <https://doi.org/10.1016/j.jsc.2013.09.003>.
//!
//! This is a complete canonization of the **label-hash-colored directed
//! representation**, not a cryptographic hash and not a stable serialization
//! format. In particular, two different payloads with the same `label_hash`
//! are indistinguishable here. Edge weights are excluded by typing these
//! methods on `Graph<C, N, (), Ix>`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

use super::{Graph, NodeData};
use crate::constraints::Constraints;
use crate::index::IndexType;

/// Default maximum amount of work used by [`Graph::canonical_form`] and
/// [`Graph::canonical_hash`], in work units (see the module documentation:
/// search states, refinement signature entries, transposition comparisons
/// and form cells each cost units). This is a coarse proxy for CPU work, not
/// an exact wall-clock bound.
pub const DEFAULT_CANONICAL_WORK_LIMIT: usize = 100_000_000;

/// Maximum number of nodes accepted by [`Graph::canonical_form`] and
/// [`Graph::canonical_hash`]. Larger inputs are rejected with
/// [`CanonicalError::TooManyNodes`] before any allocation, because the
/// canonicalizer uses dense n×n matrices (two for the input, two for the
/// form: roughly 134 MB peak at this cap with 8-byte `usize` entries).
pub const MAX_CANONICAL_NODES: usize = 2048;

/// An exact canonical form of an unweighted, label-hash-colored directed
/// graph.
///
/// The vertex order is canonical. `labels` contains the [`NodeData::label_hash`]
/// values in that order. `adjacency` and `reverse_adjacency` are row-major
/// matrices in the same order, containing edge multiplicities. For a coherent
/// graph, `reverse_adjacency` is the transpose of `adjacency`. Keeping both
/// matrices preserves asymmetric links between existing nodes; dangling
/// endpoints are ignored, as in the WL fingerprint, and no validation is
/// implied for incoherent graphs built through low-level bypasses.
///
/// When the graph has several weakly connected components, the form is the
/// block-diagonal concatenation of the per-component forms sorted
/// lexicographically — still an exact canonical form of the whole colored
/// representation.
///
/// Equality of two forms is exact for this colored representation and provides
/// an isomorphism witness between the ordered vertices. It does **not** prove
/// equality of original payloads when their `label_hash` values collide. The
/// derived `Hash` implementation is only an in-memory convenience: it is not a
/// persistent or cross-toolchain format.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CanonicalForm {
    /// Label hashes in canonical vertex order.
    labels: Vec<u64>,
    /// Row-major outgoing adjacency multiplicities in canonical vertex order.
    adjacency: Vec<usize>,
    /// Row-major incoming adjacency multiplicities in canonical vertex order.
    reverse_adjacency: Vec<usize>,
}

impl CanonicalForm {
    /// Number of vertices in the form.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.labels.len()
    }

    /// Label hashes in canonical vertex order.
    #[must_use]
    pub fn labels(&self) -> &[u64] {
        &self.labels
    }

    /// Row-major outgoing adjacency multiplicities in canonical vertex order.
    #[must_use]
    pub fn adjacency(&self) -> &[usize] {
        &self.adjacency
    }

    /// Row-major incoming adjacency multiplicities in canonical vertex order.
    #[must_use]
    pub fn reverse_adjacency(&self) -> &[usize] {
        &self.reverse_adjacency
    }
}

/// Error returned when a complete canonical form cannot be produced within
/// the requested resource limits, or when an internal canonicalization
/// invariant is violated.
///
/// Incoherent inputs (dangling endpoints, asymmetric links between existing
/// nodes) are **not** rejected: they are normalized silently, as documented
/// on [`CanonicalForm`]. The variants below cover resource limits and
/// internal invariant violations only.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CanonicalError {
    /// The search exceeded the work budget of `limit` units. No WL fallback
    /// is substituted.
    #[error("canonicalization exceeded the work limit of {limit} units")]
    WorkLimitExceeded {
        /// Maximum amount of work allowed, in work units.
        limit: usize,
    },
    /// The graph has more nodes than [`MAX_CANONICAL_NODES`], or the
    /// adjacency matrix dimensions overflowed `usize`.
    #[error("graph with {nodes} nodes is too large for a canonical form")]
    TooManyNodes {
        /// Number of vertices in the input graph.
        nodes: usize,
    },
    /// An edge multiplicity overflowed `usize`.
    #[error("edge multiplicity overflow while building a canonical form")]
    EdgeMultiplicityOverflow,
    /// Color refinement did not reach a fixed point within its bound.
    #[error("canonical color refinement did not converge")]
    RefinementDidNotConverge,
    /// An internal canonicalization invariant was violated.
    #[error("incoherent canonicalization state")]
    IncoherentGraph,
}

/// Mutable work budget shared by the whole canonization (all components).
///
/// Units are a coarse proxy for CPU work: one search state, one refinement
/// signature entry, one transposition matrix comparison and one form cell
/// each cost one unit (a scanned vertex in a transposition test costs eight,
/// its four entry pairs being compared on both matrices).
struct WorkBudget {
    max: usize,
    used: usize,
}

impl WorkBudget {
    fn charge(&mut self, units: usize) -> Result<(), CanonicalError> {
        self.used = self
            .used
            .checked_add(units)
            .ok_or(CanonicalError::WorkLimitExceeded { limit: self.max })?;
        if self.used > self.max {
            return Err(CanonicalError::WorkLimitExceeded { limit: self.max });
        }
        Ok(())
    }
}

/// Dense directed input used by the canonicalizer, plus sparse adjacency
/// lists for iteration.
struct CanonicalInput {
    labels: Vec<u64>,
    /// Row-major outgoing multiplicities: `outgoing[row * nodes + column]` is
    /// the multiplicity of the edge `row → column`.
    outgoing: Vec<usize>,
    /// Row-major incoming multiplicities: `incoming[row * nodes + column]` is
    /// the multiplicity of the edge `column → row`.
    incoming: Vec<usize>,
    /// Out-neighbors of each vertex as `(column, multiplicity)`, sorted by
    /// column.
    out_adj: Vec<Vec<(usize, usize)>>,
    /// In-neighbors of each vertex as `(row, multiplicity)` (edge
    /// `row → vertex`), sorted by row.
    in_adj: Vec<Vec<(usize, usize)>>,
    nodes: usize,
}

/// Sparse adjacency lists of one direction: per vertex, the sorted list of
/// `(neighbor, multiplicity)` pairs.
type NeighborLists = Vec<Vec<(usize, usize)>>;

/// Build the sparse adjacency lists from the dense matrices.
fn build_adjacency_lists(
    nodes: usize,
    outgoing: &[usize],
    incoming: &[usize],
) -> (NeighborLists, NeighborLists) {
    let mut out_adj = vec![Vec::new(); nodes];
    let mut in_adj = vec![Vec::new(); nodes];
    for row in 0..nodes {
        for column in 0..nodes {
            let out_weight = outgoing[row * nodes + column];
            if out_weight != 0 {
                out_adj[row].push((column, out_weight));
            }
            let in_weight = incoming[row * nodes + column];
            if in_weight != 0 {
                in_adj[row].push((column, in_weight));
            }
        }
    }
    (out_adj, in_adj)
}

impl CanonicalInput {
    fn from_graph<C: Constraints, N: NodeData<Ix>, Ix: IndexType>(
        graph: &Graph<C, N, (), Ix>,
    ) -> Result<Self, CanonicalError> {
        let ids = graph.all_ids();
        let nodes = ids.len();
        // Reject before any dense allocation: the fail-closed contract must
        // hold against memory exhaustion, not only against usize overflow.
        if nodes > MAX_CANONICAL_NODES {
            return Err(CanonicalError::TooManyNodes { nodes });
        }
        let matrix_len = nodes
            .checked_mul(nodes)
            .ok_or(CanonicalError::TooManyNodes { nodes })?;
        let indices: HashMap<Ix, usize> = ids
            .iter()
            .enumerate()
            .map(|(index, &id)| (id, index))
            .collect();
        let mut labels = Vec::with_capacity(nodes);
        for &id in &ids {
            let node = graph.get(id).ok_or(CanonicalError::IncoherentGraph)?;
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            node.label_hash(&mut hasher);
            labels.push(hasher.finish());
        }

        let mut outgoing = vec![0usize; matrix_len];
        let mut incoming = vec![0usize; matrix_len];
        for (row, &origin) in ids.iter().enumerate() {
            for &destination in graph.children(origin) {
                if let Some(&column) = indices.get(&destination) {
                    let index = row * nodes + column;
                    outgoing[index] = outgoing[index]
                        .checked_add(1)
                        .ok_or(CanonicalError::EdgeMultiplicityOverflow)?;
                }
            }
            for &parent in graph.parents(origin) {
                if let Some(&column) = indices.get(&parent) {
                    let index = row * nodes + column;
                    incoming[index] = incoming[index]
                        .checked_add(1)
                        .ok_or(CanonicalError::EdgeMultiplicityOverflow)?;
                }
            }
        }
        let (out_adj, in_adj) = build_adjacency_lists(nodes, &outgoing, &incoming);
        Ok(Self {
            labels,
            outgoing,
            incoming,
            out_adj,
            in_adj,
            nodes,
        })
    }

    #[inline]
    fn index(&self, row: usize, column: usize) -> usize {
        row * self.nodes + column
    }

    /// Weakly connected components over existing nodes (dangling endpoints
    /// are ignored, as everywhere else in this module). Singletons are
    /// returned as one-vertex components.
    fn components(&self) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.nodes];
        let mut components = Vec::new();
        for start in 0..self.nodes {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut stack = vec![start];
            let mut component = Vec::new();
            while let Some(vertex) = stack.pop() {
                component.push(vertex);
                for &(next, _) in &self.out_adj[vertex] {
                    if !seen[next] {
                        seen[next] = true;
                        stack.push(next);
                    }
                }
                for &(prev, _) in &self.in_adj[vertex] {
                    if !seen[prev] {
                        seen[prev] = true;
                        stack.push(prev);
                    }
                }
            }
            components.push(component);
        }
        components
    }

    /// Induced sub-input on the given vertices (used per component). No edge
    /// leaves a weakly connected component, so nothing is lost.
    fn subinput(&self, vertices: &[usize]) -> CanonicalInput {
        let k = vertices.len();
        let index: HashMap<usize, usize> =
            vertices.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        let mut labels = Vec::with_capacity(k);
        let mut outgoing = vec![0usize; k * k];
        let mut incoming = vec![0usize; k * k];
        for (i, &v) in vertices.iter().enumerate() {
            labels.push(self.labels[v]);
            for &(w, multiplicity) in &self.out_adj[v] {
                if let Some(&j) = index.get(&w) {
                    outgoing[i * k + j] = multiplicity;
                }
            }
            for &(u, multiplicity) in &self.in_adj[v] {
                if let Some(&j) = index.get(&u) {
                    incoming[i * k + j] = multiplicity;
                }
            }
        }
        let (out_adj, in_adj) = build_adjacency_lists(k, &outgoing, &incoming);
        CanonicalInput {
            labels,
            outgoing,
            incoming,
            out_adj,
            in_adj,
            nodes: k,
        }
    }
}

/// A refinement signature. Derived ordering is numeric and lexicographic;
/// vertex ids are deliberately absent so refinement is isomorphism-invariant.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Signature {
    color: usize,
    outgoing: Vec<(usize, usize)>,
    incoming: Vec<(usize, usize)>,
}

fn initial_colors(labels: &[u64]) -> Result<Vec<usize>, CanonicalError> {
    let unique: BTreeSet<u64> = labels.iter().copied().collect();
    let ranks: BTreeMap<u64, usize> = unique
        .into_iter()
        .enumerate()
        .map(|(rank, label)| (label, rank))
        .collect();
    labels
        .iter()
        .map(|label| {
            ranks
                .get(label)
                .copied()
                .ok_or(CanonicalError::IncoherentGraph)
        })
        .collect()
}

fn refine(
    input: &CanonicalInput,
    initial: Vec<usize>,
    budget: &mut WorkBudget,
) -> Result<Vec<usize>, CanonicalError> {
    let mut colors = initial;
    // Every non-stable iteration splits at least one cell, so at most `nodes`
    // splits are needed. The extra iteration detects an implementation error
    // instead of looping forever.
    for _ in 0..=input.nodes {
        let mut signatures = Vec::with_capacity(input.nodes);
        for vertex in 0..input.nodes {
            // One unit per vertex plus one per signature entry scanned.
            budget.charge(1 + input.out_adj[vertex].len() + input.in_adj[vertex].len())?;
            let mut outgoing: Vec<(usize, usize)> = input.out_adj[vertex]
                .iter()
                .map(|&(column, weight)| (colors[column], weight))
                .collect();
            let mut incoming: Vec<(usize, usize)> = input.in_adj[vertex]
                .iter()
                .map(|&(row, weight)| (colors[row], weight))
                .collect();
            outgoing.sort_unstable();
            incoming.sort_unstable();
            signatures.push(Signature {
                color: colors[vertex],
                outgoing,
                incoming,
            });
        }

        let unique: BTreeSet<Signature> = signatures.iter().cloned().collect();
        let ranks: BTreeMap<Signature, usize> = unique
            .into_iter()
            .enumerate()
            .map(|(rank, signature)| (signature, rank))
            .collect();
        let mut next = Vec::with_capacity(input.nodes);
        for signature in &signatures {
            next.push(
                ranks
                    .get(signature)
                    .copied()
                    .ok_or(CanonicalError::IncoherentGraph)?,
            );
        }
        if next == colors {
            return Ok(colors);
        }
        colors = next;
    }
    Err(CanonicalError::RefinementDidNotConverge)
}

/// The smallest non-singleton color cell, ties broken by color rank.
///
/// Both the cell sizes and the ranks are isomorphism-invariant, so this
/// target-cell choice preserves canonicity while minimizing the branching
/// factor at every search node.
fn smallest_non_singleton_cell(colors: &[usize]) -> Option<Vec<usize>> {
    let mut cells: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (vertex, &color) in colors.iter().enumerate() {
        cells.entry(color).or_default().push(vertex);
    }
    cells
        .into_iter()
        .filter(|(_, members)| members.len() > 1)
        .min_by_key(|(color, members)| (members.len(), *color))
        .map(|(_, members)| members)
}

/// Whether swapping `first` and `second` while fixing every other vertex
/// preserves the colors and both directed adjacency matrices.
///
/// Only matrix entries in the rows or columns of the two swapped vertices
/// can change, so the check is linear in the vertex count; each scanned
/// vertex costs eight work units (four entry pairs compared on both
/// matrices).
fn is_transposition_automorphism(
    input: &CanonicalInput,
    budget: &mut WorkBudget,
    colors: &[usize],
    first: usize,
    second: usize,
) -> Result<bool, CanonicalError> {
    if first == second || colors[first] != colors[second] {
        return Ok(false);
    }
    let swap = |vertex: usize| {
        if vertex == first {
            second
        } else if vertex == second {
            first
        } else {
            vertex
        }
    };
    for vertex in 0..input.nodes {
        budget.charge(8)?;
        let preserved = |row: usize, column: usize| {
            let index = input.index(row, column);
            let swapped = input.index(swap(row), swap(column));
            input.outgoing[index] == input.outgoing[swapped]
                && input.incoming[index] == input.incoming[swapped]
        };
        if !(preserved(vertex, first)
            && preserved(vertex, second)
            && preserved(first, vertex)
            && preserved(second, vertex))
        {
            return Ok(false);
        }
    }
    Ok(true)
}

struct Canonicalizer<'a> {
    input: &'a CanonicalInput,
    budget: &'a mut WorkBudget,
}

impl Canonicalizer<'_> {
    fn visit(&mut self, colors: Vec<usize>) -> Result<CanonicalForm, CanonicalError> {
        // One work unit per search state.
        self.budget.charge(1)?;
        let colors = refine(self.input, colors, self.budget)?;
        let Some(members) = smallest_non_singleton_cell(&colors) else {
            return self.form(&colors);
        };
        let maximum = colors
            .iter()
            .copied()
            .max()
            .ok_or(CanonicalError::IncoherentGraph)?;
        let individualized = maximum.checked_add(1).ok_or(CanonicalError::TooManyNodes {
            nodes: self.input.nodes,
        })?;
        let mut best: Option<CanonicalForm> = None;
        for vertex in self.representatives(&colors, &members)? {
            let mut next = colors.clone();
            next[vertex] = individualized;
            let candidate = self.visit(next)?;
            let replace = match &best {
                Some(current) => candidate < *current,
                None => true,
            };
            if replace {
                best = Some(candidate);
            }
        }
        best.ok_or(CanonicalError::IncoherentGraph)
    }

    /// One representative per class of target-cell vertices exchanged by a
    /// transposition automorphism of the current colored graph.
    ///
    /// If swapping `u` and `v` preserves every color and both adjacency
    /// matrices, individualizing `u` or `v` with the same fresh color produces
    /// isomorphic colored graphs: the transposition maps one search subtree
    /// onto the other and therefore yields the same set of leaf forms. Only
    /// one branch per class can change the minimum, so the others are pruned
    /// without affecting the result. The relation is an equivalence: if
    /// `(u v)` and `(v w)` are automorphisms, then `(u w) = (u v)(v w)(u v)`
    /// is one too. A union-find skips pairs already known to be equivalent.
    fn representatives(
        &mut self,
        colors: &[usize],
        members: &[usize],
    ) -> Result<Vec<usize>, CanonicalError> {
        fn find(parent: &mut [usize], mut index: usize) -> usize {
            while parent[index] != index {
                parent[index] = parent[parent[index]];
                index = parent[index];
            }
            index
        }

        let input = self.input;
        let mut parent: Vec<usize> = (0..members.len()).collect();
        for first in 0..members.len() {
            for second in first + 1..members.len() {
                if find(&mut parent, first) == find(&mut parent, second) {
                    continue;
                }
                // One unit per candidate transposition test, plus the
                // per-vertex comparisons charged inside the check.
                self.budget.charge(1)?;
                if is_transposition_automorphism(
                    input,
                    self.budget,
                    colors,
                    members[first],
                    members[second],
                )? {
                    let first_root = find(&mut parent, first);
                    let second_root = find(&mut parent, second);
                    parent[second_root] = first_root;
                }
            }
        }

        let mut seen = vec![false; members.len()];
        let mut representatives = Vec::new();
        for (index, &member) in members.iter().enumerate() {
            let root = find(&mut parent, index);
            if !seen[root] {
                seen[root] = true;
                representatives.push(member);
            }
        }
        Ok(representatives)
    }

    fn form(&mut self, colors: &[usize]) -> Result<CanonicalForm, CanonicalError> {
        let nodes = self.input.nodes;
        // One unit per written cell: n labels + two n×n matrices.
        let cells = nodes
            .checked_mul(nodes)
            .and_then(|square| square.checked_mul(2))
            .and_then(|double| double.checked_add(nodes))
            .ok_or(CanonicalError::TooManyNodes { nodes })?;
        self.budget.charge(cells)?;
        let mut order: Vec<usize> = (0..nodes).collect();
        // `visit` calls this only for a discrete coloring, so no id tie-break
        // can affect the result.
        order.sort_unstable_by_key(|&vertex| colors[vertex]);
        let matrix_len = nodes
            .checked_mul(nodes)
            .ok_or(CanonicalError::TooManyNodes { nodes })?;
        let mut labels = Vec::with_capacity(nodes);
        let mut adjacency = Vec::with_capacity(matrix_len);
        let mut reverse_adjacency = Vec::with_capacity(matrix_len);
        for &row in &order {
            labels.push(self.input.labels[row]);
            for &column in &order {
                let index = self.input.index(row, column);
                adjacency.push(self.input.outgoing[index]);
                reverse_adjacency.push(self.input.incoming[index]);
            }
        }
        Ok(CanonicalForm {
            labels,
            adjacency,
            reverse_adjacency,
        })
    }
}

/// Block-diagonal concatenation of per-component forms, in the given order.
///
/// The result is an exact canonical form of the whole colored
/// representation: isomorphic graphs have the same multiset of component
/// forms, hence the same sorted concatenation, and equal concatenations
/// imply pairwise isomorphic components.
fn combine(forms: &[CanonicalForm]) -> CanonicalForm {
    let total: usize = forms.iter().map(CanonicalForm::node_count).sum();
    let mut labels = Vec::with_capacity(total);
    let mut adjacency = vec![0usize; total * total];
    let mut reverse_adjacency = vec![0usize; total * total];
    let mut offset = 0;
    for form in forms {
        let k = form.node_count();
        labels.extend_from_slice(form.labels());
        for row in 0..k {
            for column in 0..k {
                adjacency[(offset + row) * total + (offset + column)] =
                    form.adjacency()[row * k + column];
                reverse_adjacency[(offset + row) * total + (offset + column)] =
                    form.reverse_adjacency()[row * k + column];
            }
        }
        offset += k;
    }
    CanonicalForm {
        labels,
        adjacency,
        reverse_adjacency,
    }
}

impl<C: Constraints, N: NodeData<Ix>, Ix: IndexType> Graph<C, N, (), Ix> {
    /// Compute an exact canonical form using the default work budget.
    ///
    /// The form is complete for the unweighted directed representation colored
    /// by [`NodeData::label_hash`]. It is not a cryptographic identifier or a
    /// stable cross-toolchain serialization. See [`CanonicalForm`] for the
    /// precise equality contract and [`CanonicalError`] for resource limits.
    ///
    /// # Errors
    ///
    /// Returns [`CanonicalError::WorkLimitExceeded`] when the exponential
    /// worst-case search exceeds [`DEFAULT_CANONICAL_WORK_LIMIT`],
    /// [`CanonicalError::TooManyNodes`] when the graph has more than
    /// [`MAX_CANONICAL_NODES`] nodes, or another [`CanonicalError`] for an
    /// internal invariant violation.
    pub fn canonical_form(&self) -> Result<CanonicalForm, CanonicalError> {
        self.canonical_form_with_limit(DEFAULT_CANONICAL_WORK_LIMIT)
    }

    /// Compute an exact canonical form with an explicit work budget.
    ///
    /// Individualization-refinement has exponential worst-case complexity.
    /// The budget counts work units (search states, refinement signature
    /// entries, transposition comparisons, form cells — see the module
    /// documentation), not just states, so it coarsely bounds wall-clock
    /// work; reaching it never silently falls back to a WL fingerprint.
    /// Weakly connected components are canonized independently and their
    /// forms sorted, and the smallest non-singleton cell is individualized
    /// first; both decisions are isomorphism-invariant.
    ///
    /// Known limit: when the budget is exceeded, *whether* the error occurs
    /// can depend on the node-id numbering (the order in which equivalent
    /// branches consume the budget); a form that *is* returned is always
    /// invariant under renumbering and insertion order.
    ///
    /// # Errors
    ///
    /// Returns [`CanonicalError::WorkLimitExceeded`] when more than
    /// `max_work` units are needed, including when `max_work` is zero,
    /// [`CanonicalError::TooManyNodes`] when the graph has more than
    /// [`MAX_CANONICAL_NODES`] nodes, or another [`CanonicalError`] for an
    /// internal invariant violation.
    pub fn canonical_form_with_limit(
        &self,
        max_work: usize,
    ) -> Result<CanonicalForm, CanonicalError> {
        let input = CanonicalInput::from_graph(self)?;
        let mut budget = WorkBudget {
            max: max_work,
            used: 0,
        };
        let components = input.components();
        if components.len() <= 1 {
            let colors = initial_colors(&input.labels)?;
            let mut canonicalizer = Canonicalizer {
                input: &input,
                budget: &mut budget,
            };
            return canonicalizer.visit(colors);
        }
        // Several components: canonize each independently, then sort and
        // concatenate the forms block-diagonally. Components are processed
        // in an invariant order — (size, sorted member labels) — so the
        // budget consumption order does not depend on vertex ids.
        let mut ordered: Vec<&Vec<usize>> = components.iter().collect();
        ordered.sort_by_key(|component| {
            let mut labels: Vec<u64> = component.iter().map(|&v| input.labels[v]).collect();
            labels.sort_unstable();
            (component.len(), labels)
        });
        let mut forms = Vec::with_capacity(ordered.len());
        for component in ordered {
            let sub = input.subinput(component);
            let colors = initial_colors(&sub.labels)?;
            let form = {
                let mut canonicalizer = Canonicalizer {
                    input: &sub,
                    budget: &mut budget,
                };
                canonicalizer.visit(colors)?
            };
            forms.push(form);
        }
        forms.sort();
        // One unit per cell written by the block-diagonal concatenation.
        let total: usize = forms.iter().map(CanonicalForm::node_count).sum();
        let cells = total
            .checked_mul(total)
            .and_then(|square| square.checked_mul(2))
            .and_then(|double| double.checked_add(total))
            .ok_or(CanonicalError::TooManyNodes { nodes: total })?;
        budget.charge(cells)?;
        Ok(combine(&forms))
    }

    /// Hash the exact canonical form with the default work budget.
    ///
    /// This is a `u64` fingerprint of [`CanonicalForm`], not a proof of
    /// isomorphism: distinct forms can still collide in 64 bits, and the hash
    /// is not guaranteed stable across toolchains or releases. Compare
    /// [`CanonicalForm`] values directly when exact equality of the colored
    /// representation is required.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Graph::canonical_form`].
    pub fn canonical_hash(&self) -> Result<u64, CanonicalError> {
        self.canonical_hash_with_limit(DEFAULT_CANONICAL_WORK_LIMIT)
    }

    /// Hash the exact canonical form with an explicit work budget.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Graph::canonical_form_with_limit`].
    pub fn canonical_hash_with_limit(&self, max_work: usize) -> Result<u64, CanonicalError> {
        let form = self.canonical_form_with_limit(max_work)?;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        form.hash(&mut hasher);
        Ok(hasher.finish())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::constraints::Multitree;
    use crate::model::{LinkError, Node};

    /// Constraint that accepts every link, used for graphs (complete
    /// digraphs) that no structural constraint would allow.
    #[derive(Debug, Clone, Copy, Default)]
    struct AcceptAll;

    impl Constraints for AcceptAll {
        fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
            _graph: &Graph<G, N, E, Ix>,
            _origin: Ix,
            _dest: Ix,
        ) -> Result<(), LinkError<Ix>> {
            Ok(())
        }
    }

    #[test]
    fn self_loops_and_multiplicities_are_preserved() {
        let mut graph: Graph<Multitree> = Graph::new();
        graph.add_node(Node::new(1, "x"));
        graph.add_node(Node::new(2, "x"));
        graph.adj_mut_raw(1).unwrap().children.push(1);
        graph.adj_mut_raw(1).unwrap().parents.push(1);
        graph.adj_mut_raw(1).unwrap().children.push(2);
        graph.adj_mut_raw(1).unwrap().children.push(2);
        graph.adj_mut_raw(2).unwrap().parents.push(1);
        graph.adj_mut_raw(2).unwrap().parents.push(1);

        let form = graph.canonical_form().unwrap();
        assert_eq!(form.adjacency().iter().sum::<usize>(), 3);
        assert_eq!(form.reverse_adjacency().iter().sum::<usize>(), 3);
        assert!(form.adjacency().contains(&2));
        assert!(form.reverse_adjacency().contains(&2));
    }

    #[test]
    fn asymmetric_and_dangling_links_do_not_panic() {
        let mut graph: Graph<Multitree> = Graph::new();
        graph.add_node(Node::new(1, "x"));
        graph.add_node(Node::new(2, "x"));
        graph.adj_mut_raw(1).unwrap().children.push(2);
        graph.adj_mut_raw(1).unwrap().children.push(99);
        graph.adj_mut_raw(1).unwrap().parents.push(98);

        let form = graph.canonical_form().unwrap();
        assert_eq!(form.node_count(), 2);
        assert_eq!(form.adjacency().iter().sum::<usize>(), 1);
        assert_eq!(form.reverse_adjacency().iter().sum::<usize>(), 0);
    }

    #[test]
    fn too_many_nodes_is_rejected_before_allocating() {
        let mut graph: Graph<Multitree> = Graph::new();
        for id in 1..=(MAX_CANONICAL_NODES as i64 + 1) {
            graph.add_node(Node::new(id, "x"));
        }
        assert!(matches!(
            graph.canonical_form(),
            Err(CanonicalError::TooManyNodes { .. })
        ));
    }

    #[test]
    fn many_isolated_nodes_decompose_into_singleton_components() {
        // 100 isolated nodes would branch factorially without component
        // decomposition; with it, each singleton is canonized trivially.
        let mut graph: Graph<Multitree> = Graph::new();
        for id in 1..=100 {
            graph.add_node(Node::new(id, "x"));
        }
        let form = graph.canonical_form().unwrap();
        assert_eq!(form.node_count(), 100);
        assert_eq!(form.adjacency().iter().sum::<usize>(), 0);
    }

    #[test]
    fn work_limit_counts_refinement_work_not_only_states() {
        // A single edge between two same-labeled nodes: the search itself is
        // trivial (one state), but refinement and form construction cost
        // units, so a budget of 1 unit must fail even though the state
        // count would fit.
        let mut graph: Graph<Multitree> = Graph::new();
        graph.add_node(Node::new(1, "x"));
        graph.add_node(Node::new(2, "x"));
        graph.link(1, 2).unwrap();
        assert!(matches!(
            graph.canonical_form_with_limit(1),
            Err(CanonicalError::WorkLimitExceeded { .. })
        ));
        assert!(
            graph
                .canonical_form_with_limit(DEFAULT_CANONICAL_WORK_LIMIT)
                .is_ok()
        );
    }

    /// The review counterexample for state-only budgets: a forest of stars
    /// whose nodes all share one label. Without component decomposition the
    /// transposition pre-check alone costs O(m²·n) per state with no
    /// automorphism to find; with decomposition each 2-vertex component is
    /// canonized trivially.
    #[test]
    fn star_forest_completes_within_a_modest_budget() {
        let mut graph: Graph<Multitree> = Graph::new();
        let m = 60i64;
        // Leaves first (ids 1..=m), then centers (ids m+1..=2m): the
        // id assignment that made the pre-review scan fail late.
        for id in 1..=2 * m {
            graph.add_node(Node::new(id, "x"));
        }
        for i in 0..m {
            graph.link(m + 1 + i, 1 + i).unwrap();
        }
        let form = graph.canonical_form_with_limit(1_000_000).unwrap();
        assert_eq!(form.node_count(), (2 * m) as usize);
        assert_eq!(form.adjacency().iter().sum::<usize>(), m as usize);
    }

    #[test]
    fn complete_graph_collapses_via_transposition_pruning() {
        // K_8 has 8! automorphisms; transposition pruning must reduce the
        // search to a single path per level.
        let mut graph: Graph<AcceptAll> = Graph::new();
        for id in 1..=8 {
            graph.add_node(Node::new(id, "x"));
        }
        for origin in 1..=8 {
            for destination in 1..=8 {
                if origin != destination {
                    graph.link(origin, destination).unwrap();
                }
            }
        }
        let form = graph.canonical_form_with_limit(10_000_000).unwrap();
        assert_eq!(form.node_count(), 8);
        assert_eq!(form.adjacency().iter().sum::<usize>(), 56);
    }
}
