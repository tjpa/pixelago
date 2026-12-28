#!/bin/sh
# Builds the Linux app with the engine inside it, into dist-native/: pixelago-<version>-linux-x86_64.AppImage and
# pixelago-<version>-linux-x86_64.tar.gz (the same files, with install.sh); the version is Cargo.toml's.
#
# Needs, besides cargo:
# - the engine's repository beside this one (../pixelago-engine);
# - appimagetool, given as APPIMAGETOOL (its own AppImage: the runtime is taken from it, so nothing is downloaded);
# - for the browser build (made anew each time, into dist/): the wasm32-unknown-unknown target and wasm-bindgen; without
#   them the package leaves the browser version out.
#
# The package's layout is the one src/bundle.rs looks for: usr/bin/pixelago, usr/lib/pixelago/engine/,
# usr/lib/pixelago/web/. The licences (gathered by tools/licences) are in usr/share/licenses/pixelago/. CUDA's libraries are not in it: the app finds them, or fetches them at first start.
set -e
cd "$(dirname "$0")"
ENGINE=${ENGINE:-../pixelago-engine}
: "${APPIMAGETOOL:?set APPIMAGETOOL to appimagetool-x86_64.AppImage}"
[ -f "$APPIMAGETOOL" ] || { echo "missing: $APPIMAGETOOL" >&2; exit 1; }

. tools/neutral-paths.sh
cargo build --release
(cd "$ENGINE" && cargo build --release --bin pixelago-server)

OUT=$(pwd)/dist-native
WORK=$OUT/work
rm -rf "$WORK"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
NAME=pixelago-$VERSION-linux-x86_64
# (Linux packages of other versions, or under the old names, are not this build's)
mkdir -p "$OUT"
rm -f "$OUT"/pixelago-*-linux-x86_64.AppImage "$OUT"/pixelago-*-linux-x86_64.tar.gz "$OUT/Pixelago-x86_64.AppImage" "$OUT/pixelago-linux-x86_64.tar.gz"
APP=$WORK/Pixelago.AppDir
LIB=$APP/usr/lib/pixelago
mkdir -p "$APP/usr/bin" "$LIB/engine" "$APP/usr/share/applications" "$APP/usr/share/icons/hicolor/256x256/apps"

install -m 755 target/release/pixelago-frontend "$APP/usr/bin/pixelago"
install -m 755 "$ENGINE/target/release/pixelago-server" "$LIB/engine/pixelago-server"
strip "$APP/usr/bin/pixelago" "$LIB/engine/pixelago-server"
# (the browser build is made anew, so it is this version's; without its tools the package leaves it out)
if command -v wasm-bindgen >/dev/null && rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
  ./build-web.sh >/dev/null
  mkdir -p "$LIB/web" && cp -r dist/. "$LIB/web/"
else
  echo "no wasm32 target or wasm-bindgen: the package leaves the browser build out" >&2
fi

cargo run --quiet --release -p licences -- "$ENGINE" x86_64-unknown-linux-gnu "$APP/usr/share/licenses/pixelago"

cat > "$APP/pixelago.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Pixelago
Comment=Node-based image generation
Exec=pixelago
Icon=pixelago
Terminal=false
Categories=Graphics;
StartupWMClass=pixelago
EOF
cp "$APP/pixelago.desktop" "$APP/usr/share/applications/"
cp assets/icons/pixelago.png "$APP/pixelago.png"
cp assets/icons/pixelago.png "$APP/usr/share/icons/hicolor/256x256/apps/pixelago.png"
cat > "$APP/AppRun" <<'EOF'
#!/bin/sh
# Runs Pixelago from inside the AppImage; arguments (an engine address) pass through.
here="$(dirname "$(readlink -f "$0")")"
exec "$here/usr/bin/pixelago" "$@"
EOF
chmod +x "$APP/AppRun"

# the AppImage: its runtime is the start of appimagetool's own file
OFF=$("$APPIMAGETOOL" --appimage-offset)
head -c "$OFF" "$APPIMAGETOOL" > "$WORK/runtime"
ARCH=x86_64 "$APPIMAGETOOL" --appimage-extract-and-run --runtime-file "$WORK/runtime" -n "$APP" "$OUT/$NAME.AppImage"

# the tarball: the same files, an installer and a note
TAR=$WORK/$NAME
mkdir -p "$TAR"
cp -r "$APP/usr" "$TAR/"
cp "$APP/pixelago.desktop" "$APP/pixelago.png" "$TAR/"
cat > "$TAR/install.sh" <<'EOF'
#!/bin/sh
# Installs Pixelago for this user: its files in ~/.local/share/pixelago/app, the program in ~/.local/bin, a menu entry.
set -e
here="$(cd "$(dirname "$0")" && pwd)"
app="$HOME/.local/share/pixelago/app"
rm -rf "$app" && mkdir -p "$app" "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/256x256/apps"
cp -r "$here/usr" "$app/"
ln -sf "$app/usr/bin/pixelago" "$HOME/.local/bin/pixelago"
cp "$here/pixelago.png" "$HOME/.local/share/icons/hicolor/256x256/apps/pixelago.png"
sed "s|^Exec=pixelago|Exec=$app/usr/bin/pixelago|" "$here/pixelago.desktop" > "$HOME/.local/share/applications/pixelago.desktop"
echo "Installed: $HOME/.local/bin/pixelago (and Pixelago in the applications menu)."
EOF
chmod +x "$TAR/install.sh"
cat > "$TAR/README.txt" <<'EOF'
Pixelago (Linux, x86-64), with its engine

Install:  ./install.sh          (or run ./usr/bin/pixelago directly)
Remove:   rm -r ~/.local/share/pixelago/app ~/.local/bin/pixelago ~/.local/share/applications/pixelago.desktop

Needs: glibc 2.39 or newer (Ubuntu 24.04, Debian 13, Fedora 40 or later), an NVIDIA GPU with driver 580 or newer,
an X11 or Wayland desktop, and ALSA's library (libasound.so.2, which desktops come with). NVIDIA's CUDA 13 libraries
are used if installed; if not, the app offers to fetch them (about 460 MB) into ~/.local/share/pixelago/cuda-13.

At first start the app asks where to keep its models: a new folder, or a models folder you already have. It downloads
models as you need them. It starts its engine when none answers and stops it when it quits. Images go to ~/Pictures/Pixelago; graphs and inputs to ~/.local/share/pixelago.

Pixelago is free software (GPL-3.0-or-later). Its licence, and those of what is built into it, are in
usr/share/licenses/pixelago.
EOF
(cd "$WORK" && tar czf "$OUT/$NAME.tar.gz" "$NAME")
rm -rf "$WORK"
ls -la "$OUT"
