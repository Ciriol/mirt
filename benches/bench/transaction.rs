//! Phase 3: transaction (clone-on-write MVP) overhead vs direct execution.
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;

/// Phase 3: transaction (clone-on-write MVP) overhead vs direct execution.
/// Run: `cargo bench --bench bench -- transaction`.
pub fn bench_transaction(c: &mut Criterion) {
    use criterion::BatchSize;
    use mirt_core::Dag;
    use std::sync::OnceLock;

    fn chain1000() -> &'static mirt_core::model::Graph<Dag, Node, (), i64> {
        static G: OnceLock<mirt_core::model::Graph<Dag, Node, (), i64>> = OnceLock::new();
        G.get_or_init(|| {
            let mut g: mirt_core::model::Graph<Dag> = mirt_core::model::Graph::new();
            for id in 1..=1000i64 {
                g.add_node(Node::new(id, format!("n{id}")));
            }
            for id in 1..1000i64 {
                g.link(id, id + 1).expect("chain link ok");
            }
            g
        })
    }

    /// Skip links (i, i+2) for odd i: absent from a pure chain, valid under
    /// Dag (forward ids, no cycle).
    fn skip_links() -> &'static Vec<(i64, i64)> {
        static L: OnceLock<Vec<(i64, i64)>> = OnceLock::new();
        L.get_or_init(|| (1..998i64).step_by(2).map(|i| (i, i + 2)).collect())
    }

    // Direct execution on a pre-existing graph (setup clone untimed).
    c.bench_function("transaction: direct 100 links (chain n=1000)", |b| {
        b.iter_batched(
            || chain1000().clone(),
            |mut g| {
                for &(o, d) in skip_links().iter().take(100) {
                    g.link(o, d).expect("skip link ok");
                }
                g
            },
            BatchSize::SmallInput,
        )
    });

    // Same ops through clone-on-write: the internal clone is the MVP cost.
    c.bench_function("transaction: tx 100 links + commit (chain n=1000)", |b| {
        b.iter_batched(
            || chain1000().clone(),
            |mut g| {
                {
                    let mut tx = g.transaction();
                    for &(o, d) in skip_links().iter().take(100) {
                        tx.link(o, d).expect("skip link ok");
                    }
                    tx.commit();
                }
                g
            },
            BatchSize::SmallInput,
        )
    });

    // Commit-only: the pure clone cost of the MVP.
    c.bench_function("transaction: commit only (clone cost, chain n=1000)", |b| {
        b.iter_batched(
            || chain1000().clone(),
            |mut g| {
                let tx = g.transaction();
                tx.commit();
                g
            },
            BatchSize::SmallInput,
        )
    });
}
