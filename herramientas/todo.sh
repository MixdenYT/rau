#!/bin/sh
# Rehace todo lo que se genera, en orden, después de cambiar el runtime o el compilador:
# el código de sistema de Linux (si hay `as`), el runtime de referencia (Rust → WebAssembly), el runtime en Rau,
# y la orden `rau` sin Rust (el punto fijo).
set -e
cd "$(dirname "$0")/.."
cargo build --release -q -p rau_cli
if command -v as >/dev/null && [ "$(uname -s)" = Linux ]; then
    RAU=./target/release/rau sh herramientas/sistema-linux.sh > /dev/null
fi
sh herramientas/runtime-wasm.sh
sh herramientas/runtime-rau.sh
sh herramientas/rau-propio.sh
