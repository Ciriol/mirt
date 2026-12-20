# Binder image — interactive mirt-core demo (JupyterLab + evcxr Rust kernel).
# Build context = repo root:  docker build -f binder/Dockerfile .
# Launch: https://mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb
FROM rust:slim-bookworm

USER root
RUN apt-get update && apt-get install -y --no-install-recommends \
        python3 python3-pip curl ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && pip3 install --break-system-packages jupyterlab nbconvert

# evcxr Jupyter kernel — compiled from source: prebuilt binaries of evcxr
# >= 0.19 require glibc >= 2.38..2.43 (newer than this image's 2.36), and
# evcxr <= 0.17's rustc-wrapper mechanism breaks with rustc >= 1.100.
# Building 0.23 here links against this image's glibc and matches rustc 1.100.
RUN cargo install evcxr_jupyter --version 0.23.0

# Install the kernelspec into the runtime user's HOME
ENV HOME=/home/jovyan
RUN mkdir -p /home/jovyan && evcxr_jupyter --install

WORKDIR /home/jovyan
COPY . /home/jovyan/mirt

# Pre-build examples so sessions start fast (vault_health requires petgraph-compat)
RUN cd /home/jovyan/mirt && cargo build --examples --features petgraph-compat

# The runtime user (uid 1000) must be able to write to the toolchain and repo
RUN chmod -R a+rwX /usr/local/cargo /usr/local/rustup \
    && chown -R 1000:1000 /home/jovyan
USER 1000
