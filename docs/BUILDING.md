# Building UpdateHub from Source

## Prerequisites

1. **Rust Toolchain** (`1.95+`, `x86_64-pc-windows-msvc` target):
   - Install via [rustup.rs](https://rustup.rs/).
2. **Windows C/C++ Build Tools** (needed to link native Windows libraries and compile bundled SQLite):
   - Standard path: Install **Visual Studio Build Tools** with the *Desktop development with C++* workload and Windows 10/11 SDK.
   - Alternative LLVM/xwin path: Configure `CC=clang-cl.exe`, `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=rust-lld.exe`, `INCLUDE`, `LIB`, and `CL` pointing to your `xwin` CRT/Windows SDK directories.

## Build & Validation Commands

```powershell
# Type-check all targets (library, binary, tests)
cargo check --all-targets

# Run unit and integration test suites
cargo test

# Run Clippy static analysis
cargo clippy --all-targets -- -D warnings

# Build optimized release binary (target\release\updatehub.exe)
cargo build --release
```

## Release Profile Optimizations

The `[profile.release]` configuration in `Cargo.toml` enables:
- `opt-level = 3`
- Thin LTO (`lto = "thin"`)
- Single codegen unit (`codegen-units = 1`)
- Symbol stripping (`strip = "symbols"`)
- `windows_subsystem = "windows"` (suppresses console window in release builds)
