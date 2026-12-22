# Sourced by the build scripts, from the repository's folder with ENGINE set: rustc writes source files' paths into a
# program (for its panic messages), and these flags have it write neutral names in place of this machine's folders.
if [ -z "${PIXELAGO_NEUTRAL_PATHS:-}" ]; then
  sep=$(printf '\037')   # (CARGO_ENCODED_RUSTFLAGS' separator: a folder's name may have spaces)
  flags=${CARGO_ENCODED_RUSTFLAGS:-$(printf '%s' "${RUSTFLAGS:-}" | tr -s ' ' "$sep")}
  for map in \
    "$(rustc --print sysroot)=rust" \
    "${CARGO_HOME:-$HOME/.cargo}=cargo" \
    "$(cd "$ENGINE" && pwd -P)=pixelago-engine" \
    "$(pwd -P)=pixelago"; do
    flags=${flags:+$flags$sep}--remap-path-prefix$sep$map
  done
  export CARGO_ENCODED_RUSTFLAGS="$flags" PIXELAGO_NEUTRAL_PATHS=1
fi
