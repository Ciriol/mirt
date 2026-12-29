# Docs — parité anglaise de docs/ et du notebook Binder (issue #82, point 4) — {{TARGET}}

Contexte : tu es l'agent docs de mirt-core (conventions AGENTS.md dans tes instructions). Mode write, worktree dédié sur branche `agent/batch-docs-en-parity`.

## Mission (issue #82)

Aujourd'hui docs/ est français-first (docs/README.md, docs/guide-demarrage.md, docs/architecture.md en FR ; l'anglais renvoie au README racine) et binder/exemples.ipynb est 100 % français. Objectif scoping MINIMAL mais utile :

1. Créer **`docs/en/`** avec a minima : `README.md` (index EN des docs), `quickstart.md` (traduction EN de guide-demarrage.md, essentielle), `architecture.md` (traduction EN de architecture.md). Traduction fidèle, termes techniques conservés ; ne traduis pas le reste de docs/ dans ce lot.
2. **Binder** : ajouter un `binder/README.md` en anglais présentant le notebook, et rendre `exemples.ipynb` utilisable en anglais (soit cellules EN, soit markdown bilingue FR/EN avec l'anglais en premier) — choisir l'option la moins lourde qui lève la barrière de langue, et la documenter.
3. Mettre à jour les liens : docs/README.md (FR) et README.md racine doivent pointer vers docs/en/ pour la version anglaise (cohérence des wikilinks relatifs).

## Consignes

- Ne touche pas au code Rust ; aucune doc rustdoc modifiée dans ce lot (lot D s'en occupe).
- Liens relatifs valides, markdown cohérent avec le style existant ; vérifie les ancres.
- Ne committe rien, ne push rien : modifications dans le working tree pour revue humaine. Ne lis aucune clé API.
- Livrable : résumé en français dans ta réponse finale (fichiers créés/modifiés, choix de scoping retenu pour le notebook, liens ajoutés, vérifications exécutées).
