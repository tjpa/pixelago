#!/bin/sh
# Builds the browser version into dist/: the WebAssembly app, its JavaScript glue (wasm-bindgen), and index.html.
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-bindgen-cli --version <the lockfile's wasm-bindgen>.
# The engine serves dist/ with `pixelago-server --web <this folder>/dist`.
set -e
cd "$(dirname "$0")"
ENGINE=${ENGINE:-../pixelago-engine}
. tools/neutral-paths.sh
cargo build --release --target wasm32-unknown-unknown
# (into a side folder of this build's own, then moved in, so a page loaded mid-build never gets half a file and two
# builds at once don't share one)
out=target/web-out-$$
wasm-bindgen --target web --no-typescript --out-dir "$out" target/wasm32-unknown-unknown/release/pixelago-frontend.wasm
mkdir -p dist
cp -r "$out/snippets" dist/
mv "$out/pixelago-frontend_bg.wasm" "$out/pixelago-frontend.js" dist/
rm -r "$out"
cp web/index.html dist/
: > dist/dev-reload   # (empty: the page doesn't watch for builds; ./watch-web.sh writes each build's time into it)
rm -f dist/graph-check.mjs   # (older builds loaded the graph check from it; the app now carries the check)
ls -la dist
