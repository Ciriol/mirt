# Releasing mirt-core

🇬🇧 **English** (primary) · 🇫🇷 [Version française](RELEASING.fr.md)

Release process for mirt-core. Follow in order.

## 1. Prepare the release

```bash
# Verify everything is green
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
cargo deny check
cargo audit

# Update version in Cargo.toml
# Manual edit: version = "X.Y.Z"
```

## 2. Update documentation

- [ ] `README.md` and `README.fr.md` — version, new features
- [ ] `CHANGELOG.md` and `CHANGELOG.fr.md` — add `[X.Y.Z]` entry
- [ ] `docs/README.md` — version, architecture changes
- [ ] `docs/roadmap.md` and `docs/roadmap.fr.md` — move delivered items to "Delivered" section

## 3. Commit and tag

```bash
git add -A
git commit -m "release vX.Y.Z — short description"
git tag vX.Y.Z
git push origin master --tags
```

## 4. Publish to crates.io

```bash
cargo publish
```

## 5. Create GitHub release

```bash
gh release create vX.Y.Z --title "vX.Y.Z — title" --notes "Release notes..."
```

Or via web interface: https://github.com/Ciriol/mirt/releases/new

## Versioning — Strict SemVer

- **Strict SemVer**: `MAJOR.MINOR.PATCH` — shared library, strict SemVer from now on.
- **MAJOR** (1.0.0): public API stabilization. Before 1.0, breaking changes
  possible but documented in `CHANGELOG.md` and release notes.
- **MINOR** (0.x.0): new backward-compatible features.
- **PATCH** (0.x.y): backward-compatible bug fixes only.

## Post-release verification

- [ ] CI passes on the tag
- [ ] `cargo semver-checks check-release` passes (if applicable)
- [ ] docs.rs documentation is up to date: https://docs.rs/mirt-core
- [ ] crates.io README is up to date
