#!/bin/sh
# Compila el runtime de Ara (`crates/ara_runtime`) a WebAssembly y lo copia a `crates/ara_wasm/runtime/`, de donde
# lo toma `ara_wasm` (lo lleva dentro y lo escribe junto a cada programa compilado).
#
# Necesita el objetivo `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`). Si no se puede
# instalar, con las fuentes de la biblioteca estándar (`rust-src`) también vale: `ARA_BUILD_STD=1 herramientas/runtime-wasm.sh`.
set -e
cd "$(dirname "$0")/.."
if [ -n "$ARA_BUILD_STD" ]; then
    RUSTC_BOOTSTRAP=1 cargo build --release -p ara_runtime --target wasm32-unknown-unknown -Zbuild-std=std,panic_abort
else
    cargo build --release -p ara_runtime --target wasm32-unknown-unknown
fi
cp target/wasm32-unknown-unknown/release/ara_runtime.wasm crates/ara_wasm/runtime/ara_runtime.wasm
echo "runtime: crates/ara_wasm/runtime/ara_runtime.wasm ($(wc -c < crates/ara_wasm/runtime/ara_runtime.wasm) bytes)"
# Huella de las fuentes del runtime: la prueba `runtime_al_dia` de `ara_wasm` avisa si se cambian sin recompilarlo.
python3 - <<'PY'
import glob
h = 0xcbf29ce484222325
for ruta in sorted(glob.glob('crates/ara_runtime/src/*.rs')) + ['crates/ara_runtime/Cargo.toml']:
    for b in open(ruta, 'rb').read().replace(b'\r\n', b'\n'):
        h = ((h ^ b) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
open('crates/ara_wasm/runtime/huella.txt', 'w').write(f'{h:016x}\n')
PY
