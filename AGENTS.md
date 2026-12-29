# AGENTS.md — Conventions for AI Agents on mirt-core

🇬🇧 **English** (primary) · 🇫🇷 [Version française](#version-française) ci-dessous.

This file guides AI agents (Vibe, Claude Code, etc.) working on this repository.
It complements `CONTRIBUTING.md` (for humans) with agent-specific conventions.

## Push Workflow

- **Merge Requests only** (since 2026-12-21, library maturing): **no direct
  push on `master` for anyone** — maintainer, external contributors and AI
  agents all go through a MR targeting `master`.
- **Branch namespaces by actor** (see naming conventions below):
  - humans (incl. maintainer) → `dev/<type>-<short-description>`
  - AI agents → `agent/<type>-<short-description>`
- **Never force-push** on `master`.

## Branch Naming Conventions

Format: `<actor>/<type>-<short-description>`

| Actor | Who | Example |
|-------|-----|---------|
| `dev` | Human contributors (incl. maintainer) | `dev/fix-diamond-detection` |
| `agent` | AI agents (Vibe, Claude Code, …) | `agent/feat-entropy-module` |

`<type>` applies to branch names **and** commit messages:

| Type | Usage | Example |
|------|-------|---------|
| `feat/` | New feature | `feat/entropy-module` |
| `fix/` | Bug fix | `fix/diamond-detection` |
| `docs/` | Documentation only | `docs/readme-update` |
| `refactor/` | Refactoring without behavior change | `refactor/constraints-trait` |
| `test/` | Add/modify tests | `test/property-based` |
| `ci/` | CI/CD changes | `ci/cargo-deny-fix` |
| `chore/` | Miscellaneous maintenance | `chore/bump-deps` |

In early dev (direct push on `master`), the type conventions applied to commit
messages only. Since the switch to MRs (2026-12-21), they are mandatory for
branch names too, prefixed by the actor namespace (`dev/` or `agent/`).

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

> **Documented exception (maintainer decision 2026-12-27)**: `cargo
> semver-checks check-release` is **deferred to release time** — in CI it
> runs with `continue-on-error: true` (informative only, see
> `.github/workflows/ci.yml`), because the intentional pre-1.0 breaking
> changes (MR 2 closure, MR 3 dates) would otherwise block every PR. Until
> the first release, semver-checks is therefore *not* part of "everything
> must pass"; re-enable it at release time by removing `continue-on-error`.
> Run it locally on demand with `cargo semver-checks check-release`.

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

- **Merge Requests uniquement** (depuis le 2026-12-21, bibliothèque qui mûrit) :
  **aucun push direct sur `master` pour personne** — mainteneur, contributeurs
  externes et agents IA passent tous par une MR vers `master`.
- **Espaces de noms de branches par acteur** (voir conventions ci-dessous) :
  - humains (mainteneur inclus) → `dev/<type>-<description-courte>`
  - agents IA → `agent/<type>-<description-courte>`
- **Ne jamais force-push** sur `master`.

## Conventions de nommage des branches

Format : `<acteur>/<type>-<description-courte>`

| Acteur | Qui | Exemple |
|--------|-----|---------|
| `dev` | Contributeurs humains (mainteneur inclus) | `dev/fix-detection-diamant` |
| `agent` | Agents IA (Vibe, Claude Code, …) | `agent/feat-module-entropie` |

Le `<type>` s'applique aux noms de branches **et** aux messages de commit —
voir tableau anglais ci-dessus (`feat/`, `fix/`, `docs/`, `refactor/`, `test/`,
`ci/`, `chore/`). Depuis la bascule vers les MRs (2026-12-21), il est
obligatoire dans les noms de branches, préfixé par l'espace de noms de
l'acteur (`dev/` ou `agent/`).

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

> **Exception documentée (décision mainteneur 2026-12-27)** : `cargo
> semver-checks check-release` est **différé au moment de la release** —
> dans la CI il tourne avec `continue-on-error: true` (informatif uniquement,
> voir `.github/workflows/ci.yml`), car les breaking changes pre-1.0
> intentionnels (MR 2 closure, MR 3 dates) bloqueraient sinon chaque PR.
> Jusqu'à la première release, semver-checks ne fait donc **pas** partie de
> « tout doit passer » ; le réactiver à la release en retirant le
> `continue-on-error`. Le lancer localement à la demande avec
> `cargo semver-checks check-release`.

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
