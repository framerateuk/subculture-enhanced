#!/bin/sh
# Builds dist/SubCultureEnhanced.exe, and dist/glide2x.dll that is in it (Windows, Git Bash; Rust with the targets i686- and x86_64-pc-windows-msvc).
cd "$(dirname "$0")" || exit 1
export PATH="$HOME/.cargo/bin:$PATH" MSYS2_ENV_CONV_EXCL=RUSTFLAGS
export RUSTFLAGS="-Ctarget-feature=+crt-static --remap-path-prefix=$(cygpath -w ~)= --remap-path-prefix=$(cygpath -w ~/.rustup)= --remap-path-prefix=$(cygpath -w ~/.cargo/registry/src)= --remap-path-prefix=$(cygpath -w "$PWD")="
cargo build --release -p scen --target i686-pc-windows-msvc || exit 1
mkdir -p dist && cp target/i686-pc-windows-msvc/release/scen.dll dist/glide2x.dll
# (the CRT filters: see README; without them the program works, its CRT tab says that they are missing)
mkdir -p work; [ -f work/crt-shaders.pak ] || { echo "no work/crt-shaders.pak: no CRT filters"; : > work/crt-shaders.pak; }
export SC_DLL="$(cygpath -m "$PWD/dist/glide2x.dll")" SC_PAK="$(cygpath -m "$PWD/work/crt-shaders.pak")"
[ "$1" = test ] && { cargo test --release -p scen-disc -p SubCultureEnhanced --target x86_64-pc-windows-msvc; exit; }
cargo build --release -p SubCultureEnhanced --target x86_64-pc-windows-msvc || exit 1
cp target/x86_64-pc-windows-msvc/release/SubCultureEnhanced.exe dist/
