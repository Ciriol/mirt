# Contributing / Contribuer 🇬🇧🇫🇷

🇬🇧 **English** — Thanks for your interest in mirt-core! / 🇫🇷 **Français** —
merci de votre intérêt pour mirt-core ! (You can write in either language;
the README and wiki are bilingual. / Vous pouvez écrire dans l'une ou l'autre
langue ; le README et le wiki sont bilingues.)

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

## Tests / Tests

- Unit tests live with their module in `src/`; public-API integration tests in
  `tests/` (`tests/model.rs`, `tests/generic_payload.rs`).
- New feature → add integration tests in `tests/` rather than growing `src/`.

## Reporting bugs / Signaler un bug

Use the bug-report issue template (bilingual) / Utilisez le template de bug
(bilingue) : https://github.com/Ciriol/mirt/issues/new
