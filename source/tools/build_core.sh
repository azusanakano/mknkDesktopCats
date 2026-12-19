#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
rustc="${RUSTC:-rustc}"
target=()
case "${1:?expected windows or host}" in
  windows) target=(--target x86_64-pc-windows-gnu) ;;
  host)
    case "$(uname -s)" in
      MINGW*|MSYS*) target=(--target x86_64-pc-windows-gnu -C link-self-contained=yes) ;;
    esac
    "$rustc" --edition=2024 "${target[@]}" --test src/rust/lib.rs -o build/rust_tests
    build/rust_tests
    ;;
  *) exit 2 ;;
esac
"$rustc" --edition=2024 "${target[@]}" --crate-type=staticlib --crate-name cats_core \
  -C panic=abort -C opt-level=3 -C codegen-units=1 -C lto=fat \
  src/rust/lib.rs -o "build/libcats_$1.a"
