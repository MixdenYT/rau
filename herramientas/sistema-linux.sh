#!/bin/sh
# Ensambla `sistema_linux_x64.s` y pone sus bytes en `sistema_linux` (compilador/nativo.rau), como líneas
# `antes += [...]`, con `herramientas/sistema_linux.rau`.
# Uso: herramientas/sistema-linux.sh   (necesita `as` y `objcopy`, de binutils, y una `rau`: la de `RAU` o
#      target/rau-propio/rau)
set -e
cd "$(dirname "$0")"
t="$(mktemp -d)"
as --64 sistema_linux_x64.s -o "$t/s.o"
objcopy -O binary -j .text "$t/s.o" "$t/s.bin"
cd ..
"${RAU:-target/rau-propio/rau}" herramientas/sistema_linux.rau "$t/s.bin"
rm -rf "$t"
