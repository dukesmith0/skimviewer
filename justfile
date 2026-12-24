set windows-shell := ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"]

env := env_var_or_default("SKIMVIEW_ENV", env_var("USERPROFILE") / "miniforge3/envs/skimviewer")

# One-time setup: OCCT 8.0.2 and build tools in a conda environment. Needs the network
setup:
    conda create -y -n skimviewer -c conda-forge --override-channels "occt=8.0.2=*novtk*" cmake ninja just cargo-deny

# Build the C++ kernel into target/kernel, with the DLLs it needs beside it
kernel:
    ./tools/build-kernel.ps1 -Env "{{env}}"

# Known-answer and bad-input checks on the kernel itself
test-kernel: kernel
    python benchmarks/kernel_check.py
