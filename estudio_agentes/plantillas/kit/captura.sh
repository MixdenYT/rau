#!/usr/bin/env bash
# Arranca una escena del juego con pantalla virtual, saca capturas y las deja para mirarlas con Read.
#   bash tools/kit/captura.sh res://scenes/main.tscn capturas/main.png [segundos=2] [capturas=1]
# Primero importa el proyecto (registra clases y recursos); si hay errores de GDScript, salen aquí y termina mal.
set -u
ESCENA="${1:?escena res://...}"
SALIDA="${2:?png de salida}"
ESPERA="${3:-2}"
NUM="${4:-1}"
mkdir -p "$(dirname "$SALIDA")"
touch "$(dirname "$SALIDA")/.gdignore"  # que Godot no importe las capturas como recursos del juego
REG="$(mktemp)"
godot --headless --path . --import > "$REG" 2>&1 || true
CMD=(godot --path . --rendering-driver opengl3 --resolution 1280x720 --audio-driver Dummy --script res://tools/kit/captura.gd -- "$ESCENA" "$(realpath -m "$SALIDA")" "$ESPERA" "$NUM")
if [ -z "${DISPLAY:-}" ] && command -v xvfb-run > /dev/null; then
    timeout 120 xvfb-run -a -s "-screen 0 1280x720x24" "${CMD[@]}" >> "$REG" 2>&1
else
    timeout 120 "${CMD[@]}" >> "$REG" 2>&1
fi
CODIGO=$?
grep -E "SCRIPT ERROR|Parse Error|ERROR:|Captura:" "$REG" | sort | uniq -c | head -n 40
rm -f "$REG"
if grep -q . <(ls "$(dirname "$SALIDA")" 2>/dev/null) && [ "$CODIGO" -eq 0 ]; then
    echo "Listo: mira las capturas con Read."
else
    echo "Falló (código $CODIGO)."
    exit 1
fi
