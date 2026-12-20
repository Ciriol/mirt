# Publier une version de mirt-core

🇫🇷 **Français** · 🇬🇧 [English version](RELEASING.md)

Process de release pour mirt-core. À suivre dans l'ordre.

## 1. Préparer la release

```bash
# Vérifier que tout est vert
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
cargo deny check
cargo audit

# Mêmes checks, outils locaux (installés via cargo-binstall, voir AGENTS.md) :
cargo nextest run --all-features
cargo semver-checks check-release --baseline-version <version-précédente>
cargo llvm-cov --no-report nextest --all-features

# Aperçu de la section CHANGELOG à venir (git-cliff, config cliff.toml) :
git cliff --unreleased

# Mettre à jour la version dans Cargo.toml
# Éditer manuellement : version = "X.Y.Z"
```

## 2. Mettre à jour les docs

- [ ] `README.md` et `README.fr.md` — version, nouvelles features
- [ ] `CHANGELOG.md` — générer la section de release (config `cliff.toml`) :
      `git cliff --unreleased --tag vX.Y.Z --prepend CHANGELOG.md`
      (préfixe `[X.Y.Z]` sous l'en-tête, au-dessus des sections précédentes ;
      l'historique curé est préservé ; **ne jamais persister de section
      `[Unreleased]`** — elle dupliquerait à la release)
- [ ] `CHANGELOG.fr.md` — reporter l'entrée **à la main** (fichier bilingue,
      non généré)
- [ ] `docs/README.md` — version, changements d'architecture
- [ ] `docs/roadmap.md` et `docs/roadmap.fr.md` — déplacer les éléments livrés vers « Livré »

## 3. Commit et tag

```bash
git add -A
git commit -m "release vX.Y.Z — description courte"
git tag vX.Y.Z
git push origin master --tags
```

## 4. Publier sur crates.io

```bash
cargo publish
```

## 5. Créer la release GitHub

```bash
gh release create vX.Y.Z --title "vX.Y.Z — titre" --notes "Notes de release..."
```

Ou via l'interface web : https://github.com/Ciriol/mirt/releases/new

## Automatisation de release — dry-run (depuis le 2026-12-20)

- `.github/workflows/release-dry-run.yml` exécute `release-plz update` à
  chaque push sur `master` (et à la demande via `workflow_dispatch`) : il
  affiche un aperçu du prochain bump semver dans le log CI **sans aucun effet
  de bord** (pas de PR, pas de tag, pas de publish, pas de token).
- `release-plz.toml` désactive en dur `publish`, `git_release_enable`,
  `git_tag_enable` et `changelog_update` (le changelog appartient à git-cliff,
  voir `cliff.toml`).
- **Passer en vrai mode release nécessite l'autorisation explicite du
  mainteneur ET la modification de `release-plz.toml`** — ne jamais basculer
  ces drapeaux silencieusement.
- Les outils de dev locaux (cargo-deny, cargo-audit, cargo-semver-checks,
  cargo-llvm-cov, cargo-nextest, git-cliff, release-plz) sont installés via
  `cargo-binstall` (`cargo binstall <outil>`) ; la CI les installe via
  `taiki-e/install-action`.

## Versioning — SemVer strict

- **SemVer strict** : `MAJOR.MINOR.PATCH` — bibliothèque partagée, SemVer strict dès maintenant.
- **MAJOR** (1.0.0) : stabilisation de l'API publique. Avant 1.0, breaking changes
  possibles mais documentés dans `CHANGELOG.md` et les notes de release.
- **MINOR** (0.x.0) : nouvelles fonctionnalités rétrocompatibles.
- **PATCH** (0.x.y) : corrections de bugs rétrocompatibles uniquement.

## Vérification post-release

- [ ] La CI passe sur le tag
- [ ] `cargo semver-checks check-release` passe (si applicable)
- [ ] La doc docs.rs est à jour : https://docs.rs/mirt-core
- [ ] Le README crates.io est à jour
