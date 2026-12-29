# Tâche {{TASK_ID}} — baseline perf de `topological_order` (AVANT modification)

Tu travailles dans un worktree Git dédié (branche `agent/batch-{{TASK_ID}}`) du
dépôt mirt-core (bibliothèque Rust de multitarbres/DAG, MSRV 1.89, SemVer
strict, workflow MR uniquement). Mission strictement locale : ne push rien,
ne commit rien (l'orchestrateur commit pour revue humaine), n'accède à aucun
secret, n'envoie rien sur le réseau.

## Contexte

`Graph::topological_order` (src/model.rs, algorithme de Kahn) trie sa file avec
`queue.sort_unstable()` PUIS émet avec `queue.pop()` à chaque itération de la
boucle while : le tri est refait à chaque tour (coût super-linéaire sur graphe
large) et le `pop()` émet le plus grand id d'abord (tie-break descendant),
alors que la rustdoc promet « ties broken by ascending id. O(V + E) ».

## Mission

1. Crée le fichier `examples/bench_topological_order.rs` avec EXACTEMENT le
   source ci-dessous (déjà compilé et testé par l'orchestrateur) :

```rust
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
```

2. Compile : `cargo build --release --example bench_topological_order`.
3. Protocole de mesure (binaire release) :
   - pour chaque shape `antichain`, `chain`, `random` et chaque n dans
     `500 1000 2000 4000` : 3 exécutions de
     `./target/release/examples/bench_topological_order <shape> <n> 5` ;
     relève `per_call`, `first5`, `acc`, `valid` ;
   - reproductibilité process-level avec hyperfine (installé,
     `/usr/bin/hyperfine`) :
     `hyperfine -w 2 -r 3 --export-json /tmp/topo-avant-antichain.json './target/release/examples/bench_topological_order antichain 2000 20'`
     et idem avec `chain 50000 5` (export `/tmp/topo-avant-chain.json`).
4. Vérifie `cargo clippy --all-targets -- -D warnings` (le fichier example
   porte son propre `#![allow(clippy::unwrap_used)]`).

## Réponse finale (français) = rapport de baseline

- Tableau shape × n → `per_call` médian (sur les 3 runs) ;
- `first5`, `acc`, `valid` par shape (valeurs de référence pour la
  non-régression après modification) ;
- résultats hyperfine (mean ± stddev) ;
- tes constats sur l'ordre d'émission observé (sur `antichain`, `first5`
  décroissant est attendu avec le code actuel) et sur le scaling
  (antichain super-linéaire vs chain linéaire attendu).

## Contraintes strictes

- Ne crée/modifie QUE `examples/bench_topological_order.rs`. Ne touche ni à
  src/, ni tests/, ni Cargo.toml, ni .vibe/.
- N'ajoute aucune dépendance.
- Si une commande échoue, itère en corrigeant TON fichier example ; si le
  blocage vient de src/, signale-le dans ta réponse sans modifier src/.
