#!/bin/sh
# Rehace todo lo que se genera, en orden, después de cambiar el runtime o el compilador:
# el código de sistema de Linux (si hay `as`), el runtime de referencia (Rust → WebAssembly), el runtime en Rau,
# y la orden `rau` sin Rust (el punto fijo).
set -e
cd "$(dirname "$0")/.."
if command -v as >/dev/null && [ "$(uname -s)" = Linux ]; then
    sh herramientas/sistema-linux.sh > target/sistema_linux.txt
    python3 - <<'PY'
import re
p = 'compilador/nativo.rau'
s = open(p, encoding='utf-8').read()
nuevo = open('target/sistema_linux.txt').read()
i = s.index('func sistema_linux(nat: Nativo):')
m = re.search(r'(    antes \+= \[[^\n]*\n)+', s[i:])
open(p, 'w', encoding='utf-8', newline='\n').write(s[:i] + s[i:].replace(m.group(0), nuevo, 1))
PY
fi
cargo build --release -q -p rau_cli
sh herramientas/runtime-wasm.sh
sh herramientas/runtime-rau.sh
sh herramientas/rau-propio.sh
