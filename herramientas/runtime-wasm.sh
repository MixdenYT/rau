#!/bin/sh
# Compila el runtime de Rau escrito en Rust (`crates/rau_runtime`) a WebAssembly y lo copia a
# `crates/rau_wasm/runtime/rust/`. Ya no es el que va con los programas (ese es el escrito en Rau, ver
# `runtime-rau.sh`): es la referencia con la que se compara, y de donde salen las firmas. Antes: de donde
# lo toma `rau_wasm` (lo lleva dentro y lo escribe junto a cada programa compilado). También compila la variante
# de consola, `rau_runtime_sistema.wasm`.
#
# Necesita el objetivo `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`). Si no se puede
# instalar, con las fuentes de la biblioteca estándar (`rust-src`) también vale: `RAU_BUILD_STD=1 herramientas/runtime-wasm.sh`.
set -e
cd "$(dirname "$0")/.."
# Compila el runtime (con las características que se le pasen) y lo copia con ese nombre.
compilar() {
    destino="crates/rau_wasm/runtime/rust/$1"
    shift
    if [ -n "$RAU_BUILD_STD" ]; then
        RUSTC_BOOTSTRAP=1 cargo build --release -p rau_runtime --target wasm32-unknown-unknown -Zbuild-std=std,panic_abort "$@"
    else
        cargo build --release -p rau_runtime --target wasm32-unknown-unknown "$@"
    fi
    cp target/wasm32-unknown-unknown/release/rau_runtime.wasm "$destino"
    echo "runtime: $destino ($(wc -c < "$destino") bytes)"
}
# El de consola: los archivos y la entrada los da el anfitrión (Node). Es el que usa el compilador de Rau cuando se
# ejecuta compilado a WebAssembly (`compilador/`); exporta lo mismo que el normal.
compilar rau_runtime_sistema.wasm --features sistema
# El normal, que es el que va con cada programa. Se compila el último para que quede en `target/`.
compilar rau_runtime.wasm
# Huella de las fuentes del runtime: la prueba `runtime_al_dia` de `rau_wasm` avisa si se cambian sin recompilarlo.
python3 - <<'PY'
import glob
h = 0xcbf29ce484222325
for ruta in sorted(glob.glob('crates/rau_runtime/src/*.rs')) + ['crates/rau_runtime/Cargo.toml']:
    for b in open(ruta, 'rb').read().replace(b'\r\n', b'\n'):
        h = ((h ^ b) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
open('crates/rau_wasm/runtime/rust/huella.txt', 'w').write(f'{h:016x}\n')
PY
# Las firmas de sus funciones, en texto: con ellas se compila el runtime escrito en Rau (`runtime-rau.sh`).
printf '%s\n' "firmas_de crates/rau_wasm/runtime/rust/rau_runtime_sistema.wasm runtime/firmas.txt" |
    cargo run --release -q -p rau_cli -- compilador/rau.rau | grep -v '^=== fin$\|^hecho$' || true
