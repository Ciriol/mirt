# Binder — interactive mirt-core demos

This folder holds the notebooks and Docker files used to run mirt-core demos
**in the browser** through [Binder](https://mybinder.org) — nothing to install
locally.

## Launch

- Interactive demo: <https://mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb>
  (backup mirror on the GESIS BinderHub: <https://gesis.mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb>)
- In the same session, open `exemples.ipynb` and *Run All*.

Kernel: **Rust (evcxr)**. The first cell compiles mirt-core (~1-3 min); the
following cells are fast. Binder sessions are cut after ~10 min of inactivity
— reload the page if needed.

## Files

| File | Description |
|---|---|
| `demo.ipynb` | Interactive demo notebook (French) — general presentation of mirt-core |
| `exemples.ipynb` | Replayable examples notebook with inline SVG graphs — **bilingual markdown, English first, French second** (see below) |
| `demo-vault/` | Sample Markdown vault used by the `vault_import` / `vault_health` examples |
| `Dockerfile`, `Dockerfile.base` | Image build (JupyterLab + evcxr Rust kernel; the base image is prebuilt on `ghcr.io/ciriol/mirt-binder-base`) |

Exports produced by `exemples.ipynb` (`to_dot()`, `to_node_link_json()`) are
written to `binder/out/`, which is gitignored.

## Language policy

- `exemples.ipynb` markdown cells are **bilingual, English first, French
  second** (issue #82, English-parity batch): English readers can follow the
  notebook without a language barrier, while the existing French content is
  preserved. The separator `---` marks the switch from English to French.
  Code cells are unchanged: they are executable Rust, and their comments /
  `println!` outputs remain French (cosmetic only).
- `demo.ipynb` remains French-only in this batch; an English version is out
  of scope.
- The user documentation parity (English versions of the guides) lives in
  [`docs/en/`](../docs/en/README.md).
