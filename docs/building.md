# Building Pixelago

You need Rust 1.95 or newer (rustup fetches the version in `rust-toolchain.toml` by itself), and both repositories side
by side, because the app uses the engine's protocol crate. On Linux you also need ALSA's development files
(`libasound2-dev` on Debian and Ubuntu), for the sound of videos.

```
pixelago-engine/
pixelago/
```

## The app

```sh
cargo run --release                          # connects to the address in Preferences
cargo run --release -- ws://127.0.0.1:8190   # connects to this one
```

Unlike the packaged app, this build has no engine inside. Start one yourself first (see
[pixelago-engine](https://github.com/tjpa/pixelago-engine#run-it)), or give its command in
**Preferences > Engine > Command** and the app will start and stop it.

## The browser version

```sh
rustup target add wasm32-unknown-unknown           # run it in this folder: it is for the version pinned here
cargo install wasm-bindgen-cli --version 0.2.130   # must match the version in Cargo.lock
./build-web.sh
```

This fills `dist/`. Start the engine with `--web <this folder>/dist`, then open <http://127.0.0.1:8190/>.

While you work on it, `./watch-web.sh` rebuilds on every change and open pages reload themselves.

## The packages

The packages hold the app, the engine, the browser version and the licences of everything built into them.

For Linux (an AppImage and a tar.gz), you also need [appimagetool](https://github.com/AppImage/appimagetool):

```sh
APPIMAGETOOL=<appimagetool-x86_64.AppImage> ./build-linux.sh
```

For Windows, built on Linux with MinGW-w64 (`gcc-mingw-w64-x86-64` on Debian and Ubuntu) and `zip`:

```sh
rustup target add x86_64-pc-windows-gnu
./build-windows.sh
```

Both write to `dist-native/`.

## Checks

```sh
cargo fmt --all --check
cargo clippy --all-targets
cargo test
```

The app can also run by itself and save what it shows, which is handy for checking a change. This runs a workflow,
saves a screenshot and closes:

```sh
PIXELAGO_OPEN=<workflow.json> PIXELAGO_AUTORUN=1 PIXELAGO_SCREENSHOT=<shot.png> cargo run --release
```

| Variable | What it does |
| --- | --- |
| `PIXELAGO_OPEN` | opens a workflow, or an image Pixelago saved |
| `PIXELAGO_AUTORUN=1` | runs it once connected |
| `PIXELAGO_SAVE` | saves the image to this file, then closes |
| `PIXELAGO_SCREENSHOT` | saves a screenshot to this file, then closes |
| `PIXELAGO_SELECT`, `PIXELAGO_ZOOM` | selects a node by its id; sets the zoom |
| `PIXELAGO_BENCH=1` | measures the canvas's speed (in the browser: add `?bench` to the address) |

## Finding your way around

| Path | What's there |
| --- | --- |
| `src/app.rs`, `src/app/` | the window: menus, panels, queue, preferences, the Assistant |
| `src/canvas.rs`, `src/canvas/` | the node canvas: drawing and input |
| `src/editor.rs`, `src/editor/` | the workflow being edited and what a run sends |
| `src/conn.rs` | the connection to the engine |
| `src/clip.rs`, `src/clip/` | playing a video: its pictures, its sound and the clock they share |
| `src/engine_proc.rs`, `src/bundle.rs` | starting the engine that comes with the app |
| `src/theme.rs` | colours, type and controls ([DESIGN.md](../DESIGN.md) explains them) |
| `templates/` | the built-in templates and their images |

The app checks a workflow with the same code as the engine (`pixelago_protocol::graph_core`), so what it marks while
you edit is what the engine would say.
