#!/bin/sh
# Prueba las llamadas a DLL de Windows (docs/NATIVO.md) con los programas de `pruebas/windows/`: cada uno se compila
# a un `.exe` (se puede desde cualquier sistema) y, en Windows, se ejecuta y tiene que escribir lo que dice su `.txt` (y acabar con el error de su `.error`, si lo tiene).
# Fuera de Windows solo se comprueba que compilan, y que para Linux se dice por qué no se puede.
#
# Uso: herramientas/probar-windows.sh [rau]     (por defecto, target/rau-propio/rau, con .exe en Windows)
cd "$(dirname "$0")/.." || exit 1
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN* | Windows_NT) windows=1; ext=.exe ;;
    *) windows=; ext= ;;
esac
rau="${1:-target/rau-propio/rau$ext}"
if [ ! -x "$rau" ]; then
    echo "error: no hay una rau en $rau (herramientas/construir.sh la hace)" >&2
    exit 1
fi
obra=ejemplos/prueba_windows_$$
mkdir -p target
trap 'rm -rf "$obra".rau "target/prueba_windows_$$"*' EXIT
bien=0
mal=0
fallo() {
    echo "FALLA: $1" >&2
    mal=$((mal + 1))
}
for f in pruebas/windows/*.rau; do
    n=$(basename "$f" .rau)
    exe="target/prueba_windows_$$_$n.exe"
    # Junto a los ejemplos, para que encuentren sus módulos (`importar nativo.bufer`).
    cp "$f" "$obra.rau"
    if ! "$rau" compilar "$obra.rau" -o "$exe" > /dev/null 2> "target/prueba_windows_$$.err"; then
        fallo "$n no compila: $(cat "target/prueba_windows_$$.err")"
        continue
    fi
    bien=$((bien + 1))
    if [ -n "$windows" ]; then
        salida=$("$exe" 2> "target/prueba_windows_$$_$n.err" | tr -d '\r')
        if [ "$salida" = "$(tr -d '\r' < "pruebas/windows/$n.txt")" ]; then
            bien=$((bien + 1))
        else
            fallo "$n escribe otra cosa:
$salida
$(cat "target/prueba_windows_$$_$n.err")"
        fi
        # Los que acaban con un error adrede: su mensaje tiene que llevar lo que dice su `.error` (sin tildes, que
        # la consola de Windows puede escribir de otra forma).
        if [ -f "pruebas/windows/$n.error" ]; then
            if grep -q "$(tr -d '\r\n' < "pruebas/windows/$n.error")" "target/prueba_windows_$$_$n.err"; then
                bien=$((bien + 1))
            else
                fallo "$n no acaba con su error: $(cat "target/prueba_windows_$$_$n.err")"
            fi
        fi
    fi
done
if [ -z "$windows" ]; then
    # Un ejecutable de Linux no puede llamar a una DLL: se dice, y cómo compilarlo para Windows.
    cp pruebas/windows/bibliotecas.rau "$obra.rau"
    if "$rau" compilar "$obra.rau" -o "target/prueba_windows_$$_linux" 2>&1 | grep -q "solo están en los ejecutables de Windows"; then
        bien=$((bien + 1))
    else
        fallo "compilar para Linux un programa con DLL no da el error esperado"
    fi
fi
echo "$bien comprobaciones de DLL de Windows bien, $mal mal$([ -n "$windows" ] || echo ' (fuera de Windows: solo se compila)')"
[ "$mal" -eq 0 ]
