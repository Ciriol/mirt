# AGENTS.md — Conventions for AI Agents on mirt-core

🇬🇧 **English** (primary) · 🇫🇷 [Version française](#version-française) ci-dessous.

This file guides AI agents (Vibe, Claude Code, etc.) working on this repository.
It complements `CONTRIBUTING.md` (for humans) with agent-specific conventions.

## Push Workflow

- **Branch**: `master` only (no `dev` branch for now).
- **Direct push allowed**: yes, in early development (v0.x, no known external users).
- **Switch to Merge Requests**: as soon as an external contributor shows interest.
  `CONTRIBUTING.md` describes the target workflow for that case.
- **Never force-push** on `master`.

## Branch Naming Conventions

Format: `<type>/<short-description>`

| Type | Usage | Example |
|------|-------|---------|
| `feat/` | New feature | `feat/entropy-module` |
| `fix/` | Bug fix | `fix/diamond-detection` |
| `docs/` | Documentation only | `docs/readme-update` |
| `refactor/` | Refactoring without behavior change | `refactor/constraints-trait` |
| `test/` | Add/modify tests | `test/property-based` |
| `ci/` | CI/CD changes | `ci/cargo-deny-fix` |
| `chore/` | Miscellaneous maintenance | `chore/bump-deps` |

In early dev (direct push on `master`), these conventions apply to commit messages.
They become mandatory for branch names when we switch to MRs.

## Commit Format

```
<type>(<scope>): <short description>

<optional body explaining the why>
```

Types: `feat`, `fix`, `docs`, `refactor`, `test`, `ci`, `chore`.
Optional scope: `date`, `entropy`, `examples`, `ci`, etc.

Examples:
- `feat(date): DateRange + parse_date_flexible — fuzzy dates GEDCOM-style`
- `fix(ci): migrate rusttype -> ab_glyph (RUSTSEC-2021-0140)`
- `docs(readme): bump version to 0.7.1`

> **Note**: AI agents may append their own signature (e.g., `Co-Authored-By:`)
> per their tool's conventions. This is tool-specific, not a project rule.

## Files to Keep Updated

| File | When to update |
|------|----------------|
| `README.md` + `README.fr.md` | Any user-facing change (API, features, installation) |
| `CHANGELOG.md` | Every published version (section `[X.Y.Z]`) |
| `docs/README.md` | Architecture changes, new modules, version bump |
| `docs/roadmap.md` | Roadmap evolution |
| `Cargo.toml` | New dependency, version bump, MSRV change |
| `deny.toml` | Adding an advisory exception (with justification comment) |
| `cliff.toml` | Commit convention change (changelog generation, see RELEASING.md) |
| `release-plz.toml` | Switching to real release mode — explicit authorization required |

## Code Conventions

- **No `unwrap()`** outside tests (`clippy::unwrap_used = deny`).
- **Docs mandatory** on public items (`missing_docs = warn`).
- **Purely structural constraints**: `Constraints` must only contain structural
  rules (no cycles, no diamonds). Domain rules go in opt-in combinators
  (e.g., `DateRooted<C>`).
- **Tests**: unit tests in `src/` with their module; integration tests in `tests/`
  for the public API.
- **`Cargo.lock` is gitignored** (library convention). Do not commit it.

## CI

The CI runs:
- `cargo fmt --check`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `cargo test --all-features`
- `cargo doc --no-deps`
- MSRV 1.89: `cargo test`
- `cargo deny check` (licenses, bans, advisories)
- `cargo audit` (RustSec)
- `cargo semver-checks check-release`
- Coverage (llvm-cov + nextest + codecov)
- Release dry-run: `release-plz update` preview on push to master
  (`.github/workflows/release-dry-run.yml`, no side effects — see RELEASING.md)

Everything must pass before pushing. All CI tools are also installed locally
via `cargo-binstall` (`cargo binstall cargo-deny cargo-audit
cargo-semver-checks cargo-llvm-cov cargo-nextest git-cliff release-plz`) so
the checks can be replayed before pushing.

## Versioning — Strict SemVer

- **Strict SemVer**: `MAJOR.MINOR.PATCH` — this project is intended as a shared
  library, strict SemVer applies from now on.
- **MAJOR** (1.0.0): public API stabilization. Before 1.0, breaking changes are
  possible but must be documented in `CHANGELOG.md` and release notes.
- **MINOR** (0.x.0): new backward-compatible features.
- **PATCH** (0.x.y): backward-compatible bug fixes.
- The release process is documented in `RELEASING.md`.

## What Not To Do

- Do not add dependencies without justification (keep the lib lean).
- Do not modify `deny.toml` to ignore an advisory without documenting why.
- Do not break the MSRV 1.89 build.
- Do not publish to crates.io without explicit authorization.
- Do not introduce a breaking change without updating `CHANGELOG.md`.

---

# Version française

🇫🇷 **Français** · 🇬🇧 [English version](#agentsmd--conventions-for-ai-agents-on-mirt-core) above.

Ce fichier guide les agents IA (Vibe, Claude Code, etc.) qui travaillent sur ce dépôt.
Il complète `CONTRIBUTING.md` (pour les humains) avec les conventions spécifiques aux agents.

## Workflow de push

- **Branche** : `master` uniquement (pas de branche `dev` pour l'instant).
- **Push direct autorisé** : oui, en early development (v0.x, pas d'utilisateurs externes connus).
- **Bascule vers Merge Requests** : dès qu'un contributeur externe se manifeste.
- **Ne jamais force-push** sur `master`.

## Conventions de nommage des branches

Format : `<type>/<description-courte>` — voir tableau anglais ci-dessus.
Types : `feat/`, `fix/`, `docs/`, `refactor/`, `test/`, `ci/`, `chore/`.

## Format de commit

```
<type>(<scope>): <description courte>

<corps optionnel expliquant le pourquoi>
```

Types : `feat`, `fix`, `docs`, `refactor`, `test`, `ci`, `chore`.

> **Note** : les agents IA peuvent ajouter leur propre signature
> (ex: `Co-Authored-By:`) selon les conventions de leur outil.
> C'est spécifique à l'outil, pas une règle projet.

## Fichiers à maintenir à jour

Voir tableau anglais ci-dessus — mêmes fichiers, mêmes règles.

## Conventions de code

- **Pas de `unwrap()`** hors tests (`clippy::unwrap_used = deny`).
- **Docs obligatoires** sur les items publics (`missing_docs = warn`).
- **Contraintes structurelles pures** : les règles métier vont dans des combinateurs opt-in.
- **Tests** : unitaires dans `src/`, intégration dans `tests/`.
- **`Cargo.lock` gitignoré** — ne pas le commit.

## CI

Mêmes checks que la version anglaise — tout doit passer avant de push.
Y compris le release dry-run (`release-plz update`, sans effet de bord) et les
outils locaux installables via `cargo-binstall` (voir version anglaise).

## Versioning — SemVer strict

- **SemVer strict** : `MAJOR.MINOR.PATCH` dès maintenant.
- **MAJOR** (1.0.0) : stabilisation API. Avant 1.0, breaking changes documentés.
- **MINOR** (0.x.0) :(features rétrocompatibles.
- **PATCH** (0.x.y) : bugfixes rétrocompatibles.

## Ce qu'il ne faut pas faire

- Pas de dépendances sans justification.
- Pas d'ignore d'advisory dans `deny.toml` sans documentation.
- Ne pas casser le build MSRV 1.89.
- Pas de publish crates.io sans autorisation explicite.
- Pas de breaking change sans mise à jour du `CHANGELOG.md`.
