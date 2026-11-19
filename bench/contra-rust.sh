#!/bin/sh
# Ara contra Rust: cada benchmark de `bench/` en código máquina de Ara (`compilador/nativo.ara`) y su gemelo en
# `bench/rust/` compilado con `rustc -C opt-level=3`, dos veces: tal cual (las cuentas de enteros dan la vuelta sin
# avisar) y con `-C overflow-checks=on` (como Ara, que comprueba cada suma y cada producto). Comprueba que los tres
# escriben lo mismo y da el mejor tiempo de N (ms) y, con `--instrucciones`, las instrucciones (callgrind).
#
#     sh bench/contra-rust.sh                  # tiempos, el mejor de 7
#     N=15 sh bench/contra-rust.sh             # el mejor de 15
#     sh bench/contra-rust.sh --instrucciones  # y las instrucciones (millones), sin ruido
set -e
cd "$(dirname "$0")/.."
command -v rustc >/dev/null || { echo "falta rustc"; exit 2; }
N=${N:-7}
R=crates/ara_wasm/runtime/ara_runtime.wasm
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
cargo build --release -q -p ara_cli

# Los programas de Ara, a WebAssembly y de ahí a ejecutables (una sola pasada del compilador en Ara).
ordenes="runtime $R"
nombres=""
for f in bench/*.ara bench/memoria/*.ara; do
    n=$(echo "$f" | sed 's#^bench/##; s#/#_#; s#\.ara$##')
    [ -f "bench/rust/$n.rs" ] || continue
    ./target/release/ara wasm "$f" -o "$T/w_$n" >/dev/null
    ordenes="$ordenes
nativo $T/w_$n/programa.wasm $R $T/ara_$n"
    nombres="$nombres $n"
    rustc -C opt-level=3 -o "$T/rust_$n" "bench/rust/$n.rs"
    rustc -C opt-level=3 -C overflow-checks=on -o "$T/rustc_$n" "bench/rust/$n.rs"
done
printf '%s\n' "$ordenes" | ./target/release/ara compilador/ara.ara | grep -v '^=== fin$' | grep -v '^hecho$' || true

# El mejor tiempo de N, en ms.
mejor() {
    m=999999
    i=0
    while [ $i -lt "$N" ]; do
        t0=$(date +%s%N)
        "$@" >/dev/null 2>&1
        t1=$(date +%s%N)
        d=$(( (t1 - t0) / 1000000 ))
        [ $d -lt $m ] && m=$d
        i=$((i + 1))
    done
    echo $m
}
instrucciones() {
    valgrind --tool=callgrind --callgrind-out-file="$T/cg" "$@" 2>&1 >/dev/null | grep 'refs:' | tr -d ',' | awk '{ printf "%d", $NF / 1000000 }'
}

printf '%-24s %9s %9s %12s %8s\n' "" "Ara (ms)" "Rust" "Rust+compr." "Ara/Rust"
for n in $nombres; do
    chmod +x "$T/ara_$n"
    a=$("$T/ara_$n")
    r=$("$T/rust_$n")
    rc=$("$T/rustc_$n")
    if [ "$a" != "$r" ] || [ "$a" != "$rc" ]; then
        echo "¡$n escribe distinto! Ara: $a / Rust: $r / Rust comprobado: $rc"
        exit 1
    fi
    ta=$(mejor "$T/ara_$n")
    tr_=$(mejor "$T/rust_$n")
    trc=$(mejor "$T/rustc_$n")
    printf '%-24s %9s %9s %12s %8s\n' "$n" "$ta" "$tr_" "$trc" "$(awk -v a="$ta" -v b="$tr_" 'BEGIN { if (b < 1) b = 1; printf "%.1f×", a / b }')"
    if [ "$1" = "--instrucciones" ]; then
        printf '%-24s %9s %9s %12s   (millones de instrucciones)\n' "" "$(instrucciones "$T/ara_$n")" "$(instrucciones "$T/rust_$n")" "$(instrucciones "$T/rustc_$n")"
    fi
done
echo "los tres escriben lo mismo en todos"
