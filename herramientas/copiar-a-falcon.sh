#!/bin/sh
# Pone al día el compilador de Rau dentro de Falcon Engine: copia en `<falcon>/src/rau/` el compilador, el runtime
# (para los juegos exportados, que no llevan el compilador) y los cargadores de JavaScript.
#
# El compilador es el escrito en Rau (`compilador/web.rau`, con `compilador-rau.sh`). Se copia con el nombre que
# Falcon ya usa, `rau_web.wasm`.
#
# Uso: herramientas/copiar-a-falcon.sh ruta/a/Falcon-engine
set -e
if [ -z "$1" ] || [ ! -f "$1/src/rau/puente.js" ]; then
    echo "uso: $0 ruta/a/Falcon-engine (la carpeta que tiene src/rau/puente.js)" >&2
    exit 1
fi
falcon="$(cd "$1" && pwd)"
cd "$(dirname "$0")/.."
herramientas/compilador-rau.sh "$falcon/src/rau/rau_web.wasm"
cp runtime/js/rau.mjs runtime/js/compilador.mjs runtime/wasm/rau_runtime.wasm "$falcon/src/rau/"
echo "copiado a $falcon/src/rau/"
