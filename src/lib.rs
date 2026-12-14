//! # mirt-core — MIRT: **M**ultitree **I**s a **R**ecursive **T**ree
//!
//! A multitree is a DAG in which the subgraph reachable from any vertex induces
//! a tree — equivalently: no cycles, no "diamonds", and a unique directed path
//! between comparable nodes (Furnas & Zacks, CHI'94; Kirsh, CHI'94).
//!
//! This crate provides the in-memory model ([`model::Graph`]), the query /
//! manipulation / validation algorithms, a random multitree generator
//! ([`random`]) and date helpers ([`date`]). Storage, CLI and TUI live in the
//! `grit-rs` application, which builds on this library.
//!
//! Scientific references: `docs/references.md`.
//!
//! # Example
//!
//! ```
//! use mirt_core::model::{Graph, Node};
//!
//! let mut g: Graph = Graph::new();
//! g.add_node(Node::new(1, "root"));
//! g.add_node(Node::new(2, "child"));
//! g.link(1, 2).unwrap();
//! assert!(g.is_ancestor(1, 2));
//! ```

pub mod constraints;
pub mod date;
pub mod model;
pub mod random;
pub mod sort;

pub use constraints::{Constraints, Dag, Multitree, UniquePath};
pub use model::{Graph, LinkError, Node, NodeId, Status};
