#!/bin/sh
# Compila a WebAssembly el compilador de Rau escrito en Rau (`compilador/web.rau`), para usarlo desde JavaScript
# con `crates/rau_wasm/js/compilador.mjs` (por ejemplo, dentro del editor de Falcon Engine). Hace lo mismo que
# `compilador-wasm.sh` sin Rust: solo necesita una `rau` escrita en Rau ya compilada (`rau-propio`).
#
# El archivo lleva dentro los dos runtimes: el de consola, con el que se ejecuta el propio compilador (en la
# sección `rau.runtime`), y el de los programas que compila.
#
# Uso: herramientas/compilador-rau.sh [destino] [rau]
#      (por defecto, target/rau_compilador.wasm y target/rau-propio/rau)
set -e
cd "$(dirname "$0")/.."
destino="${1:-target/rau_compilador.wasm}"
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN* | Windows_NT) ext=.exe ;;
    *) ext= ;;
esac
rau="${2:-target/rau-propio/rau$ext}"
if [ ! -x "$rau" ]; then
    echo "error: no hay una rau en $rau (descarga rau-propio de una publicación, o usa herramientas/rau-propio.sh)" >&2
    exit 1
fi
obra="target/compilador-rau.$$"
mkdir -p "$(dirname "$destino")"
"$rau" wasm compilador/web.rau -o "$obra" > /dev/null
"$rau" compilar herramientas/unir_wasm.rau -o "$obra/unir$ext" > /dev/null
"$obra/unir$ext" "$obra/programa.wasm" crates/rau_wasm/runtime/rau_runtime_sistema.wasm "$destino"
rm -rf "$obra"
echo "compilador: $destino ($(wc -c < "$destino") bytes)"
