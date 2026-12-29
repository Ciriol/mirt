//! Bench de référence pour `Graph::topological_order` (algorithme de Kahn).
//!
//! Usage : `bench_topological_order <shape> <n> [reps]`
//! - shapes : `antichain` (aucun lien, toutes racines — pire cas pour un
//!   re-tri à chaque itération), `chain` (liens i -> i+1), `random` (DAG
//!   aléatoire seedé xorshift64, arêtes i<j, densité ~0,5 %).
//! - imprime `per_call` (temps moyen par appel), `first5` (5 premiers ids
//!   émis), `acc` (checksum SENSIBLE À L'ORDRE : Σ (position+1)×(id+1)) et
//!   `valid` (chaque nœud précède chacun de ses enfants dans le résultat).
//!
//! Sert de référence avant/après pour toute modification de l'algorithme :
//! `first5`/`acc` détectent un changement d'ordre d'émission, `valid`
//! garantit que le résultat reste un ordre topologique correct.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::time::Instant;

use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, Node};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let shape = args[1].as_str();
    let n: usize = args[2].parse().unwrap();
    let reps: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);

    let mut g: Graph<Dag, Node, ()> = Graph::new();
    for id in 0..n {
        g.add_node(Node::new(id as i64, "x"));
    }
    match shape {
        "antichain" => {}
        "chain" => {
            for id in 0..n - 1 {
                g.link(id as i64, (id + 1) as i64).unwrap();
            }
        }
        "random" => {
            let mut s = 0x9E3779B97F4A7C15u64;
            let mut next = move || {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                s
            };
            for i in 0..n {
                for j in (i + 1)..n {
                    if next() % 200 == 0 {
                        // i < j : impossible de créer un cycle, Dag accepte.
                        let _ = g.link(i as i64, j as i64);
                    }
                }
            }
        }
        _ => panic!("shape inconnue : {shape}"),
    }

    let t0 = Instant::now();
    let mut acc = 0u64;
    let mut first5: Vec<i64> = Vec::new();
    let mut valid = true;
    for r in 0..reps {
        let out = g.topological_order();
        if r == 0 {
            first5 = out.iter().take(5).copied().collect();
            let mut pos: HashMap<i64, usize> = HashMap::with_capacity(out.len());
            for (i, &x) in out.iter().enumerate() {
                pos.insert(x, i);
            }
            for &x in &out {
                if let Some(node) = g.get(x) {
                    for &c in node.children() {
                        match (pos.get(&x), pos.get(&c)) {
                            (Some(px), Some(pc)) if px < pc => {}
                            _ => valid = false,
                        }
                    }
                }
            }
        }
        acc += out
            .iter()
            .enumerate()
            .map(|(i, &x)| (i as u64 + 1).wrapping_mul(x as u64 + 1))
            .sum::<u64>();
    }
    let el = t0.elapsed();
    println!(
        "shape={shape} n={n} reps={reps} total={el:?} per_call={:?} first5={first5:?} acc={acc} valid={valid}",
        el / reps as u32
    );
}
