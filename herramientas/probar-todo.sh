#!/bin/sh
# Pasa todas las pruebas del repositorio, una detrás de otra, y dice al final cuáles fallaron.
# Se fía del código de salida de cada una (no de buscar palabras en lo que escriben), así que un fallo no se
# puede quedar escondido. Antes hay que tenerlo todo construido: `sh herramientas/todo.sh`.
#
#   sh herramientas/probar-todo.sh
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
paso "los ejemplos y el punto fijo" sh herramientas/probar-ejemplos.sh
paso "casos del lenguaje" target/rau-propio/rau pruebas/probar.rau
# El CI y las publicaciones construyen desde la `rau` de partida del repositorio: el compilador no puede usar nada
# que ella no conozca (una integrada nueva, por ejemplo), aunque la `rau` recién hecha sí lo entienda.
if [ "$(uname -s) $(uname -m)" = "Linux x86_64" ]; then
    paso "la rau de partida entiende el compilador" sh -c 'semilla/rau-linux-x86_64 comprobar compilador/orden.rau && semilla/rau-linux-x86_64 comprobar compilador/rau.rau'
fi
paso "diagnósticos" target/rau-propio/rau pruebas/probar.rau target/rau-propio/rau pruebas/diagnosticos.txt
# Los avisos son para código dudoso: si uno nuevo salta en los ejemplos o en el propio compilador, es que avisa de más.
paso "ningún aviso en los ejemplos ni en el compilador" sh -c 'for f in ejemplos/*.rau ejemplos/*/*.rau compilador/*.rau pruebas/*.rau; do target/rau-propio/rau comprobar "$f" 2>&1 | grep -A5 "^aviso" && exit 1; done; exit 0'
paso "la red" target/rau-propio/rau pruebas/red.rau
paso "la documentación de las integradas" target/rau-propio/rau pruebas/documentacion.rau
paso "las DLL de Windows" sh herramientas/probar-windows.sh
paso "la orden rau, desde fuera" target/rau-propio/rau pruebas/orden.rau
paso "el servidor de lenguaje" target/rau-propio/rau pruebas/lsp.rau
paso "la web (y sus enlaces)" target/rau-propio/rau web/construir.rau target/pruebas_web
# `wiki/` es la copia ya generada de la wiki (para publicarla sin tener `rau`): tiene que ir al día con `docs/`.
paso "la copia de la wiki está al día" sh -c 'rm -rf target/wiki-al-dia && target/rau-propio/rau herramientas/wiki.rau target/wiki-al-dia > /dev/null && diff -r wiki target/wiki-al-dia'
paso "el código de la documentación compila" target/rau-propio/rau pruebas/docs_codigo.rau
paso "programas en el navegador" node herramientas/probar-navegador.mjs
paso "compilador para JavaScript" node herramientas/probar-compilador-web.mjs
paso "las clases de juego, con un motor de juguete" node herramientas/probar-juegos.mjs
rm -f target/probar-todo.txt
if [ -n "$fallos" ]; then
    printf '\nFALLAN:%s\n' "$fallos"
    exit 1
fi
printf '\nTodas las pruebas pasan.\n'
