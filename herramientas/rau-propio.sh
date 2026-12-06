#!/bin/sh
# Hace `rau` sin Rust: la orden `rau` escrita en Rau (`compilador/orden.rau`), compilada a código máquina propio.
#
# 1. Semilla: el compilador escrito en Rau, ejecutado una sola vez con la orden de Rust, compila `orden.rau` a
#    WebAssembly y lo traduce a un ejecutable (`etapa1`).
# 2. Ese ejecutable se compila a sí mismo (`etapa2`), ya sin Rust.
# 3. Y otra vez (`etapa3`): `etapa2` y `etapa3` tienen que ser iguales byte a byte (el punto fijo). Desde ahí,
#    `rau` se mantiene solo con Rau.
#
# Uso: herramientas/rau-propio.sh [carpeta]   (por defecto, target/rau-propio). Deja ahí `rau` (o `rau.exe`).
set -e
cd "$(dirname "$0")/.."
destino="${1:-target/rau-propio}"
mkdir -p "$destino"
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN* | Windows_NT) ext=.exe ;;
    *) ext= ;;
esac
R=crates/rau_wasm/runtime/rau_runtime_sistema.wasm
printf '%s\n' "runtime $R" "wasm compilador/orden.rau $destino/orden.wasm" "nativo $destino/orden.wasm $R $destino/etapa1$ext" |
    cargo run --release -q -p rau_cli -- compilador/rau.rau | grep -v '^=== fin$'
"$destino/etapa1$ext" compilar compilador/orden.rau -o "$destino/etapa2$ext"
"$destino/etapa2$ext" compilar compilador/orden.rau -o "$destino/etapa3$ext"
if cmp -s "$destino/etapa2$ext" "$destino/etapa3$ext"; then
    cp "$destino/etapa3$ext" "$destino/rau$ext"
    rm -f "$destino/orden.wasm" "$destino/etapa1$ext" "$destino/etapa2$ext" "$destino/etapa3$ext"
    echo "rau sin Rust: $destino/rau$ext ($(wc -c < "$destino/rau$ext") bytes), se compila a sí mismo igual byte a byte"
else
    echo "error: etapa2 y etapa3 no son iguales (el punto fijo no se cumple)" >&2
    exit 1
fi
