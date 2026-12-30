set windows-shell := ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"]

env := env_var_or_default("SKIMVIEW_ENV", env_var("USERPROFILE") / "miniforge3/envs/skimviewer")

# The tests are chosen with --workspace and not with -p. Otherwise cargo compiles shared crates again, with fewer features

# One-time setup: build tools and mimalloc in a conda environment, every package with its SHA-256, and OCCT. Needs the network.
# For newer ones, make an environment from: -c conda-forge --override-channels mimalloc=3.7.3 vc14_runtime cmake ninja just cargo-deny openssl
# and save it with: conda list -n skimviewer --explicit --sha256
setup: && setup-occt
    conda create -y -n skimviewer --file tools/conda.lock

# The part of OCCT 8.0.2 that we use, built from its source into that environment
setup-occt:
    ./tools/build-kernel.ps1 -Env "{{env}}" -Setup

# Build the C++ kernel into target/kernel, with the DLLs it needs beside it
kernel:
    ./tools/build-kernel.ps1 -Env "{{env}}"

# Known-answer and bad-input checks on the kernel itself
test-kernel: kernel
    python benchmarks/kernel_check.py

# A worktree beside the main folder with a branch of the same name, and with dependencies that are built already
worktree name:
    python tools/worktree.py "{{name}}"

# Everything, optimised
build: kernel
    cargo build --release --offline

# Fast tier: 5 s together, 400 ms each. Run on every change
test:
    python tools/test.py

# Pictures. Run after any change to drawing, then look at them. To accept new ones: just accept
test-visual:
    cargo test --offline -q --workspace --test visual
    cargo test --offline -q --workspace --bin skimviewer photos -- --ignored

# Saves the pictures as references. Only after looking at every one
accept:
    $env:SKIMVIEW_ACCEPT = 1; cargo test --offline -q --workspace --test visual

# Saves the small models as cache files for the fast tests. After any change to the kernel or the cache format
fixtures: kernel
    cargo test --offline -q --no-run # as `just test` builds it. With `cargo run`, everything would be compiled once more
    ./target/debug/examples/fixtures.exe benchmarks/generated crates/core/tests/fixtures

# Crashing, hanging, lying and killed kernels, damaged files, memory limits, signing, and no network
test-safety: build test-crashes test-network
    python benchmarks/kernel_check.py

# The part of test-safety that needs no release build
test-crashes:
    cargo test --offline -q --workspace --test kernel
    cargo test --offline -q --workspace --test mcp -- --ignored
    cargo test --offline -q --workspace --bin skimviewer -- --ignored
    python tools/release.py test

# The part of test-safety that looks at the release build
test-network: build
    python tools/network_check.py
    cargo deny --offline check bans licenses sources

# One-time setup of the tools that make the installers. Needs the network
setup-dist:
    ./tools/dist.ps1 -Setup

# Once, for the owner: the two keys that sign updates, into a folder outside of this one
new-keys folder:
    python tools/release.py new-keys "{{folder}}"

# For the owner: checks the draft that a tag made, signs it and publishes it
publish version key:
    python tools/release.py publish {{version}} "{{key}}"

# What people download, in target/dist: the installers, the portable zip and their SHA-256
dist: build
    ./tools/dist.ps1

# The 12 real STL files in benchmarks/stl, which are only on the owner's PC
test-stl:
    cargo test --offline -q --release --workspace --lib real_files -- --ignored
    cargo test --offline -q --release --workspace --test visual real_stl -- --ignored

# Heavy tier. In the background only
bench *args:
    python benchmarks/bench.py {{args}}
