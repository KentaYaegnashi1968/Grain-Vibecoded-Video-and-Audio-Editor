#!/usr/bin/env bash
# Build the Goose compiler (https://github.com/aardappel/goose) and print
# the path to the `goose` executable as GOOSE_BIN for `cargo build
# --features goose`. Goose emits C and is built with CMake + a C/C++ compiler.
set -euo pipefail

SRC="${GOOSE_SRC:-${TMPDIR:-/tmp}/goose-src}"
if [ ! -d "$SRC/.git" ]; then
  git clone --depth=1 https://github.com/aardappel/goose "$SRC"
fi

cmake -S "$SRC" -B "$SRC/build" -DCMAKE_BUILD_TYPE=Release -DGOOSE_BUILTIN_LIBS=all
cmake --build "$SRC/build" --config Release

BIN="$SRC/build/goose"
if [ ! -x "$BIN" ]; then
  echo "goose binary not found at $BIN" >&2
  exit 1
fi

echo "GOOSE_BIN=$BIN"
echo "Now build Grain with real Goose + Rust DSP kernels:" >&2
echo "  GOOSE_BIN=$BIN cargo build --release --features goose" >&2
