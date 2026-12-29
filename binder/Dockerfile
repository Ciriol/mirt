# Binder image — interactive mirt-core demo (JupyterLab + evcxr Rust kernel).
#
# Built on top of the prebuilt base image ghcr.io/ciriol/mirt-binder-base
# (Rust toolchain + JupyterLab + evcxr kernel compiled from source — see
# binder/Dockerfile.base). The base image MUST be public on ghcr so mybinder
# can pull it anonymously; only the small repo-dependent layers are built
# by mybinder (~1-4 min instead of ~15-20 min).
#
# Build context = repo root:  docker build -f binder/Dockerfile .
# Launch: https://mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb
#
# Size optimizations (measured 2026-12-21, demo layer was ~1 GB on disk):
# - CARGO_PROFILE_DEV_DEBUG=0: no debuginfo in the dev profile
#   (target/debug/build was 747 MB with debuginfo);
# - incremental compilation artifacts dropped after the build (108 MB) —
#   prebuilt example binaries stay runnable, `cargo run --example` only
#   recompiles what changed;
# - the .crate tarballs cache is dropped (registry/src + index are kept so
#   evcxr `:dep` still resolves mirt-core's dependencies offline — the
#   repo's Cargo.lock is COPY'd along).
#
# The base image is pinned BY DIGEST (P0, supply-chain, triage lot 20
# agents 2026-12-29): the `:latest` tag alone is mutable and could be
# re-pointed by anyone with push rights on ghcr.io/ciriol/mirt-binder-base.
# The tag is kept for readability; the digest makes the pull immutable.
# To refresh after a new base build (workflow binder-base.yml):
#   TOKEN=$(curl -s "https://ghcr.io/token?scope=repository:ciriol/mirt-binder-base:pull" | jq -r .token)
#   curl -s -D - -o /dev/null -H "Authorization: Bearer $TOKEN" \
#     -H "Accept: application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json" \
#     https://ghcr.io/v2/ciriol/mirt-binder-base/manifests/latest | grep -i docker-content-digest
FROM ghcr.io/ciriol/mirt-binder-base:latest@sha256:571a0c97c1086fc476a3f6aa9432112d1d8017a8dfe4ee9df8203abbc84e0b88

USER root
WORKDIR /home/jovyan
COPY . /home/jovyan/mirt

# Pre-build examples so sessions start fast (vault_health requires petgraph-compat)
# The final chmod re-opens the registry for the runtime user (uid 1000): the
# build above runs as root and recreates registry/ root-owned after the base
# image deleted it — without this, evcxr `:dep` fails with Permission denied
# when cargo downloads crates at runtime (verified 2026-12-21).
ENV CARGO_PROFILE_DEV_DEBUG=0
RUN cd /home/jovyan/mirt && cargo build --examples --features petgraph-compat \
    && rm -rf target/debug/incremental /usr/local/cargo/registry/cache \
    && chmod -R a+rwX /usr/local/cargo/registry

RUN chown -R 1000:1000 /home/jovyan
USER 1000
