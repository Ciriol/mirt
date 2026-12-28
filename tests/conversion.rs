//! Integration tests for mapped petgraph/mirt conversions and projections.

#![cfg(feature = "petgraph-compat")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use mirt_core::{
    BuildError, ConstraintClass, ConversionError, Dag, Graph, IdMap, Multitree, Node, NodeData,
    Projection, ValidationError, classify_raw_structure, from_petgraph, project_petgraph,
    to_petgraph,
};

type Petgraph = petgraph::Graph<Node, i32>;
type MirtDag = Graph<Dag, Node, i32, i64>;
type MirtProjection = Projection<Dag, Node, i32, i64>;

fn add_node(graph: &mut Petgraph, id: i64) -> NodeIndex {
    graph.add_node(Node::new(id, format!("n{id}")))
}

fn diamond_graph() -> (Petgraph, [NodeIndex; 4]) {
    let mut graph = Petgraph::new();
    let a = add_node(&mut graph, 10);
    let b = add_node(&mut graph, 20);
    let c = add_node(&mut graph, 30);
    let d = add_node(&mut graph, 40);
    graph.add_edge(a, b, 1);
    graph.add_edge(a, c, 2);
    graph.add_edge(b, d, 3);
    graph.add_edge(c, d, 4);
    (graph, [a, b, c, d])
}

fn cyclic_graph() -> (Petgraph, [NodeIndex; 4]) {
    let mut graph = Petgraph::new();
    let a = add_node(&mut graph, 10);
    let b = add_node(&mut graph, 20);
    let c = add_node(&mut graph, 30);
    let d = add_node(&mut graph, 40);
    graph.add_edge(a, b, 1);
    graph.add_edge(b, c, 2);
    graph.add_edge(c, d, 3);
    graph.add_edge(d, b, 4);
    graph.add_edge(a, d, 5);
    (graph, [a, b, c, d])
}

fn petgraph_edges(graph: &Petgraph) -> Vec<(i64, i64, i32)> {
    let mut edges: Vec<(i64, i64, i32)> = graph
        .edge_references()
        .map(|edge| {
            (
                graph.node_weight(edge.source()).unwrap().id(),
                graph.node_weight(edge.target()).unwrap().id(),
                *edge.weight(),
            )
        })
        .collect();
    edges.sort_unstable();
    edges
}

fn mirt_edges(graph: &MirtDag) -> Vec<(i64, i64, i32)> {
    let mut edges: Vec<(i64, i64, i32)> = graph
        .weights()
        .iter()
        .map(|(&(origin, destination), weight)| (origin, destination, *weight))
        .collect();
    edges.sort_unstable();
    edges
}

#[test]
fn from_petgraph_preserves_ids_weights_and_mapping() {
    let (mut petgraph, [a, b, c, d]) = diamond_graph();
    // Payload adjacency is not the source of truth during conversion.
    petgraph.node_weight_mut(a).unwrap().add_child(999);
    petgraph.node_weight_mut(b).unwrap().add_parent(999);

    let (graph, map): (MirtDag, IdMap<i64>) = from_petgraph(&petgraph).unwrap();

    assert_eq!(graph.all_ids(), vec![10, 20, 30, 40]);
    assert_eq!(graph.validate_global(), Ok(()));
    assert!(!graph.get(10).unwrap().children().contains(&999));
    assert!(!graph.get(20).unwrap().parents().contains(&999));
    assert_eq!(map.len(), 4);
    assert!(!map.is_empty());
    assert_eq!(
        map.iter().collect::<Vec<_>>(),
        vec![(a, 10), (b, 20), (c, 30), (d, 40)]
    );
    for (index, id) in [(a, 10), (b, 20), (c, 30), (d, 40)] {
        assert_eq!(map.mirt_id(index), Some(id));
        assert_eq!(map.petgraph_index(id), Some(index));
    }
    assert_eq!(
        mirt_edges(&graph),
        vec![(10, 20, 1), (10, 30, 2), (20, 40, 3), (30, 40, 4)]
    );
}

#[test]
fn petgraph_mirt_roundtrip_preserves_structure_and_weights() {
    let (petgraph, _) = diamond_graph();
    let (original, _): (MirtDag, IdMap<i64>) = from_petgraph(&petgraph).unwrap();

    let (converted, map) = to_petgraph(&original).unwrap();
    assert_eq!(map.len(), 4);
    assert_eq!(petgraph_edges(&converted), mirt_edges(&original));
    for id in original.all_ids() {
        let index = map.petgraph_index(id).unwrap();
        assert_eq!(map.mirt_id(index), Some(id));
    }

    let (roundtrip, _): (MirtDag, IdMap<i64>) = from_petgraph(&converted).unwrap();
    assert_eq!(roundtrip.all_ids(), original.all_ids());
    assert_eq!(mirt_edges(&roundtrip), mirt_edges(&original));
    assert_eq!(roundtrip.canonical_hash(), original.canonical_hash());
    assert_eq!(roundtrip.validate_global(), Ok(()));
    for (id, payload) in original.nodes() {
        assert_eq!(roundtrip.get(*id).unwrap().name, payload.name);
    }
}

#[test]
fn from_petgraph_enforces_the_requested_constraints() {
    let (petgraph, _) = diamond_graph();
    let error = from_petgraph::<Multitree, Node, i32, i64>(&petgraph).unwrap_err();
    assert!(matches!(
        error,
        ConversionError::Build(BuildError::Validation {
            source: ValidationError::Diamond { .. },
            ..
        })
    ));

    let (graph, _): (MirtDag, IdMap<i64>) = from_petgraph(&petgraph).unwrap();
    assert_eq!(graph.all_ids().len(), 4);
}

#[test]
fn from_petgraph_rejects_cycles() {
    let (petgraph, _) = cyclic_graph();
    let error = from_petgraph::<Dag, Node, i32, i64>(&petgraph).unwrap_err();
    assert!(matches!(
        error,
        ConversionError::Build(BuildError::Validation {
            source: ValidationError::Cycle { .. },
            ..
        })
    ));
}

#[test]
fn from_petgraph_rejects_parallel_edges() {
    let mut petgraph = Petgraph::new();
    let a = add_node(&mut petgraph, 1);
    let b = add_node(&mut petgraph, 2);
    petgraph.add_edge(a, b, 10);
    petgraph.add_edge(a, b, 20);

    // Classification is tolerant and deduplicates; conversion is fail-closed.
    assert_eq!(
        classify_raw_structure(&[1, 2], &[(1, 2), (1, 2)]),
        ConstraintClass::Multitree
    );
    let error = from_petgraph::<Dag, Node, i32, i64>(&petgraph).unwrap_err();
    assert!(matches!(
        error,
        ConversionError::Build(BuildError::Validation {
            source: ValidationError::DuplicateLink { from: 1, to: 2 },
            ..
        })
    ));
}

#[test]
fn from_petgraph_rejects_duplicate_payload_ids() {
    let mut petgraph = Petgraph::new();
    petgraph.add_node(Node::new(7, "first"));
    petgraph.add_node(Node::new(7, "second"));

    let error = from_petgraph::<Dag, Node, i32, i64>(&petgraph).unwrap_err();
    assert!(matches!(
        error,
        ConversionError::Build(BuildError::DuplicateNodeId { id: 7, .. })
    ));
}

#[test]
fn projection_returns_mapping_and_all_crossing_edges() {
    let (petgraph, [a, b, c, d]) = cyclic_graph();
    // Duplicate keep entries are deduplicated. The full graph is cyclic, but
    // the induced {a, b} projection is acyclic.
    let projection: MirtProjection = project_petgraph(&petgraph, &[a, b, a]).unwrap();

    assert_eq!(projection.graph.all_ids(), vec![10, 20]);
    assert_eq!(mirt_edges(&projection.graph), vec![(10, 20, 1)]);
    assert_eq!(projection.graph.validate_global(), Ok(()));
    assert_eq!(projection.id_map.len(), 2);
    assert_eq!(projection.id_map.mirt_id(a), Some(10));
    assert_eq!(projection.id_map.mirt_id(b), Some(20));
    assert_eq!(projection.id_map.mirt_id(c), None);
    assert_eq!(projection.id_map.mirt_id(d), None);

    let boundary: Vec<(NodeIndex, NodeIndex, i32)> = projection
        .boundary_edges
        .iter()
        .map(|edge| (edge.source, edge.target, edge.weight))
        .collect();
    // c -> d has two excluded endpoints and is intentionally omitted.
    assert_eq!(boundary, vec![(a, d, 5), (b, c, 2), (d, b, 4)]);
}

#[test]
fn empty_projection_has_no_mapping_or_boundary_edges() {
    let (petgraph, _) = cyclic_graph();
    let projection: MirtProjection = project_petgraph(&petgraph, &[]).unwrap();
    assert!(projection.graph.all_ids().is_empty());
    assert!(projection.id_map.is_empty());
    assert!(projection.boundary_edges.is_empty());
}

#[test]
fn projection_rejects_an_unknown_keep_index() {
    let (petgraph, _) = diamond_graph();
    let missing = NodeIndex::new(999);
    let error = project_petgraph::<Dag, Node, i32, i64>(&petgraph, &[missing]).unwrap_err();
    assert_eq!(error, ConversionError::UnknownNode(missing));
}

#[test]
fn to_petgraph_rejects_an_incoherent_mirt_graph() {
    let mut graph: MirtDag = Graph::new();
    graph.add_node(Node::new(1, "a"));
    graph.add_node(Node::new(2, "b"));
    graph.link_weighted(1, 2, 10).unwrap();
    graph.get_mut(2).unwrap().add_parent(99);

    let error = to_petgraph(&graph).unwrap_err();
    assert!(matches!(error, ConversionError::Validation(_)));
}

#[test]
fn to_petgraph_rejects_an_adjacency_link_without_weight() {
    let mut graph: MirtDag = Graph::new();
    graph.add_node(Node::new(1, "a"));
    graph.add_node(Node::new(2, "b"));
    graph.get_mut(1).unwrap().add_child(2);
    graph.get_mut(2).unwrap().add_parent(1);

    // Whole-graph validation now checks both weight directions: the
    // weightless link is refused with the structured error...
    assert_eq!(
        graph.validate_global(),
        Err(ValidationError::MissingWeight { from: 1, to: 2 })
    );
    // ...and conversion maps it to its own public variant (exact contract).
    let error = to_petgraph(&graph).unwrap_err();
    assert_eq!(
        error,
        ConversionError::MissingWeight {
            origin: 1,
            destination: 2,
        }
    );
}

#[test]
fn projection_ignores_cycles_entirely_outside_the_kept_region() {
    let (petgraph, [a, b, _, d]) = cyclic_graph();
    // The b -> c -> d -> b cycle has no kept endpoint.
    let projection: MirtProjection = project_petgraph(&petgraph, &[a]).unwrap();

    assert_eq!(projection.graph.all_ids(), vec![10]);
    assert!(mirt_edges(&projection.graph).is_empty());
    let boundary: Vec<(NodeIndex, NodeIndex, i32)> = projection
        .boundary_edges
        .iter()
        .map(|edge| (edge.source, edge.target, edge.weight))
        .collect();
    assert_eq!(boundary, vec![(a, b, 1), (a, d, 5)]);
}

#[test]
fn projection_enforces_constraints_only_on_induced_edges() {
    let (petgraph, [a, b, c, d]) = diamond_graph();
    let error =
        project_petgraph::<Multitree, Node, i32, i64>(&petgraph, &[a, b, c, d]).unwrap_err();
    assert!(matches!(
        error,
        ConversionError::Build(BuildError::Validation {
            source: ValidationError::Diamond { .. },
            ..
        })
    ));

    // Removing c and d removes the diamond, so strict constraints now pass.
    let strict: Projection<Multitree, Node, i32, i64> =
        project_petgraph(&petgraph, &[a, b]).unwrap();
    assert_eq!(strict.graph.all_ids(), vec![10, 20]);

    let relaxed: MirtProjection = project_petgraph(&petgraph, &[a, b, c, d]).unwrap();
    assert_eq!(relaxed.graph.all_ids().len(), 4);
}

#[test]
fn projection_rejects_a_kept_self_loop() {
    let mut petgraph = Petgraph::new();
    let a = add_node(&mut petgraph, 1);
    petgraph.add_edge(a, a, 5);

    let error = project_petgraph::<Dag, Node, i32, i64>(&petgraph, &[a]).unwrap_err();
    assert!(matches!(
        error,
        ConversionError::Build(BuildError::Validation {
            source: ValidationError::SelfLoop(1),
            ..
        })
    ));
}

#[test]
fn projection_preserves_crossing_multiplicity_and_omits_dropped_self_loops() {
    let mut petgraph = Petgraph::new();
    let a = add_node(&mut petgraph, 1);
    let b = add_node(&mut petgraph, 2);
    let c = add_node(&mut petgraph, 3);
    petgraph.add_edge(a, b, 10);
    petgraph.add_edge(a, b, 20);
    petgraph.add_edge(b, a, 30);
    petgraph.add_edge(b, b, 40); // dropped self-loop
    petgraph.add_edge(b, c, 50); // two dropped endpoints

    let projection: MirtProjection = project_petgraph(&petgraph, &[a]).unwrap();
    assert_eq!(projection.graph.all_ids(), vec![1]);
    assert!(mirt_edges(&projection.graph).is_empty());

    let mut boundary: Vec<(NodeIndex, NodeIndex, i32)> = projection
        .boundary_edges
        .iter()
        .map(|edge| (edge.source, edge.target, edge.weight))
        .collect();
    boundary
        .sort_unstable_by_key(|(source, target, weight)| (source.index(), target.index(), *weight));
    assert_eq!(boundary, vec![(a, b, 10), (a, b, 20), (b, a, 30)]);
}

#[test]
fn non_default_weights_and_u32_ids_are_supported() {
    #[derive(Debug, Clone)]
    struct NonDefaultWeight(i32);

    let mut petgraph: petgraph::Graph<Node<u32>, NonDefaultWeight> = petgraph::Graph::new();
    let a = petgraph.add_node(Node::new(1u32, "a"));
    let b = petgraph.add_node(Node::new(2u32, "b"));
    petgraph.add_edge(a, b, NonDefaultWeight(7));

    let (graph, map): (Graph<Dag, Node<u32>, NonDefaultWeight, u32>, IdMap<u32>) =
        from_petgraph(&petgraph).unwrap();
    assert_eq!(graph.edge_weight(1, 2).unwrap().0, 7);
    assert_eq!(map.mirt_id(a), Some(1u32));
    assert_eq!(map.petgraph_index(2), Some(b));

    let (roundtrip, _) = to_petgraph(&graph).unwrap();
    assert_eq!(roundtrip.edge_count(), 1);
    let edge = roundtrip.edge_references().next().unwrap();
    assert_eq!(edge.weight().0, 7);
}

#[test]
fn empty_graph_roundtrip_preserves_empty_mapping() {
    let petgraph = Petgraph::new();
    let (graph, map): (MirtDag, IdMap<i64>) = from_petgraph(&petgraph).unwrap();
    assert!(graph.all_ids().is_empty());
    assert!(map.is_empty());

    let (roundtrip, roundtrip_map) = to_petgraph(&graph).unwrap();
    assert_eq!(roundtrip.node_count(), 0);
    assert_eq!(roundtrip.edge_count(), 0);
    assert!(roundtrip_map.is_empty());
}
