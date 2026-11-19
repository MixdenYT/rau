#!/bin/sh
# Pone al día el compilador de Ara dentro de Falcon Engine: compila `ara_web` a WebAssembly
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
herramientas/compilador-wasm.sh "$falcon/src/ara/ara_web.wasm"
cp crates/ara_wasm/js/ara.mjs crates/ara_wasm/js/compilador.mjs crates/ara_wasm/runtime/ara_runtime.wasm "$falcon/src/ara/"
echo "copiado a $falcon/src/ara/"
