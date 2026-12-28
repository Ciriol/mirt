# Audit CI / supply-chain — mirt-core

Contexte : tu es le reviewer du projet mirt-core (voir tes instructions d'agent pour les conventions et le format de rapport attendu).

## Sujet de l'audit

{{TARGET}}

## Consignes

- Passe en revue les workflows GitHub Actions (.github/workflows/*.yml) : déclencheurs, permissions (contents: read par défaut ?), pinned des actions (SHA vs tags), secrets exposés, jobs redondants ou manquants.
- Vérifie deny.toml (licenses, bans, advisories documentés) et Cargo.toml (dependencies vs dev-dependencies, features, MSRV 1.89, dépendances inutiles ou à risque).
- Vérifie la cohérence avec la CI documentée dans AGENTS.md : fmt, clippy -D warnings, test (3 configurations de features), doc, MSRV, deny, audit, semver-checks, couverture, release dry-run.
- Cherche les trous de sécurité classiques : injection de commande via inputs de workflow, pull_request_target dangereux, artifacts persistants, tokens trop larges.
- Lance cargo deny check et cargo audit si utile (lecture seule).
- Classe chaque constat [BLOQUANT] / [MAJEUR] / [MINEUR] / [INFO] avec fichier:ligne et correctif concret.
- Ta livraison est le rapport dans ta réponse finale, en français. Ne modifie aucun fichier.
