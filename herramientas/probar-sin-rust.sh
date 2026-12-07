#!/bin/sh
# Prueba la orden `rau` escrita en Rau sin Rust: no hace falta más que ella (y `node`, si está, para WebAssembly).
#
# - cada programa de `ejemplos/`, `bench/` y `bench/memoria/` escribe lo que dice `pruebas/esperado/`;
# - los ejemplos están bien formateados, y `ejemplos/errores.rau` da sus 3 errores;
# - compilados a WebAssembly escriben lo mismo (los que no usan el sistema);
# - la orden se compila a sí misma y sale igual byte a byte.
#
# Uso: herramientas/probar-sin-rust.sh [rau]          (por defecto, target/rau-propio/rau)
#      herramientas/probar-sin-rust.sh [rau] --guardar  apunta en `pruebas/esperado/` lo que escriben ahora
#
# (La batería completa, que compara con el compilador y el runtime de referencia, es `cargo test`.)
cd "$(dirname "$0")/.."
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN* | Windows_NT) ext=.exe ;;
    *) ext= ;;
esac
rau="target/rau-propio/rau$ext"
guardar=
for a in "$@"; do
    case "$a" in
        --guardar) guardar=1 ;;
        *) rau="$a" ;;
    esac
done
if [ ! -x "$rau" ]; then
    echo "error: no hay una rau en $rau (herramientas/sin-rust.sh o herramientas/rau-propio.sh la hacen)" >&2
    exit 1
fi
tmp="${TMPDIR:-/tmp}/rau_probar_$$"
mkdir -p "$tmp" pruebas/esperado
trap 'rm -rf "$tmp"' EXIT
bien=0
mal=0
fallo() {
    echo "FALLA: $1" >&2
    mal=$((mal + 1))
}
# Los programas, uno a uno. Los que llaman a DLL de Windows no se ejecutan aquí.
for f in ejemplos/*.rau bench/*.rau bench/memoria/*.rau; do
    [ "$f" = ejemplos/errores.rau ] && continue
    grep -q '^externa "' "$f" && continue
    esperado="pruebas/esperado/$(echo "${f%.rau}" | tr '/' '_').txt"
    if [ -n "$guardar" ]; then
        "$rau" "$f" > "$esperado" < /dev/null || fallo "$f no termina bien"
        continue
    fi
    if [ ! -f "$esperado" ]; then
        fallo "$f no tiene salida esperada (usa --guardar)"
        continue
    fi
    if "$rau" "$f" < /dev/null | tr -d '\r' | cmp -s - "$esperado"; then
        bien=$((bien + 1))
    else
        fallo "$f no escribe lo esperado"
    fi
    # En WebAssembly, lo mismo (si hay node, y salvo los que necesitan archivos, entrada o varios hilos).
    if command -v node > /dev/null && ! grep -q 'archivo\|leer(\|leer_entrada\|esperar(\|entorno(\|paralelo\|argumentos_del_programa\|imprimir_error' "$f"; then
        rm -rf "$tmp/w"
        if "$rau" wasm "$f" -o "$tmp/w" > /dev/null && node --stack-size=7800 "$tmp/w/rau.mjs" "$tmp/w/programa.wasm" < /dev/null | tr -d '\r' | cmp -s - "$esperado"; then
            bien=$((bien + 1))
        else
            fallo "$f en WebAssembly no escribe lo esperado"
        fi
    fi
done
if [ -n "$guardar" ]; then
    echo "apuntado en pruebas/esperado/ ($(ls pruebas/esperado | wc -l) programas)"
    exit $mal
fi
# El formato de los ejemplos.
for f in ejemplos/*.rau ejemplos/modulos/*.rau; do
    [ "$f" = ejemplos/errores.rau ] && continue
    if "$rau" formato "$f" --comprobar > /dev/null 2>&1; then bien=$((bien + 1)); else fallo "$f no está formateado"; fi
done
# Los errores: sale con 1 y los cuenta.
if "$rau" comprobar ejemplos/errores.rau 2>&1 | grep -q '3 error(es) encontrados'; then bien=$((bien + 1)); else fallo "ejemplos/errores.rau no da sus 3 errores"; fi
# El punto fijo: se compila a sí misma dos veces y sale lo mismo.
if "$rau" compilar compilador/orden.rau -o "$tmp/etapa1$ext" > /dev/null && "$tmp/etapa1$ext" compilar compilador/orden.rau -o "$tmp/etapa2$ext" > /dev/null && cmp -s "$tmp/etapa1$ext" "$tmp/etapa2$ext"; then
    bien=$((bien + 1))
else
    fallo "la orden no se compila a sí misma igual byte a byte"
fi
# El compilador para JavaScript (`compilador/web.rau`, el que usa un editor dentro del navegador o de Electron).
if command -v node > /dev/null; then
    if sh herramientas/compilador-rau.sh "$tmp/rau_compilador.wasm" "$rau" > /dev/null && node herramientas/probar-compilador-web.mjs "$tmp/rau_compilador.wasm" > /dev/null; then
        bien=$((bien + 1))
    else
        fallo "el compilador para JavaScript no pasa herramientas/probar-compilador-web.mjs"
    fi
fi
echo "$bien comprobaciones bien, $mal mal"
[ "$mal" = 0 ]
