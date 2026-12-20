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

# Mettre à jour la version dans Cargo.toml
# Éditer manuellement : version = "X.Y.Z"
```

## 2. Mettre à jour les docs

- [ ] `README.md` et `README.fr.md` — version, nouvelles features
- [ ] `CHANGELOG.md` et `CHANGELOG.fr.md` — ajouter l'entrée `[X.Y.Z]`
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
