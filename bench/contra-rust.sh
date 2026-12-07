#!/bin/sh
# Rau contra Rust: cada benchmark de `bench/` en código máquina de Rau (`compilador/nativo.rau`) y su gemelo en
# `bench/rust/` compilado con `rustc -C opt-level=3`, dos veces: tal cual (las cuentas de enteros dan la vuelta sin
# avisar) y con `-C overflow-checks=on` (como Rau, que comprueba cada suma y cada producto). Comprueba que los tres
# escriben lo mismo y da el mejor tiempo de N (ms), la media geométrica de Rau / Rust y, con `--instrucciones`, las instrucciones (callgrind).
#
#     sh bench/contra-rust.sh                  # tiempos, el mejor de 7
#     N=15 sh bench/contra-rust.sh             # el mejor de 15
#     sh bench/contra-rust.sh --instrucciones  # y las instrucciones (millones), sin ruido
#
# En Windows (Git Bash) salen ejecutables .exe. `RAU` es el `rau` que se usa (si se da, no se compila) y
# `RUST_TARGET`, el objetivo de rustc: en Windows ARM64, con x86_64-pc-windows-msvc los dos van emulados.
#
#     RAU=target/x86_64-pc-windows-msvc/release/rau.exe RUST_TARGET=x86_64-pc-windows-msvc sh bench/contra-rust.sh
#
# Con `ORDEN=arm64`, Rau traduce a ARM64 (`compilador/arm64.rau`): contra Rust para ARM64 (sin `RUST_TARGET` en un
# equipo ARM64).
set -e
cd "$(dirname "$0")/.."
command -v rustc >/dev/null || { echo "falta rustc"; exit 2; }
N=${N:-7}
R=crates/rau_wasm/runtime/rau_runtime.wasm
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
# (En Windows, las rutas de las órdenes van en la forma de Windows: `rau` no entiende `/tmp/…`.)
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) EXE=.exe; T=$(cygpath -m "$T") ;; *) EXE= ;; esac
if [ -z "$RAU" ]; then
    cargo build --release -q -p rau_cli
    RAU=./target/release/rau
fi

# Los programas de Rau, a WebAssembly y de ahí a ejecutables (una sola pasada del compilador en Rau).
ordenes="runtime $R"
nombres=""
for f in bench/*.rau bench/memoria/*.rau; do
    n=$(echo "$f" | sed 's#^bench/##; s#/#_#; s#\.rau$##')
    [ -f "bench/rust/$n.rs" ] || continue
    "$RAU" wasm "$f" -o "$T/w_$n" >/dev/null
    ordenes="$ordenes
${ORDEN:-nativo} $T/w_$n/programa.wasm $R $T/rau_$n$EXE"
    nombres="$nombres $n"
    rustc ${RUST_TARGET:+--target "$RUST_TARGET"} -C opt-level=3 -o "$T/rust_$n$EXE" "bench/rust/$n.rs"
    rustc ${RUST_TARGET:+--target "$RUST_TARGET"} -C opt-level=3 -C overflow-checks=on -o "$T/rustc_$n$EXE" "bench/rust/$n.rs"
done
printf '%s\n' "$ordenes" | "$RAU" compilador/rau.rau | grep -v '^=== fin$' | grep -v '^hecho$' || true

# El mejor tiempo de N, en microsegundos.
mejor() {
    m=999999999
    i=0
    while [ $i -lt "$N" ]; do
        t0=$(date +%s%N)
        "$@" >/dev/null 2>&1
        t1=$(date +%s%N)
        d=$(( (t1 - t0) / 1000 ))
        [ $d -lt $m ] && m=$d
        i=$((i + 1))
    done
    echo $m
}
instrucciones() {
    valgrind --tool=callgrind --callgrind-out-file="$T/cg" "$@" 2>&1 >/dev/null | grep 'refs:' | tr -d ',' | awk '{ printf "%d", $NF / 1000000 }'
}

ms() { awk -v t="$1" 'BEGIN { printf "%.1f", t / 1000 }'; }
printf '%-24s %9s %9s %12s %8s\n' "" "Rau (ms)" "Rust" "Rust+compr." "Rau/Rust"
razones=""
razones_c=""
razones_i=""
for n in $nombres; do
    chmod +x "$T/rau_$n$EXE"
    a=$("$T/rau_$n$EXE")
    r=$("$T/rust_$n$EXE")
    rc=$("$T/rustc_$n$EXE")
    if [ "$a" != "$r" ] || [ "$a" != "$rc" ]; then
        echo "¡$n escribe distinto! Rau: $a / Rust: $r / Rust comprobado: $rc"
        exit 1
    fi
    ta=$(mejor "$T/rau_$n$EXE")
    tr_=$(mejor "$T/rust_$n$EXE")
    trc=$(mejor "$T/rustc_$n$EXE")
    printf '%-24s %9s %9s %12s %8s\n' "$n" "$(ms "$ta")" "$(ms "$tr_")" "$(ms "$trc")" "$(awk -v a="$ta" -v b="$tr_" 'BEGIN { printf "%.2f×", a / b }')"
    razones="$razones $ta/$tr_"
    razones_c="$razones_c $ta/$trc"
    if [ "$1" = "--instrucciones" ]; then
        ia=$(instrucciones "$T/rau_$n"); ir=$(instrucciones "$T/rust_$n"); irc=$(instrucciones "$T/rustc_$n")
        printf '%-24s %9s %9s %12s   (millones de instrucciones)\n' "" "$ia" "$ir" "$irc"
        razones_i="$razones_i $ia/$ir"
    fi
done
echo "los tres escriben lo mismo en todos"
# La media geométrica de Rau / Rust: por debajo de 1, Rau va más rápido.
media() { echo "$1" | tr ' ' '\n' | awk -F/ 'NF == 2 && $2 > 0 && $1 > 0 { s += log($1 / $2); n++ } END { if (n) printf "%.3f", exp(s / n) }'; }
echo "media geométrica del tiempo, Rau / Rust: $(media "$razones")×"
# (Rust con `overflow-checks=on` hace lo mismo que Rau: comprobar cada suma y cada producto.)
echo "media geométrica del tiempo, Rau / Rust con las mismas comprobaciones: $(media "$razones_c")×"
[ -z "$razones_i" ] || echo "media geométrica de las instrucciones, Rau / Rust: $(media "$razones_i")×"
