#!/bin/sh
# The kernel for PCs. `core` is compiled along with it: its indirect branches go
# through the kernel's thunk as well (kernel/.cargo/config.toml).
cd "$(dirname "$0")/../kernel" || exit 1
export RUSTC_BOOTSTRAP=1
exec cargo build --release -Zbuild-std=core,alloc,compiler_builtins -Zbuild-std-features=compiler-builtins-mem --target x86_64-unknown-none "$@"
