# Harnais de benchmark cross-librairies

> 🇫🇷 **Français** · 🇬🇧 [English version](README.md)

Comparaisons hyperfine (wall-clock) de **mirt-core** contre d'autres
bibliothèques de graphes sur **graphes et workloads identiques**, pour que
chacun puisse inspecter la méthode et rejouer les mesures. Les résultats
publiés sont sur le wiki ([Benchmarks](https://github.com/Ciriol/mirt/wiki/Benchmarks),
sections « Comparaison cross-librairies ») ; ce répertoire est le harnais
reproductible derrière ces mesures.

## Fichiers

| Fichier | Rôle |
|---|---|
| `main.rs` | Binaire Rust : mirt (lien-par-lien validé), mirt-builder (`GraphBuilder` fail-closed), petgraph `StableGraph`, petgraph `Graph` vec |
| `rx_nx.py` | Miroir Python : rustworkx, networkx — même graphe, mêmes workloads, mêmes checksums |
| `README.md` / `README.fr.md` | cette description de méthode |

## Méthode

1. **Un graphe partagé pour toutes les bibliothèques.** Générateur
   déterministe (xorshift64, seed=42, n=1000 nœuds, arêtes forward `i<j`,
   poids entiers [1,100] ; densité `p` via `$DAGBENCH_P`, défaut 0.003 →
   1483 arêtes) implémenté **deux fois** — dans `main.rs` et dans
   `rx_nx.py` — et les deux sorties `emit-edges` doivent être
   **strictement identiques** (vérifier avec `diff`). La liste d'arêtes est
   écrite une fois dans un fichier puis **chargée une fois par process** :
   le coût de génération ne pollue jamais les boucles mesurées.
2. **Workloads identiques par bibliothèque** (30 reps par process) :
   `build30` (30 constructions from scratch), `build30_rev` (mêmes arêtes en
   ordre inverse), `fair30` (build + toposort + export ×30), `lp30` (build
   une fois + 30× plus long chemin global, coûts unitaires), `dij30` (build
   une fois + 30× dijkstra depuis le nœud 0, poids stockés), `rm30` (build
   une fois + 30× clone + suppression de 100 nœuds), `vg30` (mirt-only
   `validate_global` ×30).
3. **Checksums fonctionnels avant les temps.** Chaque mode imprime un
   checksum (comptes de nœuds, longueur/coût du plus long chemin, reachable et
   somme de distances dijkstra, nœuds restants après suppression). **Les
   checksums doivent correspondre entre bibliothèques** pour un graphe donné
   — ce n'est qu'alors que les temps wall sont comparables. Normalisation
   connue : rustworkx exclut le nœud source de son mapping dijkstra (le
   script ajoute +1) ; les formats d'export diffèrent par bibliothèque, donc
   les checksums `fair30` ne sont pas comparables entre libs (temps seuls).
4. **Mesure.** hyperfine `-N -w 2 -r 10` (wall time process entier + RSS pic,
   mesurés nativement par hyperfine v2). Les chiffres Python incluent
   ~30–40 ms de démarrage d'interpréteur par process — leurs coûts par
   opération réels sont plus proches de mirt que le wall ne le suggère.

## Lancement

```bash
# 1. build (petgraph est derrière la feature petgraph-compat)
cargo build --release --features petgraph-compat --example crosslib

# 2. générer la liste d'arêtes partagée (Rust et Python doivent concorder)
./target/release/examples/crosslib emit-edges > edges.txt
python3 examples/crosslib/rx_nx.py emit-edges > edges_py.txt
diff edges.txt edges_py.txt   # doit être identique
# variante dense (démo d'indépendance à l'ordre du builder) :
DAGBENCH_P=0.03 ./target/release/examples/crosslib emit-edges > edges_dense.txt

# 3. lancer les workloads — encapsuler avec hyperfine pour comparer
BIN=./target/release/examples/crosslib
hyperfine -N -w 2 -r 10 \
  "$BIN petgraph-vec build30 edges.txt" \
  "$BIN petgraph build30 edges.txt" \
  "$BIN mirt build30 edges.txt" \
  "$BIN mirt-builder build30 edges.txt"

# bibliothèques Python (venv avec rustworkx + networkx)
python3 -m venv /tmp/venv-rx && /tmp/venv-rx/bin/pip install rustworkx networkx
hyperfine -N -w 2 -r 10 \
  "/tmp/venv-rx/bin/python examples/crosslib/rx_nx.py rustworkx build30 edges.txt" \
  "/tmp/venv-rx/bin/python examples/crosslib/rx_nx.py networkx build30 edges.txt"

# 4. variante unchecked (mirt sans validation de contraintes) : target dir séparé
CARGO_TARGET_DIR=target/unchecked cargo build --release \
  --features "petgraph-compat unchecked" --example crosslib
./target/unchecked/release/examples/crosslib mirt build30 edges.txt
```

Bibliothèques : `mirt`, `mirt-builder`, `petgraph` (StableGraph),
`petgraph-vec`. Modes : `emit-edges`, `build30`, `build30_rev`, `fair30`,
`lp30`, `dij30`, `rm30` (mirt + petgraph-stable seulement — la suppression
dans un `Graph` vec décale les indices), `vg30` (mirt seulement). Fichier
d'arêtes : 3e argument, `$DAGBENCH_EDGES`, ou `./edges.txt`.

## Caveats (lire avant de citer des chiffres)

- **Machine bruitée** : la machine de référence (i7-4510U) dérive de ±15 %
  entre runs identiques ; les deltas < ~10 % ne sont pas fiables. Les ratios
  comptent plus que les temps absolus.
- **Démarrage Python** (~30–40 ms/process) inclus dans les walls
  rustworkx/networkx.
- **petgraph ne valide rien** : son build est une baseline d'insertion brute,
  pas une comparaison de garanties à garanties égales. Le coût du build
  validé de mirt (~0,7 µs/lien) est le prix de la vérification de
  contraintes ; le `GraphBuilder` échange la validation par lien contre un
  contrôle graphe entier fail-closed et est indépendant de l'ordre (voir les
  résultats graphe dense sur le wiki).
- Comparaisons inter-rounds : comparer les **coûts absolus mirt**, pas les
  ratios — les baselines petgraph dépendent du harnais (vec vs StableGraph,
  boucle d'insertion de nœuds).

## Licence

MIT (comme la crate).
