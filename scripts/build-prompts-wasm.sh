#!/usr/bin/env bash
# Builds ella-prompts for the prompt playground: compiles
# src-tauri/crates/ella-prompts-wasm to WebAssembly and has wasm-bindgen
# write its Deno module into supabase/functions/ella-playground/wasm/, which
# git leaves out. Run before the playground's tests and before every deploy,
# so the playground always asks what the app on main asks.
#
#   ./scripts/build-prompts-wasm.sh
#
# Needs the wasm32-unknown-unknown target and the wasm-bindgen CLI at exactly
# the version the crate pins:
#
#   rustup target add wasm32-unknown-unknown
#   cargo install wasm-bindgen-cli --version <version> --locked
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
crate="$root/src-tauri/crates/ella-prompts-wasm"
out="$root/supabase/functions/ella-playground/wasm"

want="$(sed -n 's/^wasm-bindgen = "=\(.*\)"$/\1/p' "$crate/Cargo.toml")"
have="$(wasm-bindgen --version 2>/dev/null | awk '{print $2}' || true)"
if [ "$have" != "$want" ]; then
  echo "wasm-bindgen $want is needed, found ${have:-none}:" >&2
  echo "  cargo install wasm-bindgen-cli --version $want --locked" >&2
  exit 1
fi

cargo build --manifest-path "$root/src-tauri/Cargo.toml" -p ella-prompts-wasm \
  --target wasm32-unknown-unknown --release
rm -rf "$out"
wasm-bindgen --target deno --out-dir "$out" \
  "$root/src-tauri/target/wasm32-unknown-unknown/release/ella_prompts_wasm.wasm"
echo "wrote $out"
