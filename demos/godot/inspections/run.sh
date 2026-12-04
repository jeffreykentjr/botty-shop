#!/usr/bin/env bash
# Use an isolated import database. Only completed outputs are copied to the repository.
set -euo pipefail
proof_dir=$(cd "$(dirname "$0")" && pwd)
repo_dir=$(cd "$proof_dir/../../.." && pwd)
godot_bin=${GODOT_BIN:-godot}
work_dir=$(mktemp -d)
trap 'rm -rf -- "$work_dir"' EXIT
project_dir=$work_dir/project
result_dir=$work_dir/results
mkdir -p "$project_dir/assets" "$result_dir"
cp "$proof_dir/project.godot" "$proof_dir/proof.gd" "$proof_dir/proof.tscn" "$project_dir"
for asset in street-v1 rally-v1 rally-v2 rally-offset; do
    cp "$repo_dir/evidence/cars/$asset.glb" "$project_dir/assets/"
done
"$godot_bin" --headless --audio-driver Dummy --path "$project_dir" --import
for asset in street-v1 rally-v1 rally-v2 rally-offset; do
    test -s "$project_dir/assets/$asset.glb.import"
done
display_args=()
if [[ -n ${GODOT_DISPLAY_DRIVER:-} ]]; then
    display_args+=(--display-driver "$GODOT_DISPLAY_DRIVER")
fi
"$godot_bin" "${display_args[@]}" --audio-driver Dummy --path "$project_dir" -- --out "$result_dir"
test -s "$result_dir/evidence.json"
cp "$result_dir"/godot-*.png "$repo_dir/evidence/inspections/"
cp "$result_dir/evidence.json" "$repo_dir/evidence/inspections/godot.json"
