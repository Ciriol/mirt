# Audit de généralisation — algorithmes de mirt-core

Contexte : tu es le reviewer du projet mirt-core (voir tes instructions d'agent pour les conventions et le format de rapport attendu). Cet audit alimente l'axe roadmap « généralisation maximale des concepts et algorithmes déjà en place ».

## Sujet de l'audit

{{TARGET}}

## Consignes

- Recense les algorithmes implémentés dans src/ (parcours, plus courts chemins, centralités, dominateurs, communauté, entropie, réduction transitive, projection, tri, conversion...).
- Cherche les duplications : même algorithme réimplémenté dans plusieurs modules, traversals réécrits à la main là où un helper existerait, spécialisations excessives (types concrêts là où un générique suffirait, features qui dupliquent du code).
- Cherche les occasions de généralisation fidèles à l'esprit du projet : Constraints purement structurelles + combinateurs opt-in pour les règles métier ; traits plutôt que duplication ; paramètres génériques plutôt que copie de code.
- Pour chaque opportunity : modules concernés, extrait de code, gain attendu (lignes supprimées, surface d'API réduite, cohérence), risque SemVer, effort estimé (S/M/L).
- Classe les recommandations par priorité et effort. Signale aussi les algorithms déjà bien généralisés (pour ne pas les retravailler).
- Ta livraison est le rapport dans ta réponse finale, en français. Ne modifie aucun fichier.
