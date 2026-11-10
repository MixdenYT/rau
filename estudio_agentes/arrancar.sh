#!/bin/sh
# Arranca el estudio: varios trabajadores (llamadas a la IA), el gitero (GitHub) y el servidor web, todos escritos en Ara.
# Si un trabajador se cae, se vuelve a lanzar; si se cae el servidor, se cae el contenedor y la plataforma lo reinicia.
set -e
cd "$(dirname "$0")"
export DATA_DIR="${DATA_DIR:-datos}"
mkdir -p "$DATA_DIR"
N="${TRABAJADORES:-4}"
SERVIDOR="${SERVIDOR:-./servidor}"
TRABAJADOR="${TRABAJADOR:-./trabajador}"
GITERO="${GITERO:-./gitero}"
i=0
while [ "$i" -lt "$N" ]; do
    (while true; do NUMERO=$i $TRABAJADOR; sleep 2; done) &
    # Su pareja con Claude Code (si está instalado): el servidor usa una u otra según el modo
    if command -v claude > /dev/null 2>&1 && command -v jq > /dev/null 2>&1; then
        (while true; do NUMERO=$i sh ./trabajador-claude.sh; sleep 2; done) &
    fi
    i=$((i + 1))
done
# La IA propia del servidor (Ollama, en CPU), si está instalada y no se apagó con IA_LOCAL=no. El modelo se descarga
# una vez al volumen de datos; el servidor lee su estado en ia-local.txt. Ollama suelta el modelo de la memoria
# a los 10 minutos sin trabajo, así no gasta RAM de balde.
ESTADO_LOCAL="$DATA_DIR/ia-local.txt"
rm -f "$ESTADO_LOCAL"
if [ "${IA_LOCAL:-si}" != "no" ] && command -v ollama > /dev/null 2>&1 && command -v jq > /dev/null 2>&1; then
    export OLLAMA_MODELS="${OLLAMA_MODELS:-$DATA_DIR/ollama}" OLLAMA_HOST="${OLLAMA_HOST:-127.0.0.1:11434}"
    export OLLAMA_NUM_PARALLEL=1 OLLAMA_MAX_LOADED_MODELS=1 OLLAMA_FLASH_ATTENTION=1 OLLAMA_KV_CACHE_TYPE=q8_0
    MODELO="${MODELO_LOCAL:-qwen3:4b}"
    mkdir -p "$OLLAMA_MODELS"
    # Hilos: los que de verdad da el contenedor (cuota de CPU), no los núcleos de la máquina anfitriona; si Ollama
    # lanza más hilos que CPU tiene la cuota, se estorban y no avanza
    if [ -z "${HILOS_LOCAL:-}" ] && [ -r /sys/fs/cgroup/cpu.max ]; then
        HILOS_LOCAL=$(awk '$1 != "max" && $2 > 0 { n = int($1 / $2); if (n < 1) n = 1; print n }' /sys/fs/cgroup/cpu.max)
    fi
    HILOS_LOCAL="${HILOS_LOCAL:-$(nproc)}"
    if [ "$HILOS_LOCAL" -gt 8 ]; then HILOS_LOCAL=8; fi
    export HILOS_LOCAL
    echo "IA propia: $HILOS_LOCAL hilos (nproc $(nproc), cuota $(cat /sys/fs/cgroup/cpu.max 2>/dev/null || echo ?))"
    # Su registro sale en el de Railway (solo avisos y errores, sin las líneas de cada petición)
    (while true; do ollama serve 2>&1 | grep --line-buffered -vE '\[GIN\]|print_timing' | sed -u 's/^/ollama: /'; sleep 3; done) &
    (
        echo "descargando $MODELO" > "$ESTADO_LOCAL"
        until ollama list > /dev/null 2>&1; do sleep 1; done
        intentos=0
        until ollama pull "$MODELO" > /tmp/ollama-descarga.log 2>&1; do
            intentos=$((intentos + 1))
            if [ "$intentos" -ge 5 ]; then echo "error al descargar $MODELO" > "$ESTADO_LOCAL"; exit 0; fi
            sleep 30
        done
        echo "lista" > "$ESTADO_LOCAL"
        echo "IA propia lista: $MODELO"
    ) &
    i=0
    while [ "$i" -lt "$N" ]; do
        (while true; do NUMERO=$i sh ./trabajador-local.sh; sleep 2; done) &
        i=$((i + 1))
    done
fi
# Un único gitero: hace las operaciones con GitHub de una en una
(while true; do $GITERO; sleep 2; done) &
exec $SERVIDOR
