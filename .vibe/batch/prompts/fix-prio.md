# Tâche {{TASK_ID}} — corriger les constats {{PRIORITE}} du lot 20 agents (protocole : tests de repro → perfs avant → modif → tests → perfs après)

Tu travailles dans un worktree Git dédié (branche `agent/batch-{{TASK_ID}}`) du dépôt
mirt-core (bibliothèque Rust de multitarbres/DAG, MSRV 1.89, SemVer strict, dépôt :
{{REPO_ROOT}}). Mission strictement locale : **ne commit rien, ne push rien, n'ouvre
aucune MR** (le mainteneur relit le worktree et ouvre la MR lui-même), aucun secret,
pas de réseau, et **ne touche pas au vault clin** (`~/Documents/Vaults-clin`) —
l'orchestrateur consolide les notes vault lui-même.

Conventions AGENTS.md à respecter impérativement : pas de `unwrap()`/`expect()` hors
tests (`clippy::unwrap_used = deny`), docs rustdoc obligatoires sur tout item public
modifié, tests unitaires dans `src/` ou intégration dans `tests/`, pas de dépendance
nouvelle, pas de breaking change (SemVer strict) sans entrée CHANGELOG, build MSRV 1.89
intact, `cargo fmt`.

## Source des constats

Rapport de revue complet (à lire EN ENTIER avant toute modification) :
{{REPORT}}

Constats à traiter (résumé — le détail, les preuves et les correctifs proposés sont dans
le rapport) : {{CONSTATS}}

## Périmètre STRICT

{{PERIMETRE}}

Tout fichier hors de ce périmètre est interdit. Si un constat exige de sortir du
périmètre, signale-le dans la réponse finale SANS élargir toi-même.

## Protocole obligatoire (dans cet ordre, chaque étape documentée dans la réponse finale)

1. **Reproduction (tests avant)** : pour CHAQUE constat, écris un test qui ÉCHOUE sur le
   code actuel (test d'intégration dans `tests/` ou unitaire dans le module, selon les
   conventions locales ; pour un panic, un test `#[should_panic]` ne suffit pas — il faut
   un test qui montre le comportement fautif actuel puis le bon comportement attendu,
   ou une sonde hors dépôt en path-dependency). Exécute ces tests, constate et consigne
   l'échec/la valeur fautive.
2. **Perfs AVANT** : {{PERF_AVANT}}
3. **Modification** : fix minimal et fail-closed (ce dépôt est fail-closed par contrat :
   aucune perte/saturation silencieuse, aucun panic atteignable hors tests). Mets à
   jour la rustdoc si le contrat ou la complexité change. Ajoute les entrées
   `[Unreleased]` dans `CHANGELOG.md` **et** `CHANGELOG.fr.md` (EN + FR, même contenu).
4. **Tests APRÈS** (tous doivent passer) :
   - `cargo test --all-features`
   - `cargo fmt --check`
   - `cargo clippy --all-targets --all-features -- -D warnings`
   - `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`
   - `cargo +1.89.0 test --all-features` (MSRV 1.89)
5. **Perfs APRÈS** : {{PERF_APRES}}

## Réponse finale (en français)

- Diff résumé (fichiers/lignes modifiés, hors tests et CHANGELOG) ;
- pour chaque constat : le test de repro, sa valeur/résultat AVANT (échec constaté) et
  APRÈS (pass) ;
- résultat de CHAQUE commande de vérification ci-dessus (copie du verdict) ;
- si perfs : tableau avant/après (médianes criterion ou per_call de l'exemple) avec
  variation en % et le critère de non-régression (< 5 %) ;
- entrées CHANGELOG ajoutées ;
- tout point de contrat que tu estimes devoir arbitrer (signale-le, ne l'élargis pas).
