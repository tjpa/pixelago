#!/bin/sh
# Rebuilds the browser version (./build-web.sh) whenever a source changes, then writes dist/dev-reload: a page opened
# while this runs reloads itself on each new build (the engine reads dist/ from disk on each request). Watches src/,
# web/, assets/, templates/, the protocol crate and Cargo.toml/Cargo.lock, checking once a second. Stop it with Ctrl-C.
#
#     ./watch-web.sh
cd "$(dirname "$0")"
stamp=target/watch-web.stamp
mkdir -p target
watched="src web assets templates ../pixelago-engine/protocol/src ../pixelago-engine/protocol/Cargo.toml Cargo.toml Cargo.lock"

build() {
    start=$(date +%s)
    touch "$stamp"
    if ./build-web.sh > target/watch-web.log 2>&1; then
        date +%s%N > dist/dev-reload
        echo "$(date +%T) built in $(($(date +%s) - start)) s: the page reloads"
    else
        echo "$(date +%T) build failed:"
        grep -E -A12 '^(error|warning: unused)' target/watch-web.log | head -40
    fi
}

echo "watching for changes (Ctrl-C to stop)"
build
while :; do
    sleep 1
    # shellcheck disable=SC2086 # (the list is meant to split)
    if [ -n "$(find $watched -newer "$stamp" -type f -print -quit 2>/dev/null)" ]; then
        build
    fi
done
