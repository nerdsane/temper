# The line's toolchain image: what a Tensorlake sandbox needs to build this tree and run its DST and checks, with no
# apt or rustup at run time (task t-v2-line-image). build.sh assembles the context from the tree's own pin files and
# registers the image under a name made of their content hash, because Tensorlake replaces an image rebuilt under a
# name it already holds, so a name must never be reused for other content.
#
# It holds:
# - the C toolchain from Ubuntu 24.04 (gcc-13 13.3.0, the `cc` row of crates/temper-admission/src/tool_lock.rs), and
#   what tools/setup/setup.sh and the checks call: curl, git, unzip, zstd, python3, make, m4, and Node with its npm
#   (the base image's nodesource Node 24 carries npm; Ubuntu's npm package conflicts with it);
# - setup.sh's steps rust (1.99.1 with the targets rust-toolchain.toml lists, and the determinism linter's nightly),
#   solvers (cvc5, Z3, Ethos, cvc5's rule files), lean, logos, verus and quint, each held to its pin by setup.sh;
# - not carcara (no check runs it), module-compile (built from the tree at each commit), seaweedfs (needs Docker,
#   which a sandbox has not) and TLC (no public build at the pinned bytes; docs/SETUP.md).
# Everything lives under /opt/tv2, linked from the homes of root and tl-user (~/.rustup, ~/.cargo, ~/opt), so a process
# run as either finds the tools where the checks look. setup.sh runs with HOME=/opt/tv2, so ~/opt is the real folder
# while it installs: npm 12 refuses Quint's lock when its --prefix is reached through a link ("Missing: quint@"). /etc/temper-v2-image holds setup.sh verify's lines.
FROM tensorlake/cas/ubuntu-minimal

COPY tree/ /tmp/tv2-tree/
RUN set -eux; \
    export DEBIAN_FRONTEND=noninteractive; \
    apt-get update; \
    apt-get install -y --no-install-recommends ca-certificates curl git unzip zstd tar xz-utils python3 \
      nodejs make m4 build-essential pkg-config procps jq; \
    rm -rf /var/lib/apt/lists/*; \
    mkdir -p /opt/tv2/rustup /opt/tv2/cargo /opt/tv2/opt; \
    getent passwd tl-user >/dev/null || useradd --uid 1000 --create-home --shell /bin/bash tl-user; \
    for home in /root /home/tl-user; do \
      mkdir -p "$home"; \
      ln -sfn /opt/tv2/rustup "$home/.rustup"; \
      ln -sfn /opt/tv2/cargo "$home/.cargo"; \
      ln -sfn /opt/tv2/opt "$home/opt"; \
    done; \
    cd /tmp/tv2-tree; \
    HOME=/opt/tv2 RUSTUP_HOME=/opt/tv2/rustup CARGO_HOME=/opt/tv2/cargo \
      bash tools/setup/setup.sh rust solvers lean logos verus quint; \
    HOME=/opt/tv2 RUSTUP_HOME=/opt/tv2/rustup CARGO_HOME=/opt/tv2/cargo \
      bash tools/setup/setup.sh verify > /etc/temper-v2-image 2>&1 || true; \
    cat /etc/temper-v2-image; \
    for want in rustc cargo rust-lld cc cvc5 z3 ethos logos solver-folder verus rust_verify verus_z3 lean quint; do \
      grep -q "^ok  *$want " /etc/temper-v2-image || { echo "image: $want is not at its pin"; exit 1; }; \
    done; \
    grep -q "^ok  *nightly-" /etc/temper-v2-image || { echo "image: the linter's nightly is not at its pin"; exit 1; }; \
    chown -R 1000:1000 /opt/tv2 /home/tl-user; \
    chmod -R a+rwX /opt/tv2; \
    rm -rf /tmp/tv2-tree
ENV RUSTUP_HOME=/opt/tv2/rustup CARGO_HOME=/opt/tv2/cargo TEMPER_V2_SOLVERS=/opt/tv2/opt/solvers \
    PATH=/opt/tv2/cargo/bin:/opt/tv2/opt/bin:/opt/tv2/opt/verus-0.2026.10.26/verus-x86-linux:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
