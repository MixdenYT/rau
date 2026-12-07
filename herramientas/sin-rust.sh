#!/bin/sh
# Rehace el runtime y la orden `rau` sin Rust ni Node: solo hace falta una `rau` escrita en Rau ya compilada (la de
# una publicación, `rau-propio`, o la que dejó este mismo script la vez anterior).
#
# 1. Esa `rau` compila el compilador (`compilador/rau.rau`), que compila el runtime escrito en Rau (`runtime/`).
# 2. `herramientas/incrustar_runtime.rau` mete el runtime nuevo en `compilador/runtime_incrustado.rau`.
# 3. La `rau` de partida compila la orden nueva (`etapa1`), esa se compila a sí misma (`etapa2`) y otra vez
#    (`etapa3`): `etapa2` y `etapa3` tienen que ser iguales byte a byte (el punto fijo).
#
# Uso: herramientas/sin-rust.sh [rau de partida] [carpeta]
#      (por defecto, target/rau-propio/rau y target/rau-propio; deja ahí la `rau` nueva)
#
# La `rau` de partida tiene que conocer las integradas que usa el compilador: si una versión añade una y la usa en
# `compilador/`, se parte de la `rau` de la versión anterior a la que la usa (o, con Rust, de `rau-propio.sh`).
#
# Las firmas de las funciones del runtime están en `runtime/firmas.txt`: para añadirle una función al runtime se
# añade ahí su línea.
set -e
cd "$(dirname "$0")/.."
destino="${2:-target/rau-propio}"
mkdir -p "$destino"
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN* | Windows_NT) ext=.exe ;;
    *) ext= ;;
esac
partida="${1:-$destino/rau$ext}"
if [ ! -x "$partida" ]; then
    echo "error: no hay una rau de partida en $partida (descarga rau-propio de una publicación, o usa herramientas/rau-propio.sh)" >&2
    exit 1
fi
# Una copia: la de partida puede ser la misma que se va a sustituir.
cp "$partida" "$destino/partida$ext"
partida="$destino/partida$ext"
R=crates/rau_wasm/runtime
"$partida" compilar compilador/rau.rau -o "$destino/compilador$ext" > /dev/null
printf '%s\n' \
    "firmas runtime/firmas.txt" "nucleo runtime/runtime_sistema.rau $R/rau_runtime_sistema.wasm" \
    "nucleo runtime/runtime.rau $R/rau_runtime.wasm" |
    "$destino/compilador$ext" | grep -v '^=== fin$'
"$partida" compilar herramientas/incrustar_runtime.rau -o "$destino/incrustar$ext" > /dev/null
"$destino/incrustar$ext"
"$partida" compilar compilador/orden.rau -o "$destino/etapa1$ext" > /dev/null
"$destino/etapa1$ext" compilar compilador/orden.rau -o "$destino/etapa2$ext" > /dev/null
"$destino/etapa2$ext" compilar compilador/orden.rau -o "$destino/etapa3$ext" > /dev/null
if cmp -s "$destino/etapa2$ext" "$destino/etapa3$ext"; then
    cp "$destino/etapa3$ext" "$destino/rau$ext"
    rm -f "$partida" "$destino/compilador$ext" "$destino/incrustar$ext" "$destino/etapa1$ext" "$destino/etapa2$ext" "$destino/etapa3$ext"
    echo "rau sin Rust: $destino/rau$ext ($(wc -c < "$destino/rau$ext") bytes), se compila a sí mismo igual byte a byte"
else
    echo "error: etapa2 y etapa3 no son iguales (el punto fijo no se cumple)" >&2
    exit 1
fi
