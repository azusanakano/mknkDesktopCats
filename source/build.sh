#!/usr/bin/env bash
set -euo pipefail

project_dir="$(cd "$(dirname "$0")" && pwd)"
build_dir="$project_dir/build"
dist_dir="$project_dir/dist"
node_bin="${CODEX_PRIMARY_RUNTIME_NODE:-node}"
node_modules="${CODEX_PRIMARY_RUNTIME_NODE_MODULES:-}"

mkdir -p "$build_dir/imports" "$build_dir/assets" "$dist_dir"
bash "$project_dir/tools/build_core.sh" windows
if [[ -n "$node_modules" ]]; then
  export NODE_PATH="$node_modules"
fi

icon_dir="$project_dir/art_source/icon"
"$node_bin" "$project_dir/tools/build_app_icon.mjs" "$icon_dir/mknkDesktopCats.png" "$icon_dir/mknkDesktopCats.ico"
python3 "$project_dir/tools/build_version.py"

"$node_bin" "$project_dir/tools/build_assets.mjs" \
  "$project_dir/art_source/reference" "$build_dir/assets"

"$node_bin" "$project_dir/tools/make_import_libs.mjs" "$build_dir/imports"
for dll in kernel32 user32 gdi32 shell32 advapi32; do
  gcc -c -m64 -mabi=ms -mcmodel=large -mno-red-zone -ffreestanding -fno-builtin \
    -fno-stack-protector -fno-asynchronous-unwind-tables -fno-unwind-tables \
    -fno-ident -fno-pie -fcf-protection=none -O2 -Wall -Wextra \
    "$build_dir/imports/stub_${dll}.c" -o "$build_dir/imports/stub_${dll}.o"
  ld -mi386pep --shared --entry 0 --out-implib "$build_dir/imports/lib${dll}.a" \
    --export-all-symbols -o "$build_dir/imports/${dll}.dll" "$build_dir/imports/stub_${dll}.o"
done

gcc -c -std=gnu11 -m64 -mabi=ms -mcmodel=large -mno-red-zone -fshort-wchar \
  -ffreestanding -fno-builtin -fno-stack-protector -fno-asynchronous-unwind-tables \
  -fno-unwind-tables -fno-ident -fno-pie -fno-exceptions -fcf-protection=none \
  -O2 -Wall -Wextra \
  -I"$project_dir/src" "$project_dir/src/main.c" -o "$build_dir/main.o"

(cd "$build_dir/assets" && ld -r -b binary sprites.rle -o "$build_dir/sprites_blob.o")

ld -mi386pep --subsystem windows --entry WinMainCRTStartup --image-base 0x140000000 \
  --disable-runtime-pseudo-reloc --disable-auto-import --dynamicbase --nxcompat \
  --strip-all --no-insert-timestamp \
  -o "$dist_dir/mknkDesktopCats.exe" "$build_dir/main.o" "$build_dir/libcats_windows.a" \
  "$build_dir/sprites_blob.o" "$build_dir/version_resource.o" \
  "$build_dir/imports/libkernel32.a" "$build_dir/imports/libuser32.a" \
  "$build_dir/imports/libgdi32.a" "$build_dir/imports/libshell32.a" \
  "$build_dir/imports/libadvapi32.a"

echo "built: $dist_dir/mknkDesktopCats.exe"
