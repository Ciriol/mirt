# Feature — PayloadNode<T> générique, REPRISE du WIP (issue #82, point 1) — {{TARGET}}

Contexte : tu es l'agent refactor de mirt-core (conventions AGENTS.md dans tes instructions). Mode write, worktree dédié sur branche `agent/batch-feat-payload-node-v2`.

## Mission

Une première tentative (`feat-payload-node`, stoppée sur turn_limit) a laissé un **WIP non commité** dans le worktree `{{WIP_WORKTREE}}` (branche `agent/batch-feat-payload-node`) : `PayloadNode<T, Ix>` dans src/model.rs (+288 l.), tests dans tests/generic_payload.rs, entrées CHANGELOG.md/CHANGELOG.fr.md, README.md/README.fr.md, retouche src/lib.rs. Ce WIP **compile** (`cargo check --all-features` vert).

1. Récupère ce WIP : `git -C {{WIP_WORKTREE}} diff > /tmp/wip.patch` puis applique-le dans ton worktree (`git apply /tmp/wip.patch`), ou recopie les fichiers concernés. Adapte si besoin.
2. Termine le travail : tests unitaires/integration cohérents, `cargo fmt`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-features` (et sans features), `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` — tous verts, corrige ce qui bloque.
3. Vérifie la cohérence CHANGELOG.md/CHANGELOG.fr.md et README.md/README.fr.md (synchro stricte), rustdoc EN sur tout item public ajouté.

## Contraintes strictes

- **Ne touche PAS au vault** (`~/Documents/Vaults-clin/`) ni à aucun fichier hors périmètre (src/model.rs, src/lib.rs, tests/, CHANGELOG*.md, README*.md) — la tentative précédente a perdu des tours là-dessus.
- Pas de dépendance nouvelle, pas de unwrap()/expect() hors tests, MSRV 1.89, SemVer MINOR (pas de breaking).
- Ne committe rien, ne push rien : modifications dans le working tree pour revue humaine. Ne lis aucune clé API.
- Livrable : résumé en français dans ta réponse finale (ce qui a été repris du WIP, corrections faites, commandes exécutées + résultats, points de vigilance).
