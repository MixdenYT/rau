#!/bin/sh
# Ensambla `sistema_linux_x64.s` y escribe sus bytes como las líneas `antes += [...]` de `sistema_linux`
# (compilador/nativo.rau), sin la llamada final a `rau_wasm_reservar` ni el `ret`, que escribe el generador.
# Uso: herramientas/sistema-linux.sh > trozo.txt   (necesita `as` y `objcopy`, de binutils)
set -e
cd "$(dirname "$0")"
t="$(mktemp -d)"
as --64 sistema_linux_x64.s -o "$t/s.o"
objcopy -O binary -j .text "$t/s.o" "$t/s.bin"
python3 - "$t/s.bin" <<'PY'
import sys
b = open(sys.argv[1], "rb").read()
assert b[-6:] == bytes([0xE8, 0, 0, 0, 0, 0xC3]), "el final tiene que ser la llamada a pedir memoria y el ret"
b = b[:-6]
for i in range(0, len(b), 24):
    print("    antes += [" + ", ".join(str(x) for x in b[i:i + 24]) + "]")
PY
rm -rf "$t"
