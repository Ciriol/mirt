# Contributing / Contribuer 🇬🇧🇫🇷

🇬🇧 **English** — Thanks for your interest in mirt-core! / 🇫🇷 **Français** —
merci de votre intérêt pour mirt-core ! (You can write in either language;
the README and wiki are bilingual. / Vous pouvez écrire dans l'une ou l'autre
langue ; le README et le wiki sont bilingues.)

> **Status: early development (v0.x)** — The API is not yet stable.
> **All contributions go through Pull Requests against `master`** (workflow
> below) — in effect since PR #8 (2026-12-20, first external contributor),
> extended to everyone on 2026-12-21: **no direct push on `master` for anyone,
> maintainer included**. Branch namespaces: humans use `dev/<type>-<desc>`,
> AI agents use `agent/<type>-<desc>` (see `AGENTS.md`).
>
> **Statut : développement early (v0.x)** — L'API n'est pas encore stable.
> **Toutes les contributions passent par des Pull Requests vers `master`**
> (workflow ci-dessous) — en vigueur depuis la PR #8 (2026-12-20, premier
> contributeur externe), étendu à tout le monde le 2026-12-21 : **aucun push
> direct sur `master` pour personne, mainteneur inclus**. Espaces de noms de
> branches : les humains utilisent `dev/<type>-<desc>`, les agents IA
> utilisent `agent/<type>-<desc>` (voir `AGENTS.md`).

## Workflow / Flux de travail

1. Fork the repo, create a branch `dev/<type>-<short-description>`
   (e.g. `dev/feat-entropy-module`, `dev/fix-diamond-detection`). AI agents
   use the `agent/` namespace instead (e.g. `agent/feat-entropy-module`) —
   see `AGENTS.md` / Les agents IA utilisent l'espace de noms `agent/`.
2. `cargo test --all-features` must pass / doit passer.
3. `cargo clippy --all-features --all-targets` — 0 warning, and `cargo fmt --check` clean / propre.
4. Update **both** `README.md` and `README.fr.md` if your change is user-facing
   / Mettez à jour **les deux** README si le changement est visible.
5. Open a PR against `master` — the PR template has a checklist / Ouvrez une PR
   vers `master`.

## Batch workflow (AI agents) / Workflow batch (agents IA)

The multi-agent batch kit (`.vibe/batch/`) is a personal maintainer workflow,
not part of the public API. To replay it on a new machine — prerequisites,
offline `doctor.sh`, paid smoke test — see
[docs/rejouer-batch.md](docs/rejouer-batch.md) (French).
/ Le kit batch multi-agents (`.vibe/batch/`) est un workflow personnel du
mainteneur, pas une partie de l'API publique. Pour le rejouer sur une nouvelle
machine — prérequis, `doctor.sh` hors ligne, smoke réel payant — voir
[docs/rejouer-batch.md](docs/rejouer-batch.md).

## Code style / Style de code

- Public items documented (`missing_docs = warn`); doc-comments cite their
  scientific source when relevant (see `docs/references.md`).
- No `unwrap()` outside tests (`clippy::unwrap_used = deny`).
- Keep `Constraints` purely structural; domain rules go in opt-in combinators
  (see `DateRooted`).
- MSRV is **1.89** — do not use features stabilized after this version.

## Tests / Tests

- Unit tests live with their module in `src/`; public-API integration tests in
  `tests/` (`tests/model.rs`, `tests/generic_payload.rs`).
- New feature → add integration tests in `tests/` rather than growing `src/`.

## Dependencies / Dépendances

- Keep the library lean — justify any new dependency in the PR description.
- Dev-dependencies (examples, benchmarks) are more flexible but still need justification.
- Run `cargo deny check` locally before submitting to catch license/advisory issues early.

## Reporting bugs / Signaler un bug

Use the bug-report issue template (bilingual) / Utilisez le template de bug
(bilingue) : https://github.com/Ciriol/mirt/issues/new
