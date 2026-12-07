#!/bin/sh
# Pone al día el compilador de Rau dentro de Falcon Engine: copia en `<falcon>/src/rau/` el compilador, el runtime
# (para los juegos exportados, que no llevan el compilador) y los cargadores de JavaScript.
#
# El compilador es el de Rust (`rau_web`, con `compilador-wasm.sh`) o, con `--en-rau`, el escrito en Rau
# (`compilador/web.rau`, con `compilador-rau.sh`: no necesita Rust). Los dos se llaman igual desde JavaScript
# (`compilador.mjs` distingue cuál le dan) y dan los mismos módulos, así que se copia con el mismo nombre,
# `rau_web.wasm`, y Falcon no cambia.
#
# Uso: herramientas/copiar-a-falcon.sh ruta/a/Falcon-engine [--en-rau]
set -e
if [ -z "$1" ] || [ ! -f "$1/src/rau/puente.js" ]; then
    echo "uso: $0 ruta/a/Falcon-engine [--en-rau] (la carpeta que tiene src/rau/puente.js)" >&2
    exit 1
fi
falcon="$(cd "$1" && pwd)"
cd "$(dirname "$0")/.."
if [ "$2" = --en-rau ]; then
    herramientas/compilador-rau.sh "$falcon/src/rau/rau_web.wasm"
else
    herramientas/compilador-wasm.sh "$falcon/src/rau/rau_web.wasm"
fi
cp crates/rau_wasm/js/rau.mjs crates/rau_wasm/js/compilador.mjs crates/rau_wasm/runtime/rau_runtime.wasm "$falcon/src/rau/"
echo "copiado a $falcon/src/rau/"
