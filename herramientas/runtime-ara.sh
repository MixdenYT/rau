#!/bin/sh
# Compila el runtime de Ara escrito en Ara (`runtime/`) con el compilador escrito en Ara (`compilador/`) y lo deja en
# `crates/ara_wasm/runtime/`, de donde lo toman `ara wasm`, el cargador y Falcon: `ara_runtime.wasm` (el del
# navegador y los juegos) y `ara_runtime_sistema.wasm` (el de consola, con archivos y entrada).
#
# Las firmas de sus funciones salen del runtime de Rust (`crates/ara_wasm/runtime/rust/`, ver `runtime-wasm.sh`),
# que es con el que se compara en las pruebas.
set -e
cd "$(dirname "$0")/.."
R=crates/ara_wasm/runtime
# `ara` lleva dentro el runtime, así que para compilarse necesita que haya uno: la primera vez, el de Rust (solo
# importa que exista; lo que sale de aquí no depende de él).
for r in ara_runtime ara_runtime_sistema; do
    [ -f $R/$r.wasm ] || cp $R/rust/$r.wasm $R/$r.wasm
done
printf '%s\n' \
    "runtime $R/rust/ara_runtime_sistema.wasm" "nucleo runtime/runtime_sistema.ara $R/ara_runtime_sistema.wasm" \
    "runtime $R/rust/ara_runtime.wasm" "nucleo runtime/runtime.ara $R/ara_runtime.wasm" |
    cargo run --release -q -p ara_cli -- compilador/ara.ara | grep -v '^=== fin$'
ls -l $R/ara_runtime.wasm $R/ara_runtime_sistema.wasm | awk '{ print "runtime: " $NF " (" $5 " bytes)" }'
