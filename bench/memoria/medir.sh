#!/bin/bash
# Mide los programas de memoria en código máquina y en WebAssembly (mejor de 3). Uso: bench/memoria/medir.sh [programa...]
cd "$(dirname "$0")"
A=../../target/rau-propio/rau
T=$(mktemp -d)
for f in ${@:-vectores locales marcador listas_cortas oleadas dic}; do
  for modo in nativo wasm; do
    [ $modo = wasm ] && $A wasm $f.rau -o "$T/$f" >/dev/null 2>&1
    mejor=999
    for k in 1 2 3; do
      s=$(date +%s.%N)
      if [ $modo = nativo ]; then salida=$($A $f.rau 2>&1); else salida=$(node "$T/$f/rau.mjs" "$T/$f/programa.wasm" 2>&1); fi
      t=$(echo "$(date +%s.%N) - $s" | bc)
      mejor=$(echo "if ($t < $mejor) $t else $mejor" | bc)
    done
    echo "$modo $f $mejor -> $salida"
  done
done
