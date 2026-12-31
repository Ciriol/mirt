# Baseline criterion — série de 51 benchs (PR #169)

- **Date** : 2026-12-31 16:40 UTC
- **Commit** : `bb1f409` (branche `agent/test-bench-series-a2`, master `6f3161c` + port série)
- **Toolchain** : rustc 1.101.0
- **Machine** : 16 cœurs, load < 1 pendant les runs (machine calme vérifiée)
- **Protocole** : 3 groupes séquentiels, `--warm-up-time 1 --measurement-time 3 --sample-size 10`,
  features `node-link-json,graphml` ; filtres criterion `multitree n=`, `dag n=`,
  puis alternance des noms hot paths. Journal brut : `baseline-raw.log` (local).
- **Valeur** : estimation centrale criterion (colonne du milieu de `time: [low mid high]`).

| Bench | Médiane |
|---|---|
| `canonical_hash (dag n=100 p=0.02)` | 1.1254 ms |
| `canonical_hash (dag n=100 p=0.1)` | 3.3545 ms |
| `canonical_hash (multitree n=100 p=0.02)` | 1.0105 ms |
| `canonical_hash (multitree n=100 p=0.1)` | 1.6182 ms |
| `canonical_hash_fast (multitree n=100 p=0.02)` | 25.570 µs |
| `canonical_hash_fast (multitree n=100 p=0.1)` | 34.204 µs |
| `dfs_sequence_hash (multitree n=100 p=0.02)` | 35.028 µs |
| `dfs_sequence_hash (multitree n=100 p=0.1)` | 45.109 µs |
| `canonical_hash (dag n=500 p=0.02)` | 86.159 ms |
| `canonical_hash (dag n=500 p=0.1)` | 300.73 ms |
| `canonical_hash (multitree n=500 p=0.02)` | 51.457 ms |
| `canonical_hash (multitree n=500 p=0.1)` | 48.327 ms |
| `canonical_hash_fast (multitree n=500 p=0.02)` | 218.85 µs |
| `canonical_hash_fast (multitree n=500 p=0.1)` | 221.80 µs |
| `dfs_sequence_hash (multitree n=500 p=0.02)` | 313.66 µs |
| `dfs_sequence_hash (multitree n=500 p=0.1)` | 366.52 µs |
| `canonical_hash (dag n=1000 p=0.02)` | 584.19 ms |
| `canonical_hash (dag n=1000 p=0.1)` | 2.2209 s |
| `canonical_hash (multitree n=1000 p=0.02)` | 228.84 ms |
| `canonical_hash (multitree n=1000 p=0.1)` | 188.21 ms |
| `canonical_hash_fast (multitree n=1000 p=0.02)` | 487.78 µs |
| `canonical_hash_fast (multitree n=1000 p=0.1)` | 442.28 µs |
| `dfs_sequence_hash (multitree n=1000 p=0.02)` | 711.32 µs |
| `dfs_sequence_hash (multitree n=1000 p=0.1)` | 762.35 µs |
| `canonical_hash (dag n=2000 p=0.02)` | 4.3249 s |
| `canonical_hash (dag n=2000 p=0.1)` | 17.343 s |
| `canonical_hash (multitree n=2000 p=0.02)` | 962.56 ms |
| `canonical_hash (multitree n=2000 p=0.1)` | 759.89 ms |
| `canonical_hash_fast (multitree n=2000 p=0.02)` | 1.0495 ms |
| `canonical_hash_fast (multitree n=2000 p=0.1)` | 854.53 µs |
| `dfs_sequence_hash (multitree n=2000 p=0.02)` | 1.7204 ms |
| `dfs_sequence_hash (multitree n=2000 p=0.1)` | 1.7326 ms |
| `louvain_communities (n=100 seed=1)` | 306.21 µs |
| `modularity (n=100 seed=1, louvain partition)` | 54.368 µs |
| `random_walk_entropy_rate (n=100, iterations=200)` | 1.1218 ms |
| `betweenness_centrality (n=200)` | 353.54 µs |
| `closeness_centrality (n=200)` | 145.86 µs |
| `harmonic_centrality (n=200)` | 158.15 µs |
| `astar (n=500 weighted DAG, zero h)` | 131.91 µs |
| `betweenness_centrality (n=500)` | 1.7517 ms |
| `closeness_centrality (n=500)` | 728.60 µs |
| `dag_longest_path (n=500 weighted DAG)` | 403.62 µs |
| `dijkstra (n=500 weighted DAG)` | 130.18 µs |
| `harmonic_centrality (n=500)` | 810.12 µs |
| `ancestor_ids (n=1000)` | 2.4338 µs |
| `descendant_ids (n=1000)` | 52.299 ns |
| `in_degree_entropy (n=1000)` | 68.590 µs |
| `out_degree_entropy (n=1000)` | 29.290 µs |
| `topological_order (n=1000 multitree)` | 106.14 µs |
| `topological_order (n=5000 dag)` | 3.3088 ms |
| `natural_cmp sort (n=10000 strings)` | 10.278 ms |

## Commandes exactes

```bash
cargo bench --bench bench --features node-link-json,graphml -- \
  --warm-up-time 1 --measurement-time 3 --sample-size 10 "multitree n="
cargo bench --bench bench --features node-link-json,graphml -- \
  --warm-up-time 1 --measurement-time 3 --sample-size 10 "dag n="
cargo bench --bench bench --features node-link-json,graphml -- \
  --warm-up-time 1 --measurement-time 3 --sample-size 10 '<alternance hot paths>'
```

⚠️ Le setup (génération des graphes en cache: multitree n=2000, dag n=5000)
coûte à chaque démarrage de `cargo bench` — prévoir plusieurs minutes
avant les premières mesures.
