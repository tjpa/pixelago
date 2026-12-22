#!/bin/sh
# Builds the Windows app (x86-64) with the engine inside it, into dist-native/pixelago-<version>-windows-x86_64.zip
# (the version is Cargo.toml's).
#
# Cross-builds from Linux with MinGW (or runs on Windows under Git Bash or MSYS2, with the same target). Needs,
# besides cargo:
# - the Rust target: rustup target add x86_64-pc-windows-gnu;
# - MinGW-w64's C compiler for it (x86_64-w64-mingw32-gcc: Debian/Ubuntu package gcc-mingw-w64-x86-64), for the
#   engine's zlib and Oniguruma, and its windres (it comes with the compiler), for the program's icon;
# - the engine's repository beside this one (../pixelago-engine);
# - zip;
# - MinGW-w64's licence, for the package (tools/licences gathers them all): /usr/share/doc/mingw-w64-common/copyright,
#   or the file MINGW_LICENCE names;
# - for the browser build (so a browser can use the engine too): dist/ when it is newer than every source it is made
#   from (as build-linux.sh has just made it), else made anew here, which needs the wasm32-unknown-unknown target
#   and wasm-bindgen; without them the package leaves the browser version out rather than ship an older one.
#
# The zip's layout is the one src/bundle.rs looks for on Windows: Pixelago\pixelago.exe, Pixelago\engine\
# (pixelago-server.exe), Pixelago\web\, Pixelago\licences\. CUDA's libraries are not in it: the app finds them (a CUDA 13 toolkit,
# or PATH), or fetches them at first start.
set -e
cd "$(dirname "$0")"
ENGINE=${ENGINE:-../pixelago-engine}
TARGET=${TARGET:-x86_64-pc-windows-gnu}
command -v zip >/dev/null || { echo "missing: zip" >&2; exit 1; }
WINDRES=${WINDRES:-$(command -v x86_64-w64-mingw32-windres || command -v windres || true)}
[ -n "$WINDRES" ] || { echo "missing: MinGW-w64's windres (the program's icon)" >&2; exit 1; }
export WINDRES

. tools/neutral-paths.sh
cargo build --release --target "$TARGET"
(cd "$ENGINE" && cargo build --release --target "$TARGET" --bin pixelago-server)

OUT=$(pwd)/dist-native
WORK=$OUT/work-windows
rm -rf "$WORK"
APP=$WORK/Pixelago
mkdir -p "$APP/engine"

cp "target/$TARGET/release/pixelago-frontend.exe" "$APP/pixelago.exe"
cp "$ENGINE/target/$TARGET/release/pixelago-server.exe" "$APP/engine/pixelago-server.exe"
STRIP=${STRIP:-x86_64-w64-mingw32-strip}
if command -v "$STRIP" >/dev/null; then
  "$STRIP" "$APP/pixelago.exe" "$APP/engine/pixelago-server.exe"
fi
# the browser build: dist/ only if nothing it is made from changed since it was made
web_fresh() {
  [ -f dist/index.html ] && [ -f dist/pixelago-frontend_bg.wasm ] || return 1
  [ -z "$(find src assets templates web Cargo.toml Cargo.lock "$ENGINE/protocol/src" "$ENGINE/protocol/Cargo.toml" \
    -newer dist/pixelago-frontend_bg.wasm -print 2>/dev/null | head -n 1)" ]
}
if ! web_fresh && command -v wasm-bindgen >/dev/null && rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
  ./build-web.sh >/dev/null
fi
if web_fresh; then
  mkdir -p "$APP/web" && cp -r dist/. "$APP/web/"
elif [ -f dist/index.html ]; then
  echo "dist/ is older than its sources and there is no wasm32 target or wasm-bindgen to make it anew: the package leaves the browser build out" >&2
else
  echo "no dist/ and no wasm32 target or wasm-bindgen: the package leaves the browser build out" >&2
fi

cargo run --quiet --release -p licences -- "$ENGINE" "$TARGET" "$APP/licences"

# (CRLF line ends, for Notepad)
sed 's/$/\r/' > "$APP/README.txt" <<'EOF'
Pixelago (Windows, x86-64), with its engine

Run: pixelago.exe (unpack the whole folder anywhere; nothing is installed).
Remove: delete the folder, and %LOCALAPPDATA%\pixelago (graphs, inputs, fetched CUDA libraries, compiled kernels)
and %APPDATA%\pixelago (settings) if you want those gone too.

Needs: Windows 10 or 11 (x86-64), an NVIDIA GPU with driver 580 or newer. NVIDIA's CUDA 13 libraries are used if
installed (a CUDA 13 toolkit); if not, the app offers to fetch them (about 440 MB) into
%LOCALAPPDATA%\pixelago\cuda-13.

At first start the app asks where to keep its models: a new folder, or a models folder you already have. It downloads
models as you need them. It starts its engine when none answers and stops it when it quits. Images go to your Pictures folder's Pixelago; graphs and inputs to
%LOCALAPPDATA%\pixelago.

Pixelago is free software (GPL-3.0-or-later). Its licence, and those of what is built into it, are in the licences
folder.
EOF

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
ZIP=$OUT/pixelago-$VERSION-windows-x86_64.zip
# (Windows packages of other versions, or under the old name, are not this build's)
rm -f "$OUT"/pixelago-*-windows-x86_64.zip "$OUT/pixelago-windows-x86_64.zip"
(cd "$WORK" && zip -qr9 "$ZIP" Pixelago)
rm -rf "$WORK"
ls -la "$ZIP"
