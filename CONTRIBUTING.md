# Contributing / Contribuer 🇬🇧🇫🇷

🇬🇧 **English** — Thanks for your interest in mirt-core! / 🇫🇷 **Français** —
merci de votre intérêt pour mirt-core ! (You can write in either language;
the README and wiki are bilingual. / Vous pouvez écrire dans l'une ou l'autre
langue ; le README et le wiki sont bilingues.)

> **Status: early development (v0.x)** — The API is not yet stable.
> **External contributions go through Pull Requests against `master`** (workflow
> below) — in effect since PR #8 (2026-12-20, first external contributor).
> The maintainer may still push directly to `master` for their own changes.
>
> **Statut : développement early (v0.x)** — L'API n'est pas encore stable.
> **Les contributions externes passent par des Pull Requests vers `master`**
> (workflow ci-dessous) — en vigueur depuis la PR #8 (2026-12-20, premier
> contributeur externe). Le mainteneur peut toujours pusher directement sur
> `master` pour ses propres changements.

## Workflow / Flux de travail

1. Fork the repo, create a branch (`feat/…`, `fix/…`, `docs/…`).
2. `cargo test --all-features` must pass / doit passer.
3. `cargo clippy --all-features --all-targets` — 0 warning, and `cargo fmt --check` clean / propre.
4. Update **both** `README.md` and `README.fr.md` if your change is user-facing
   / Mettez à jour **les deux** README si le changement est visible.
5. Open a PR against `master` — the PR template has a checklist / Ouvrez une PR
   vers `master`.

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
