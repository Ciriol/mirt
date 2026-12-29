# Docs — entrées « cas d'usage réels » dans docs/domaines.md — {{TARGET}}

Contexte : tu es l'agent docs de mirt-core (conventions AGENTS.md dans tes instructions). Mode write, worktree dédié sur branche `agent/batch-docs-domaines-usecases`. Lance cette tâche APRÈS les lots ex-ga-lineage et ex-loop-export.

## Mission

Ajouter deux lignes au tableau « Domain Map » de `docs/domaines.md` **et** `docs/domaines.fr.md` (synchro EN/FR stricte), plus une entrée dans « Suggested Next Import Targets » si pertinent :

1. **Algorithmes génétiques** — lignée de population → `Dag` (crossover = diamant), `PayloadNode<Genome>` ; algorithmes utiles : `max_antichain` (évaluation parallèle), `lowest_common_ancestors`, `dag_longest_path_weighted`, `immediate_dominators`, `betweenness_centrality`. Exemple : `examples/ga_lineage.rs`.
2. **Analyse de code / scheduling cluster** — CFG → condensation SCC (petgraph) → DAG de boucles dans mirt (`Dag` + `PayloadNode<LoopInfo>` + poids FLOPs) ; indépendants = antichaîne (`max_antichain`), vagues = `min_chain_cover`, chemin critique = `dag_longest_path_weighted`, goulots = `immediate_dominators`. Noter que le CFG cyclique passe par petgraph d'abord (design mirt). Exemple : `examples/loop_export.rs`.

## Consignes

- Ne modifie que `docs/domaines.md` et `docs/domaines.fr.md` ; style et colonnes du tableau existants ; liens relatifs vers les exemples.
- Ne committe rien, ne push rien. Ne lis aucune clé API.
- Livrable : résumé en français dans ta réponse finale (lignes ajoutées EN/FR, vérifications de liens).
