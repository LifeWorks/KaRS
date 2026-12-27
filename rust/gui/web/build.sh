#!/bin/bash
# The browser build of the Kappa GUI (docs/rust-rewrite/GUI.md, step 15e):
# a static site in web/dist (index.html, worker.js, the app's and the
# engine's wasm modules and their wasm-bindgen glue). Serve it over HTTP,
# e.g. `python3 -m http.server -d web/dist 8080`.
#
#   web/build.sh            # profile wasm-release (fat LTO, -O3)
#   PROFILE=release web/build.sh
#
# Needs the wasm32-unknown-unknown target (rustup target add
# wasm32-unknown-unknown) and wasm-bindgen-cli of the same version as the
# wasm-bindgen crate of Cargo.lock (cargo install wasm-bindgen-cli
# --version <that version> --locked).
set -euo pipefail
cd "$(dirname "$0")/.."
PROFILE=${PROFILE:-wasm-release}
OUT=${OUT:-web/dist}
want=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/version = |"/, ""); print; exit }' Cargo.lock)
have=$(wasm-bindgen --version | awk '{ print $2 }')
if [ "$want" != "$have" ]; then
  echo "build.sh: wasm-bindgen $have, Cargo.lock wants $want (cargo install wasm-bindgen-cli --version $want --locked)" >&2
  exit 1
fi
cargo build --locked --profile "$PROFILE" --target wasm32-unknown-unknown -p kappa-gui-web -p kappa-gui-worker
dir=target/wasm32-unknown-unknown/$PROFILE
[ "$PROFILE" = dev ] && dir=target/wasm32-unknown-unknown/debug
mkdir -p "$OUT"
for m in kappa_gui_web kappa_gui_worker; do
  wasm-bindgen --target web --no-typescript --out-dir "$OUT" "$dir/$m.wasm"
done
cp web/index.html web/worker.js "$OUT"/
ls -l "$OUT"
