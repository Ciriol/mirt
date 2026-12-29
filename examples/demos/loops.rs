//! Loop-level parallelism analysis on `Graph<Dag>` — code-analysis demo.
//!
//! A control-flow graph (CFG) is **cyclic** by nature (back-edges): it sits
//! outside mirt's perimeter by design. The pipeline demonstrated here is the
//! standard compiler one (SCC via petgraph, a dev-dependency of the examples):
//!
//! 1. [`strongly_connected_components`] — petgraph `kosaraju_scc` on the raw CFG:
//!    every loop (back-edge cycle) collapses into a single SCC;
//! 2. [`condensation`] — the SCC DAG, acyclic by construction;
//! 3. [`build_loop_graph`] — fail-closed import into mirt as
//!    `Graph<Dag, PayloadNode<LoopInfo>, f64>` via [`GraphBuilder`], edge
//!    weights = estimated FLOPs;
//! 4. mirt queries answer the cluster-scheduling questions:
//!    [`Graph::max_antichain`] + [`Graph::is_antichain`] (largest batch of
//!    loops with no dependency path between them — exportable in parallel),
//!    [`Graph::min_chain_cover`] (minimum number of sequential waves =
//!    makespan), [`Graph::dag_longest_path_weighted`] (critical path, lower
//!    bound on total time), [`Graph::immediate_dominators`] (loops pinned on
//!    the same compute node).
//!
//! See `examples/loop_export.rs` for the end-to-end binary.

use mirt_core::builder::{BuildError, GraphBuilder};
use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, NodeId, PayloadNode};
use std::collections::HashMap;

/// A minimal control-flow graph: basic blocks and directed jumps.
///
/// Cyclic by nature (back-edges, self-loops) — never import this directly
/// into mirt; condense it first ([`condensation`]).
#[derive(Debug, Clone, Default)]
pub struct Cfg {
    /// Basic-block ids (jump endpoints are registered automatically).
    pub nodes: Vec<NodeId>,
    /// Directed jumps `from -> to`; may contain back-edges and self-loops.
    pub edges: Vec<(NodeId, NodeId)>,
}

impl Cfg {
    /// Create an empty CFG.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a basic block (duplicates are ignored).
    pub fn add_node(&mut self, id: NodeId) -> &mut Self {
        if !self.nodes.contains(&id) {
            self.nodes.push(id);
        }
        self
    }

    /// Add a jump `from -> to`, registering both endpoints.
    pub fn add_edge(&mut self, from: NodeId, to: NodeId) -> &mut Self {
        self.add_node(from);
        self.add_node(to);
        self.edges.push((from, to));
        self
    }
}

/// Static metadata attached to one SCC of the condensation — one mirt node.
///
/// One loop = one SCC; plain basic blocks (entry, joins, exits) are
/// singleton SCCs and carry the same struct.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopInfo {
    /// Human-readable label (function or loop name).
    pub label: String,
    /// Estimated FLOPs of one full execution of the block or loop.
    pub flops: f64,
    /// Whether the loop performs shared-memory writes: structural
    /// independence (no path in the condensation) does not imply **data**
    /// independence — flag such loops before exporting them.
    pub has_shared_writes: bool,
}

/// Strongly connected components of a CFG, via [`petgraph::algo::kosaraju_scc`]
/// (petgraph is a dev-dependency, available to examples).
///
/// Deterministic output contract: each component is sorted ascending and
/// components are ordered by their smallest member, so tests and demo output
/// are stable across runs. A loop (back-edge cycle) collapses into one
/// component; a block with a self-loop is a singleton component that still
/// contains a cycle.
pub fn strongly_connected_components(cfg: &Cfg) -> Vec<Vec<NodeId>> {
    // Node set: declared blocks + jump endpoints (tolerant input).
    let mut nodes: Vec<NodeId> = cfg.nodes.clone();
    for &(a, b) in &cfg.edges {
        nodes.push(a);
        nodes.push(b);
    }
    nodes.sort_unstable();
    nodes.dedup();

    // Map NodeId -> dense petgraph node index.
    let index_of: HashMap<NodeId, petgraph::graph::NodeIndex> = nodes
        .iter()
        .enumerate()
        .map(|(i, &id)| (id, petgraph::graph::NodeIndex::new(i)))
        .collect();
    let mut g = petgraph::Graph::<(), ()>::new();
    for _ in &nodes {
        g.add_node(());
    }
    for &(a, b) in &cfg.edges {
        g.add_edge(index_of[&a], index_of[&b], ());
    }

    let mut sccs: Vec<Vec<NodeId>> = petgraph::algo::kosaraju_scc(&g)
        .into_iter()
        .map(|comp| {
            let mut ids: Vec<NodeId> = comp.into_iter().map(|ix| nodes[ix.index()]).collect();
            ids.sort_unstable();
            ids
        })
        .collect();
    sccs.sort_by_key(|comp| comp[0]);
    sccs
}

/// Condensation of a CFG: its SCCs plus the DAG between them.
///
/// Returns `(sccs, dag_edges)`. Component (future mirt node) ids are the
/// smallest member of each SCC — stable across runs. `dag_edges` are
/// deduplicated, sorted links between component ids; the result is
/// **acyclic by construction** (collapsing SCCs removes every cycle),
/// which [`build_loop_graph`] nevertheless re-verifies fail-closed.
pub fn condensation(cfg: &Cfg) -> (Vec<Vec<NodeId>>, Vec<(NodeId, NodeId)>) {
    let sccs = strongly_connected_components(cfg);
    let mut rep_of: HashMap<NodeId, NodeId> = HashMap::new();
    for comp in &sccs {
        let Some(&rep) = comp.first() else {
            continue;
        };
        for &member in comp {
            rep_of.insert(member, rep);
        }
    }
    let mut dag_edges: Vec<(NodeId, NodeId)> = Vec::new();
    for &(a, b) in &cfg.edges {
        if let (Some(&ra), Some(&rb)) = (rep_of.get(&a), rep_of.get(&b))
            && ra != rb
        {
            dag_edges.push((ra, rb));
        }
    }
    dag_edges.sort_unstable();
    dag_edges.dedup();
    (sccs, dag_edges)
}

/// Import a condensation into mirt as `Graph<Dag, PayloadNode<LoopInfo>, f64>`,
/// through the fail-closed [`GraphBuilder`]: the graph is returned only if
/// the whole structure validates (acyclicity is re-checked, never assumed).
///
/// Node ids are the SCC representatives; `info_of` maps each component
/// (members sorted ascending) to its [`LoopInfo`]. Edge weights encode
/// node-weighted FLOPs: the weight of `u -> v` is the FLOPs of `v`, so
/// [`Graph::dag_longest_path_weighted`] sums the FLOPs of the components
/// along the critical path (every component but the first of the path).
///
/// # Errors
///
/// [`BuildError`] if the condensation is invalid (duplicate id, dangling or
/// duplicate link, cycle) — fail-closed: no partial graph is returned.
pub fn build_loop_graph(
    sccs: &[Vec<NodeId>],
    dag_edges: &[(NodeId, NodeId)],
    info_of: impl Fn(&[NodeId]) -> LoopInfo,
) -> Result<Graph<Dag, PayloadNode<LoopInfo>, f64>, BuildError<NodeId>> {
    let mut builder: GraphBuilder<Dag, PayloadNode<LoopInfo>, f64> = GraphBuilder::new();
    let mut flops_of: HashMap<NodeId, f64> = HashMap::new();
    for comp in sccs {
        let Some(&rep) = comp.first() else {
            continue;
        };
        let info = info_of(comp);
        flops_of.insert(rep, info.flops);
        builder.add_node(PayloadNode::new(rep, info))?;
    }
    for &(u, v) in dag_edges {
        let weight = flops_of.get(&v).copied().unwrap_or(0.0);
        builder.link_weighted(u, v, weight);
    }
    builder.build()
}

/// End-to-end helper: condense `cfg` and import it into mirt, looking up
/// each component's [`LoopInfo`] by representative id in `meta`.
/// Components without an entry get a default [`LoopInfo`] (label
/// `block <id>`, zero FLOPs, no shared writes).
///
/// # Errors
///
/// [`BuildError`] from [`build_loop_graph`] (fail-closed).
pub fn cfg_to_loop_graph(
    cfg: &Cfg,
    meta: &HashMap<NodeId, LoopInfo>,
) -> Result<Graph<Dag, PayloadNode<LoopInfo>, f64>, BuildError<NodeId>> {
    let (sccs, dag_edges) = condensation(cfg);
    build_loop_graph(&sccs, &dag_edges, |comp| {
        let rep = comp.first().copied().unwrap_or_default();
        meta.get(&rep).cloned().unwrap_or_else(|| LoopInfo {
            label: format!("block {rep}"),
            flops: 0.0,
            has_shared_writes: false,
        })
    })
}

/// A small but realistic cyclic CFG (10 basic blocks, 4 loops):
///
/// ```text
/// 1 -> 2 <-> 3          loop A (back-edge 3 -> 2)
///          |
///          3 -> 4       dispatch after loop A
///               |-> 5 <-> 6 -> 9   loop B (back-edge 6 -> 5)
///               |-> 7 <-> 8 -> 9   loop C (back-edge 8 -> 7)
///               |-> 10 -> 10 -> 9  loop D (self-loop, shared writes)
/// ```
///
/// Loops B, C and D are pairwise independent: no directed path between
/// them in the condensation — the parallel-export batch of the demo.
pub fn demo_cfg() -> Cfg {
    let mut cfg = Cfg::new();
    for (from, to) in [
        (1, 2),
        (2, 3),
        (3, 2), // back-edge: loop A = {2, 3}
        (3, 4),
        (4, 5),
        (5, 6),
        (6, 5), // back-edge: loop B = {5, 6}
        (6, 9),
        (4, 7),
        (7, 8),
        (8, 7), // back-edge: loop C = {7, 8}
        (8, 9),
        (4, 10),
        (10, 10), // self-loop: loop D = {10}
        (10, 9),
    ] {
        cfg.add_edge(from, to);
    }
    cfg
}

/// Estimated per-component metadata for [`demo_cfg`], keyed by SCC
/// representative (smallest member): 1 = entry, 2 = loop A, 4 = dispatch,
/// 5 = loop B, 7 = loop C, 9 = exit, 10 = loop D.
pub fn demo_loop_info() -> HashMap<NodeId, LoopInfo> {
    HashMap::from([
        (
            1,
            LoopInfo {
                label: "entry".to_string(),
                flops: 1.0e6,
                has_shared_writes: false,
            },
        ),
        (
            2,
            LoopInfo {
                label: "loop A - initial scan".to_string(),
                flops: 1.2e9,
                has_shared_writes: false,
            },
        ),
        (
            4,
            LoopInfo {
                label: "dispatch".to_string(),
                flops: 5.0e6,
                has_shared_writes: false,
            },
        ),
        (
            5,
            LoopInfo {
                label: "loop B - matrix product".to_string(),
                flops: 8.0e9,
                has_shared_writes: false,
            },
        ),
        (
            7,
            LoopInfo {
                label: "loop C - stencil".to_string(),
                flops: 4.5e9,
                has_shared_writes: false,
            },
        ),
        (
            9,
            LoopInfo {
                label: "exit".to_string(),
                flops: 1.0e6,
                has_shared_writes: false,
            },
        ),
        (
            10,
            LoopInfo {
                label: "loop D - reduction (shared writes)".to_string(),
                flops: 2.0e9,
                has_shared_writes: true,
            },
        ),
    ])
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // tests: unwrap/expect allowed (F7, MR-4)
mod tests {
    use super::*;
    use mirt_core::model::{ConstraintClass, classify_raw_structure};
    use mirt_core::validation::ValidationError;

    fn demo_graph() -> Graph<Dag, PayloadNode<LoopInfo>, f64> {
        cfg_to_loop_graph(&demo_cfg(), &demo_loop_info()).expect("demo condensation is a valid DAG")
    }

    fn unit_info(comp: &[NodeId]) -> LoopInfo {
        LoopInfo {
            label: format!("block {}", comp[0]),
            flops: 1.0,
            has_shared_writes: false,
        }
    }

    #[test]
    fn kosaraju_collapses_each_loop_into_one_scc() {
        let sccs = strongly_connected_components(&demo_cfg());
        assert_eq!(
            sccs,
            vec![
                vec![1],
                vec![2, 3],
                vec![4],
                vec![5, 6],
                vec![7, 8],
                vec![9],
                vec![10],
            ]
        );
    }

    #[test]
    fn kosaraju_handles_self_loops_cycles_and_disconnected_parts() {
        // self-loop: singleton SCC that still contains a cycle
        let mut cfg = Cfg::new();
        cfg.add_edge(1, 2).add_edge(2, 2);
        assert_eq!(strongly_connected_components(&cfg), vec![vec![1], vec![2]]);
        // pure 2-cycle: one SCC
        let mut cfg = Cfg::new();
        cfg.add_edge(1, 2).add_edge(2, 1);
        assert_eq!(strongly_connected_components(&cfg), vec![vec![1, 2]]);
        // disconnected components stay separate, ordered by smallest member
        let mut cfg = Cfg::new();
        cfg.add_edge(5, 6).add_edge(6, 5).add_edge(1, 2);
        assert_eq!(
            strongly_connected_components(&cfg),
            vec![vec![1], vec![2], vec![5, 6]]
        );
    }

    #[test]
    fn raw_cfg_is_cyclic_but_condensation_is_a_dag() {
        let cfg = demo_cfg();
        // the raw CFG is outside mirt's perimeter...
        assert!(matches!(
            classify_raw_structure(&cfg.nodes, &cfg.edges),
            ConstraintClass::Cyclic { .. }
        ));
        // ...the condensation is not: fail-closed import, then classification
        let g = demo_graph();
        let class = g.classify_constraints();
        assert!(!matches!(class, ConstraintClass::Cyclic { .. }));
        // this condensation contains diamonds (4 -> 5 -> 9 and 4 -> 7 -> 9)
        assert!(matches!(class, ConstraintClass::Dag { .. }));
    }

    #[test]
    fn max_antichain_is_a_verified_antichain() {
        let g = demo_graph();
        let batch = g.max_antichain();
        // the three independent loops B, C, D
        assert_eq!(batch, vec![5, 7, 10]);
        // mirt itself verifies the batch is an antichain
        assert!(g.is_antichain(&batch));
        // negative controls: comparable pair, and an unverifiable subset
        assert!(!g.is_antichain(&[4, 5]));
        assert!(!g.is_antichain(&[1, 2, 99]));
    }

    #[test]
    fn independent_loops_sit_in_distinct_incomparable_components() {
        let cfg = demo_cfg();
        let (sccs, dag_edges) = condensation(&cfg);
        // loops B and C are distinct SCCs...
        assert!(sccs.contains(&vec![5, 6]));
        assert!(sccs.contains(&vec![7, 8]));
        // ...with no condensation edge between them...
        assert!(
            !dag_edges
                .iter()
                .any(|&(a, b)| (a == 5 && b == 7) || (a == 7 && b == 5))
        );
        let g = demo_graph();
        // ...and no directed path either way: structurally independent
        assert!(!g.is_ancestor(5, 7) && !g.is_ancestor(7, 5));
        assert!(g.is_antichain(&[5, 7]));
        // both belong to the maximum parallel batch
        let batch = g.max_antichain();
        assert!(batch.contains(&5) && batch.contains(&7));
    }

    #[test]
    fn dilworth_duality_waves_equal_batch_size() {
        let g = demo_graph();
        let batch = g.max_antichain();
        let waves = g.min_chain_cover();
        // Dilworth: poset width == minimum number of chains
        assert_eq!(waves.len(), batch.len());
        // the waves partition every component...
        let mut covered: Vec<NodeId> = waves.iter().flatten().copied().collect();
        covered.sort_unstable();
        assert_eq!(covered, g.all_ids());
        // ...and each wave is a totally ordered chain (a sequential schedule)
        for wave in &waves {
            for pair in wave.windows(2) {
                assert!(g.is_ancestor(pair[0], pair[1]));
            }
        }
    }

    #[test]
    fn critical_path_sums_the_flops_of_the_heaviest_chain() {
        let g = demo_graph();
        let (path, total) = g.dag_longest_path_weighted(None).expect("non-empty DAG");
        // entry -> loop A -> dispatch -> loop B (heaviest) -> exit
        assert_eq!(path, vec![1, 2, 4, 5, 9]);
        assert_eq!(total, 9_206_000_000.0);
    }

    #[test]
    fn dominators_pin_the_loops_on_the_dispatch() {
        let g = demo_graph();
        let idom = g.immediate_dominators(1);
        assert_eq!(idom.len(), 7); // every component is reachable from entry
        assert_eq!(idom.get(&1), Some(&1)); // convention: idom(root) == root
        assert_eq!(idom.get(&2), Some(&1));
        assert_eq!(idom.get(&4), Some(&2));
        // every loop and the exit are dominated by the dispatch (4):
        // the mandatory passage, i.e. the "pinned" compute node
        for id in [5, 7, 9, 10] {
            assert_eq!(idom.get(&id), Some(&4), "idom({id})");
        }
    }

    #[test]
    fn loop_info_payload_and_edge_weights_survive_the_import() {
        let g = demo_graph();
        let loop_d = g.get(10).expect("node 10 exists").payload();
        assert_eq!(loop_d.label, "loop D - reduction (shared writes)");
        assert!(loop_d.has_shared_writes);
        assert!(!g.get(5).expect("node 5 exists").payload().has_shared_writes);
        // edge weight = FLOPs of the destination component
        assert_eq!(g.weights().get(&(4, 5)), Some(&8.0e9));
        assert_eq!(g.weights().get(&(4, 10)), Some(&2.0e9));
    }

    #[test]
    fn builder_is_fail_closed_on_a_cyclic_condensation() {
        // hand-fed "condensation" containing a cycle 1 -> 2 -> 1
        let sccs = vec![vec![1], vec![2]];
        let edges = vec![(1, 2), (2, 1)];
        match build_loop_graph(&sccs, &edges, unit_info) {
            Ok(_) => panic!("fail-closed: a cyclic condensation must be refused"),
            Err(BuildError::Validation {
                index: None,
                source: ValidationError::Cycle { .. },
            }) => {}
            Err(other) => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn builder_refuses_dangling_and_duplicate_links() {
        let sccs = vec![vec![1], vec![2]];
        // dangling endpoint
        assert!(matches!(
            build_loop_graph(&sccs, &[(1, 2), (2, 3)], unit_info),
            Err(BuildError::Validation {
                index: Some(_),
                source: ValidationError::DanglingLink { .. }
            })
        ));
        // duplicate link
        assert!(matches!(
            build_loop_graph(&sccs, &[(1, 2), (1, 2)], unit_info),
            Err(BuildError::Validation {
                index: Some(_),
                source: ValidationError::DuplicateLink { .. }
            })
        ));
    }
}
