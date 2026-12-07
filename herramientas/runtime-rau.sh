#!/bin/sh
# Compila el runtime de Rau escrito en Rau (`runtime/`) con el compilador escrito en Rau (`compilador/`) y lo deja en
# `crates/rau_wasm/runtime/`, de donde lo toman `rau wasm`, el cargador y Falcon: `rau_runtime.wasm` (el del
# navegador y los juegos) y `rau_runtime_sistema.wasm` (el de consola, con archivos y entrada).
#
# Las firmas de sus funciones están en `runtime/firmas.txt` (las mismas que las del runtime de Rust, que es con el
# que se compara en las pruebas). Sin Rust, lo mismo lo hace `herramientas/sin-rust.sh`.
set -e
cd "$(dirname "$0")/.."
R=crates/rau_wasm/runtime
# `rau` lleva dentro el runtime, así que para compilarse necesita que haya uno: la primera vez, el de Rust (solo
# importa que exista; lo que sale de aquí no depende de él).
for r in rau_runtime rau_runtime_sistema; do
    [ -f $R/$r.wasm ] || cp $R/rust/$r.wasm $R/$r.wasm
done
printf '%s\n' \
    "firmas runtime/firmas.txt" "nucleo runtime/runtime_sistema.rau $R/rau_runtime_sistema.wasm" \
    "nucleo runtime/runtime.rau $R/rau_runtime.wasm" |
    cargo run --release -q -p rau_cli -- compilador/rau.rau | grep -v '^=== fin$'
ls -l $R/rau_runtime.wasm $R/rau_runtime_sistema.wasm | awk '{ print "runtime: " $NF " (" $5 " bytes)" }'
# El runtime de consola va también dentro de la orden `rau` escrita en Rau (`compilador/orden.rau`).
cargo run --release -q -p rau_cli -- herramientas/incrustar_runtime.rau
