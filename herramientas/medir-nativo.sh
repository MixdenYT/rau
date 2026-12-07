#!/bin/sh
# Mide el código máquina propio (`compilador/nativo.rau`): las instrucciones que ejecuta cada benchmark de `bench/`
# (con callgrind: una medida exacta, sin el ruido de los tiempos) y las compara con `bench/nativo-base.txt`.
# Falla si alguno empeora más de un 2 %. Con `--guardar`, apunta las de ahora como la nueva base.
#
#     sh herramientas/medir-nativo.sh            # comparar
#     sh herramientas/medir-nativo.sh --guardar  # tras una mejora (o un cambio que se acepta), nueva base
set -e
cd "$(dirname "$0")/.."
command -v valgrind >/dev/null || { echo "falta valgrind (callgrind cuenta las instrucciones)"; exit 2; }
BASE=bench/nativo-base.txt
R=runtime/wasm/rau_runtime.wasm
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
RAU=${RAU:-target/rau-propio/rau}
[ -x "$RAU" ] || { echo "falta $RAU: hazla con herramientas/construir.sh"; exit 2; }

# Cada benchmark, a WebAssembly (`rau wasm`) y de ahí a un ejecutable (el compilador en Rau, orden `nativo`).
ordenes="runtime $R"
nombres=""
for f in bench/*.rau bench/memoria/*.rau; do
    n=$(echo "$f" | sed 's#^bench/##; s#/#_#; s#\.rau$##')
    "$RAU" wasm "$f" -o "$T/w_$n" >/dev/null
    ordenes="$ordenes
nativo $T/w_$n/programa.wasm $R $T/$n"
    nombres="$nombres $n"
done
printf '%s\n' "$ordenes" | "$RAU" compilador/rau.rau | grep -v '^=== fin$' | grep -v '^hecho$' || true

for n in $nombres; do
    chmod +x "$T/$n"
    i=$(valgrind --tool=callgrind --callgrind-out-file="$T/cg" "$T/$n" 2>&1 >/dev/null | grep 'refs:' | tr -d ',' | awk '{ print $NF }')
    echo "$n $i"
done > "$T/ahora.txt"

if [ "$1" = "--guardar" ]; then
    cp "$T/ahora.txt" "$BASE"
    echo "base guardada en $BASE:"
    cat "$BASE"
    exit 0
fi
[ -f "$BASE" ] || { echo "no hay base: sh herramientas/medir-nativo.sh --guardar"; exit 2; }
# Por cada benchmark: la base, ahora y el cambio; falla si alguno pasa del 2 % peor.
awk 'NR == FNR { base[$1] = $2; next }
     { b = base[$1]; if (b == "") { printf "%-24s %14s %14d   (nuevo)\n", $1, "-", $2; next }
       c = ($2 - b) * 100 / b; printf "%-24s %14d %14d %+7.2f %%\n", $1, b, $2, c
       if (c > 2) malos++ }
     END { if (malos) { print malos " benchmark(s) más de un 2 % peor"; exit 1 } print "ninguno empeora más de un 2 %" }' "$BASE" "$T/ahora.txt"
