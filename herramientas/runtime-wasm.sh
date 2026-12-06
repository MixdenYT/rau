#!/bin/sh
# Compila el runtime de Ara escrito en Rust (`crates/ara_runtime`) a WebAssembly y lo copia a
# `crates/ara_wasm/runtime/rust/`. Ya no es el que va con los programas (ese es el escrito en Ara, ver
# `runtime-ara.sh`): es la referencia con la que se compara, y de donde salen las firmas. Antes: de donde
# lo toma `ara_wasm` (lo lleva dentro y lo escribe junto a cada programa compilado). También compila la variante
# de consola, `ara_runtime_sistema.wasm`.
#
# Necesita el objetivo `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`). Si no se puede
# instalar, con las fuentes de la biblioteca estándar (`rust-src`) también vale: `ARA_BUILD_STD=1 herramientas/runtime-wasm.sh`.
set -e
cd "$(dirname "$0")/.."
# Compila el runtime (con las características que se le pasen) y lo copia con ese nombre.
compilar() {
    destino="crates/ara_wasm/runtime/rust/$1"
    shift
    if [ -n "$ARA_BUILD_STD" ]; then
        RUSTC_BOOTSTRAP=1 cargo build --release -p ara_runtime --target wasm32-unknown-unknown -Zbuild-std=std,panic_abort "$@"
    else
        cargo build --release -p ara_runtime --target wasm32-unknown-unknown "$@"
    fi
    cp target/wasm32-unknown-unknown/release/ara_runtime.wasm "$destino"
    echo "runtime: $destino ($(wc -c < "$destino") bytes)"
}
# El de consola: los archivos y la entrada los da el anfitrión (Node). Es el que usa el compilador de Ara cuando se
# ejecuta compilado a WebAssembly (`compilador/`); exporta lo mismo que el normal.
compilar ara_runtime_sistema.wasm --features sistema
# El normal, que es el que va con cada programa. Se compila el último para que quede en `target/`.
compilar ara_runtime.wasm
# Huella de las fuentes del runtime: la prueba `runtime_al_dia` de `ara_wasm` avisa si se cambian sin recompilarlo.
python3 - <<'PY'
import glob
h = 0xcbf29ce484222325
for ruta in sorted(glob.glob('crates/ara_runtime/src/*.rs')) + ['crates/ara_runtime/Cargo.toml']:
    for b in open(ruta, 'rb').read().replace(b'\r\n', b'\n'):
        h = ((h ^ b) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
open('crates/ara_wasm/runtime/rust/huella.txt', 'w').write(f'{h:016x}\n')
PY
