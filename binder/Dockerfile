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
FROM ghcr.io/ciriol/mirt-binder-base:latest

USER root
WORKDIR /home/jovyan
COPY . /home/jovyan/mirt

# Pre-build examples so sessions start fast (vault_health requires petgraph-compat)
RUN cd /home/jovyan/mirt && cargo build --examples --features petgraph-compat

RUN chown -R 1000:1000 /home/jovyan
USER 1000
