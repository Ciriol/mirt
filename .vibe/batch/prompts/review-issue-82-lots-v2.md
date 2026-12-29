# Revue croisée des lots issue #82 avant MR — V2 allégée — {{LOTS}}

Contexte : tu es le reviewer du projet mirt-core (conventions AGENTS.md dans tes instructions). Mode READONLY. Une première tentative a stoppé sur turn_limit en rejouant toutes les suites de tests : **ne rejoue PAS les suites complètes** (les agents producteurs les ont déjà exécutées, rapports dans les runs/answer.md de chaque lot).

## Mission

Worktrees à relire (branches `agent/batch-<id>`, modifications non commitées) : {{WORKTREES}}

Pour chaque lot {{LOTS}} :

1. `git -C <worktree> status --porcelain` et `git -C <worktree> diff` — vérifie le périmètre (aucun fichier hors sujet), l'absence de commit/push, l'absence de secret.
2. Cohérence : synchro README.md/README.fr.md et CHANGELOG.md/CHANGELOG.fr.md (sections miroirs), rustdoc présent sur les nouveaux items publics, liens relatifs valides.
3. Vérifications CIBLÉES et rapides uniquement : `git diff --check` ; sur le seul worktree avec du code (feat-payload-node-v2) : `cargo check --all-features` + `cargo test --lib payload_node` (pas plus). Sur les lots docs : aucun build nécessaire.
4. Classe chaque constat [BLOQUANT] / [MAJEUR] / [MINEUR] / [INFO] avec fichier:ligne et correctif concret.

## Consignes

- Ne modifie aucun fichier, ne committe rien, ne push rien. Ne lis aucune clé API. Ne touche pas au vault.
- **LIVRABLE PRIORITAIRE** : écris ton rapport dans ta réponse finale EN PREMIER, en français, même si tu manques de tours ensuite : verdict par lot (GO / GO avec réserves / NO-GO pour MR), constats classifiés, points vérifiés sains.
