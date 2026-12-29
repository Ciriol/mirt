# Revue croisée des lots cas d'usage — {{WORKTREES}}

Contexte : tu es le reviewer du projet mirt-core (conventions AGENTS.md dans tes instructions). Mode READONLY. Lance cette tâche EN DERNIER, une fois les lots write terminés.

## Mission

Relis les worktrees des lots `ex-ga-lineage`, `ex-loop-export`, `docs-domaines-usecases` (branches `agent/batch-<id>`, modifications non commitées) sous {{WORKTREES}} :

1. Périmètre (aucun fichier hors sujet), aucun commit/push, aucun secret, `git diff --check`.
2. Qualité : exemples qui compilent et tournent (`cargo build --examples --all-features`, `cargo run --example <nom>` déterministe), tests présents (`cargo test --examples --all-features`), `cargo clippy --all-targets --all-features -- -D warnings`, `cargo fmt --check`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`. **Ne rejoue PAS toutes les suites** — vérifications ciblées seulement.
3. Cohérence : `examples/demos/mod.rs` enregistre bien les nouveaux modules ; docs/domaines.md et domaines.fr.md synchronisés ; README non modifié par ces lots.
4. Classe chaque constat [BLOQUANT] / [MAJEUR] / [MINEUR] / [INFO] avec fichier:ligne et correctif concret.

## Consignes

- Ne modifie aucun fichier, ne committe rien, ne push rien. Ne lis aucune clé API. Ne touche pas au vault.
- LIVRABLE PRIORITAIRE : rapport dans ta réponse finale EN PREMIER, en français : verdict par lot (GO / GO avec réserves / NO-GO pour MR), constats classifiés, points vérifiés sains.
