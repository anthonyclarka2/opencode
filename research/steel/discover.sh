#!/bin/bash
# Run from packages/desktop. Use the exact runtime built by the desktop workspace.
set -eu
lab=../../research/steel
cargo build --locked -q -p opencode-plugin-runtime -p opencode-plugin-spec
mkdir -p "$lab/target"
rustc --edition 2024 -L dependency=target/debug/deps \
  --extern opencode_plugin_spec=target/debug/libopencode_plugin_spec.rlib \
  --extern opencode_plugin_runtime=target/debug/libopencode_plugin_runtime.rlib \
  "$lab/desktop.rs" -o "$lab/target/discover"
dir=$(mktemp -d "$lab/target/plugin.XXXXXXXX")
cp "$lab"/fixture/* "$dir/"
for entry in init.scm init.js; do
  if [ "$entry" = init.js ]; then
    sed 's/init.scm/init.js/' "$lab/fixture/plugin.toml" > "$dir/plugin.toml"
    printf '%s\n' '// JS control' > "$dir/init.js"
  fi
  before=$("$lab/target/discover" "$dir")
  printf '%s\n' "$before"
  printf '\n;; edited import\n' >> "$dir/theme.scm"
  after=$("$lab/target/discover" "$dir")
  test "$before" = "$after"
done
