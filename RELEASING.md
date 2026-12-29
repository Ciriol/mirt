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

# Same checks, local tools (installed via cargo-binstall, see AGENTS.md):
cargo nextest run --all-features
cargo semver-checks check-release --baseline-version <previous-version>
cargo llvm-cov --no-report nextest --all-features

# Preview the upcoming changelog section (git-cliff, config cliff.toml):
git cliff --unreleased

# Update version in Cargo.toml
# Manual edit: version = "X.Y.Z"
```

## 2. Update documentation

- [ ] `README.md` and `README.fr.md` — version, new features
- [ ] `CHANGELOG.md` — the curated `[Unreleased]` section (filled at each
      MR) **becomes** the release section: retitle `## [Unreleased]` to
      `## [X.Y.Z] — YYYY-MM-DD` (release date) and insert a fresh empty
      `[Unreleased]` skeleton (`### Added` / `### Changed` / `### Fixed`)
      above it for the next cycle. Cross-check with `git cliff --unreleased`
      (config `cliff.toml`): a stdout preview of what the conventional
      commits since the last tag would generate — investigate any commit
      missing from the curated section. **Do NOT use
      `git cliff --prepend CHANGELOG.md` while a curated `[Unreleased]`
      section exists**: the generated section would be inserted above it and
      the curated one would remain as a zombie section (duplication,
      demonstrated 2026-12-29 on a /tmp copy, repo untouched).
- [ ] `CHANGELOG.fr.md` — mirror the entry **manually** (bilingual file,
      not generated): retitle its `[Unreleased]` the same way and mirror the
      content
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

## Release automation — dry-run (since 2026-12-20)

- `.github/workflows/release-dry-run.yml` runs `release-plz update` on every
  push to `master` (and on demand via `workflow_dispatch`): it previews the
  next semver bump in the CI log **without any side effect** (no PR, no tag,
  no publish, no token).
- `release-plz.toml` hard-disables `publish`, `git_release_enable`,
  `git_tag_enable` and `changelog_update` (the changelog belongs to git-cliff,
  see `cliff.toml`).
- **Enabling real releases requires explicit maintainer authorization AND
  editing `release-plz.toml`** — never flip these flags silently.
- Local dev tools (cargo-deny, cargo-audit, cargo-semver-checks,
  cargo-llvm-cov, cargo-nextest, git-cliff, release-plz) are installed via
  `cargo-binstall` (`cargo binstall <tool>`); CI installs them via
  `taiki-e/install-action`.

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
