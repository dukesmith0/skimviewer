set windows-shell := ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"]

env := env_var_or_default("SKIMVIEW_ENV", env_var("USERPROFILE") / "miniforge3/envs/skimviewer")

# One-time setup: OCCT 8.0.2 and build tools in a conda environment. Needs the network
setup:
    conda create -y -n skimviewer -c conda-forge --override-channels "occt=8.0.2=*novtk*" mimalloc=3.7.3 cmake ninja just cargo-deny

# Build the C++ kernel into target/kernel, with the DLLs it needs beside it
kernel:
    ./tools/build-kernel.ps1 -Env "{{env}}"

# Known-answer and bad-input checks on the kernel itself
test-kernel: kernel
    python benchmarks/kernel_check.py

# Everything, optimised
build: kernel
    cargo build --release --offline

# Fast tier: 5 s together, 200 ms each. Run on every change
test:
    python tools/test.py

# Pictures. Run after any change to drawing, then look at them. To accept new ones: just accept
test-visual:
    cargo test --offline -q -p skimview-core --test visual
    cargo test --offline -q -p skimviewer photos -- --ignored

# Saves the pictures as references. Only after looking at every one
accept:
    $env:SKIMVIEW_ACCEPT = 1; cargo test --offline -q -p skimview-core --test visual

# Saves the small models as cache files for the fast tests. After any change to the kernel or the cache format
fixtures: build
    cargo run --release --offline --example fixtures -- benchmarks/generated crates/core/tests/fixtures

# Crashing, hanging, lying and killed kernels, damaged files, memory limits, and no network
test-safety:
    cargo test --offline -q -p skimview-core --test kernel
    cargo test --offline -q -p skimview --test mcp -- --ignored
    cargo test --offline -q -p skimviewer -- --ignored
    python benchmarks/kernel_check.py
    python tools/network_check.py
    cargo deny --offline check bans licenses sources

# One-time setup of the tools that make the installers. Needs the network
setup-dist:
    ./tools/dist.ps1 -Setup

# What people download, in target/dist: the installers, the portable zip and their SHA-256
dist: build
    ./tools/dist.ps1

# Heavy tier. In the background only
bench *args:
    python benchmarks/bench.py {{args}}
