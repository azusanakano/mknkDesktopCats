#!/usr/bin/env bash
set -euo pipefail
unset PYTHONOPTIMIZE
project_dir="$(cd "$(dirname "$0")/.." && pwd)"
node_bin="${CODEX_PRIMARY_RUNTIME_NODE:-node}"

mkdir -p "$project_dir/build"
bash "$project_dir/tools/build_core.sh" host

for name in layout animation behavior gesture reference render settings version_ui app_icon; do
  test_bin="$project_dir/build/${name}_test"
  gcc -std=gnu11 -O2 -Wall -Wextra -Wno-unused-function -fshort-wchar -DMKNK_UNIT_TEST \
    -I"$project_dir/src" "$project_dir/tests/${name}_test.c" "$project_dir/build/libcats_host.a" -o "$test_bin"
  "$test_bin"
done
gcc -std=gnu11 -O2 -Wall -Wextra -I"$project_dir/src" "$project_dir/tests/core_compat.c" \
  "$project_dir/build/libcats_host.a" -o "$project_dir/build/core_compat"
"$node_bin" "$project_dir/tests/verify_assets.mjs" "$project_dir/build/assets/sprites.rle"
"$node_bin" "$project_dir/tests/verify_app_icon.mjs"
"$node_bin" "$project_dir/tests/verify_reference.mjs" "$project_dir" "${1:-}"
"$node_bin" "$project_dir/tests/verify_rest.mjs" "$project_dir"
"$node_bin" "$project_dir/tests/verify_preserved.mjs" "$project_dir"
python3 "$project_dir/tests/verify_version.py" "$project_dir"
python3 "$project_dir/tests/verify_pe.py" "$project_dir/dist/mknkDesktopCats.exe"
python3 -B "$project_dir/tests/verify_package.py"

dll_count="$(objdump -p "$project_dir/dist/mknkDesktopCats.exe" | grep -c 'DLL Name:')"
test "$dll_count" -eq 5
cp "$project_dir/build/reference-validation.json" "$project_dir/tests/validation-report.json"
echo "all static tests passed"
