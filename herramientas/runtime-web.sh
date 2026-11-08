#!/bin/sh
# Compila el runtime de Ara para la web: lo más pequeño posible, para fusionarlo con cada página (wasm-merge, ver
# herramientas/construir-ara.mjs de mixden.net).
#
# - Perfil `web` (Cargo.toml): opt-level "z", LTO, sin información de depuración.
# - `panic=immediate-abort`: sin el código que formatea los mensajes de los pánicos.
# - Característica `ligero`: las mayúsculas y minúsculas y el paso entre decimales y textos los hace el anfitrión
#   (JavaScript), así que no van dentro las tablas de Unicode ni las de los decimales. El cargador
#   (crates/ara_wasm/js/ara.mjs) ya da `__ara_convertir` y `__ara_a_decimal`.
#
# Necesita las fuentes de la biblioteca estándar (`rustup component add rust-src`). Uso:
#   herramientas/runtime-web.sh [destino]     (por defecto, target-web/ara_runtime.wasm)
set -e
cd "$(dirname "$0")/.."
destino="${1:-target-web/ara_runtime.wasm}"
RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Zunstable-options -Cpanic=immediate-abort" CARGO_TARGET_DIR=target-web \
    cargo build --profile web -p ara_runtime --features ligero --target wasm32-unknown-unknown -Zbuild-std=std,panic_abort
mkdir -p "$(dirname "$destino")"
cp target-web/wasm32-unknown-unknown/web/ara_runtime.wasm "$destino"
echo "runtime para la web: $destino ($(wc -c < "$destino") bytes)"
