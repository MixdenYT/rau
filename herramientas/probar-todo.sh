#!/bin/sh
# Pasa todas las pruebas del repositorio, una detrás de otra, y dice al final cuáles fallaron.
# Se fía del código de salida de cada una (no de buscar palabras en lo que escriben), así que un fallo no se
# puede quedar escondido. Antes hay que tenerlo todo construido: `sh herramientas/todo.sh`,
# `sh herramientas/compilador-rau.sh` y `sh herramientas/compilador-wasm.sh`.
#
#   sh herramientas/probar-todo.sh            todas
#   sh herramientas/probar-todo.sh --rapido   sin las pruebas al azar
cd "$(dirname "$0")/.." || exit 1
fallos=""
paso() {
    nombre=$1
    shift
    printf '== %s\n' "$nombre"
    if "$@" > target/probar-todo.txt 2>&1; then
        tail -n 1 target/probar-todo.txt
    else
        tail -n 40 target/probar-todo.txt
        fallos="$fallos
  - $nombre"
    fi
}
mkdir -p target
paso "cargo test" cargo test --release --workspace --no-fail-fast --locked
paso "pruebas sin Rust" sh herramientas/probar-sin-rust.sh
paso "casos del lenguaje, con la rau escrita en Rau" target/rau-propio/rau pruebas/probar.rau
paso "diagnósticos, con la rau escrita en Rau" target/rau-propio/rau pruebas/probar.rau target/rau-propio/rau pruebas/diagnosticos.txt
paso "la red, con la rau escrita en Rau" target/rau-propio/rau pruebas/red.rau
paso "la documentación de las integradas" target/rau-propio/rau pruebas/documentacion.rau
paso "la orden rau, desde fuera" target/rau-propio/rau pruebas/orden.rau
paso "el servidor de lenguaje" target/rau-propio/rau pruebas/lsp.rau
paso "la web (y sus enlaces)" target/rau-propio/rau web/construir.rau target/pruebas_web
paso "programas en el navegador" node herramientas/probar-navegador.mjs
paso "compilador para JavaScript" node herramientas/probar-compilador-web.mjs
if [ "$1" != "--rapido" ]; then
    paso "los dos compiladores, al azar" node herramientas/comparar-compiladores.mjs 1500
    paso "los dos runtimes, al azar" node herramientas/comparar-ejecuciones.mjs
    paso "la biblioteca, al azar" node herramientas/comparar-biblioteca.mjs 600
    paso "la biblioteca en código máquina, al azar" node herramientas/comparar-biblioteca.mjs --nativo
fi
rm -f target/probar-todo.txt
if [ -n "$fallos" ]; then
    printf '\nFALLAN:%s\n' "$fallos"
    exit 1
fi
printf '\nTodas las pruebas pasan.\n'
