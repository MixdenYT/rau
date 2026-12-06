#!/bin/sh
# Compila el compilador de Rau (`crates/rau_web`, que lleva dentro el runtime) a WebAssembly, para usarlo desde
# JavaScript con `crates/rau_wasm/js/compilador.mjs` (por ejemplo, dentro del editor de Falcon Engine).
#
# Como `runtime-wasm.sh`: necesita `rustup target add wasm32-unknown-unknown`, o `RAU_BUILD_STD=1` con `rust-src`.
# Deja el resultado en `target/rau_web.wasm` (o en la ruta que se pase como primer argumento).
set -e
cd "$(dirname "$0")/.."
destino="${1:-target/rau_web.wasm}"
if [ -n "$RAU_BUILD_STD" ]; then
    RUSTC_BOOTSTRAP=1 cargo build --release -p rau_web --target wasm32-unknown-unknown -Zbuild-std=std,panic_abort
else
    cargo build --release -p rau_web --target wasm32-unknown-unknown
fi
mkdir -p "$(dirname "$destino")"
cp target/wasm32-unknown-unknown/release/rau_web.wasm "$destino"
echo "compilador: $destino ($(wc -c < "$destino") bytes)"
