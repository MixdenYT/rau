#!/bin/sh
# Pone al día el compilador de Rau dentro de Falcon Engine: compila `rau_web` a WebAssembly
# (`compilador-wasm.sh`) y copia en `<falcon>/src/ara/` el compilador, el runtime (para los juegos exportados,
# que no llevan el compilador) y los cargadores de JavaScript.
# Uso: herramientas/copiar-a-falcon.sh ruta/a/Falcon-engine
set -e
if [ -z "$1" ] || [ ! -f "$1/src/ara/puente.js" ]; then
    echo "uso: $0 ruta/a/Falcon-engine (la carpeta que tiene src/ara/puente.js)" >&2
    exit 1
fi
falcon="$(cd "$1" && pwd)"
cd "$(dirname "$0")/.."
herramientas/compilador-wasm.sh "$falcon/src/ara/rau_web.wasm"
cp crates/rau_wasm/js/rau.mjs crates/rau_wasm/js/compilador.mjs crates/rau_wasm/runtime/rau_runtime.wasm "$falcon/src/ara/"
echo "copiado a $falcon/src/ara/"
