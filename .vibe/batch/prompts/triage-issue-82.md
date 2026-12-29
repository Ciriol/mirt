# Triage vérifié de l'issue #82 — {{ISSUE}}

Contexte : tu es le reviewer du projet mirt-core (conventions AGENTS.md dans tes instructions d'agent). Base de travail : {{BASE}}.

## Mission

L'issue #82 remonte 5 points « clarity, readability, perhaps be less ambitious ». Vérifie chacun CONTRE LE CODE RÉEL (pas contre l'issue) et produis un triage actionnable :

1. **PayloadNode<T>** : un wrapper générique implémentant `NodeData` existe-t-il déjà ? (chercher `PayloadNode`, blanket impls de `NodeData`) Sinon, évaluer la faisabilité : `NodeData` (src/model.rs ~ligne 140) exige id/set_id/parents/children/add_parent/add_child/remove_parent/remove_child/clear_links + hook `is_date_node` — un `PayloadNode<T, Ix>` avec adjacence interne est-il tenable sans casser `Node` (payload par défaut) ni la clôture transitive ?
2. **README dense** : les migrations version par version sont-elles bien en inline dans README.md (~lignes 260-302, avec références internes « P0 MR 2 », « lots A+B ») ? CHANGELOG.md / CHANGELOG.fr.md les hébergent-elles déjà ?
3. **GraphBuilder** : où apparaît-il dans README.md (getting started / performance) ? `Constraints::check_link` (src/constraints.rs) a-t-il une doc de complexité par impl (Multitree, Dag, DateRooted<C>) ?
4. **Parité EN** : docs/ est-il bien français-first (docs/README.md, docs/guide-demarrage.md en FR, anglais = README racine) ? binder/exemples.ipynb est-il 100 % français ?
5. **try_undirected** : le warning est-il présent dans le rustdoc crate-level de src/lib.rs (~lignes 23-24) ?

## Consignes

- Appuie chaque constat sur un extrait précis (fichier:ligne) ; exécute des commandes en lecture seule si besoin (rg, cargo doc).
- Pour chaque point, classe : DÉJÀ FAIT / DOCS / FEATURE, avec sizing S/M/L, fichiers concernés, risques (SemVer, MSRV 1.89, synchro README.md/README.fr.md obligatoire).
- Propose un ordre de traitement et un découpage en lots batch (readonly vs write).
- Ne modifie aucun fichier. Ta livraison est le rapport dans ta réponse finale, en français.
