# Docs — structure du README et migrations (issue #82, points 2+3) — {{TARGET}}

Contexte : tu es l'agent docs de mirt-core (conventions AGENTS.md dans tes instructions). Mode write, worktree dédié sur branche `agent/batch-docs-readme-structure`.

## Mission (issue #82)

2. **Densité du README** : déplacer les notes de migration version par version (0.1.0 → 0.7.1, actuellement en inline dans README.md ~lignes 260-302, avec références internes « P0 MR 2 », « lots A+B ») vers CHANGELOG.md (ou un MIGRATION.md dédié si CHANGELOG est généré par git-cliff — vérifier cliff.toml d'abord) ; remplacer par un paragraphe court + lien. Réduire la liste Features du README en catégories de haut niveau avec lien vers docs.rs pour le catalogue complet.
3. **GraphBuilder en avant** : mettre `GraphBuilder` (construction par lot fail-closed) en tête de la section Getting Started / Performance du README, avec le chiffre ~35,8 µs/link de la validation stricte et le conseil batch vs incrémental.

## Consignes

- README.md (EN) et README.fr.md (FR) doivent rester STRICTEMENT synchronisés en structure et en contenu (AGENTS.md : tout changement user-facing met à jour les deux) ; ne touche pas au code.
- Si les migrations vont dans CHANGELOG.md : respecter le format existant (sections [X.Y.Z], généré/partiellement généré — lire cliff.toml et RELEASING.md avant).
- Vérifie chaque affirmation déplacée contre le code réel ; corrige au passage les incohérences factuelles rencontrées (signale-les).
- Ne committe rien, ne push rien : modifications dans le working tree pour revue humaine. Ne lis aucune clé API.
- Livrable : résumé en français dans ta réponse finale (fichiers touchés, structure retenue, écarts doc/code corrigés, commandes de vérification exécutées).
