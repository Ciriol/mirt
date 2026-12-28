# Audit documentation — mirt-core

Contexte : tu es le reviewer du projet mirt-core (voir tes instructions d'agent pour les conventions et le format de rapport attendu).

## Sujet de l'audit

{{TARGET}}

## Consignes

- Inventorie les items publics sans doc rustdoc ou avec une doc insuffisante : RUSTDOCFLAGS="-D warnings" cargo doc --no-deps, puis lecture du code concerned.
- Compare la documentation hors code avec le code réel : README.md, README.fr.md, CHANGELOG.md, docs/README.md, docs/roadmap.md — fonctionnalités annoncées mais absentes, API décrite différemment du code, exemples qui ne compilent plus, numéros de version incohérents.
- Vérifie que les exemples du README compilent (cargo build --examples ou extraction mentale rigoureuse, sans modifier de fichier).
- Pour chaque écart : fichier:ligne, citation de la doc, citation du code, correction proposée (texte prêt à appliquer).
- Classe chaque constat [BLOQUANT] / [MAJEUR] / [MINEUR] / [INFO].
- Ta livraison est le rapport dans ta réponse finale, en français. Ne modifie aucun fichier.
