#!/bin/sh
# Arranca el estudio: varios trabajadores (llamadas a la IA), el gitero (GitHub) y el servidor web, todos escritos en Ara.
# Si un trabajador se cae, se vuelve a lanzar; si se cae el servidor, se cae el contenedor y la plataforma lo reinicia.
set -e
cd "$(dirname "$0")"
export DATA_DIR="${DATA_DIR:-datos}"
mkdir -p "$DATA_DIR"
# Solo el estudio (root) lee los datos: los agentes trabajan como otro usuario y no ven tokens ni estado
chmod 700 "$DATA_DIR" 2>/dev/null || true
N="${TRABAJADORES:-4}"
# Qué herramientas tienen los agentes en este servidor (para verlo en el registro)
echo "Herramientas: godot $(godot --headless --version 2>/dev/null | tail -n 1 || true) · $(blender -b --version 2>/dev/null | head -n 1 || echo 'sin Blender') · $(ffmpeg -version 2>/dev/null | head -n 1 | cut -d' ' -f1-3 || echo 'sin ffmpeg') · $(python3 -c 'import PIL, numpy; print("Pillow", PIL.__version__, "numpy", numpy.__version__)' 2>/dev/null || echo 'sin Pillow')"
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
    # Contexto amplio: con herramientas, Claude Code manda instrucciones, herramientas y archivos leídos. Todos los
    # pedidos usan el mismo tamaño para que Ollama no recargue el modelo entre uno y otro.
    # 16k: con más, el modelo y su memoria de trabajo no caben con holgura en los 8 GB del servidor
    export OLLAMA_CONTEXT_LENGTH="${CONTEXTO_LOCAL:-16384}" CONTEXTO_LOCAL="${CONTEXTO_LOCAL:-16384}"
    # qwen3.5:4b: pequeño (3,3 GB), sabe usar herramientas y ve imágenes (mira lo que genera)
    MODELO="${MODELO_LOCAL:-qwen3.5:4b}"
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
    # Con prioridad baja (nice): aunque el modelo use todos los núcleos, la web y los demás trabajadores responden
    (while true; do nice -n 10 ollama serve 2>&1 | grep --line-buffered -vE '\[GIN\]|print_timing|^(slot|srv) |^[[:space:]]|level=INFO|^<|^.$' | sed -u 's/^/ollama: /'; sleep 3; done) &
    # Mide cuántos hilos dan más velocidad de verdad (los vCPU suelen ser medios núcleos: usar todos no siempre es
    # lo más rápido, y cada vCPU ocupado se paga). Se hace una vez por modelo y cuota y se guarda.
    calibrar_hilos() {
        cuota="$HILOS_LOCAL"
        guardado="$DATA_DIR/ia-local-hilos.txt"
        if [ -n "${HILOS_FIJOS:-}" ]; then HILOS_LOCAL="$HILOS_FIJOS"; return; fi
        if [ "$(cut -d' ' -f1,2 "$guardado" 2>/dev/null)" = "$MODELO $cuota" ]; then
            HILOS_LOCAL=$(cut -d' ' -f3 "$guardado"); return
        fi
        medir() {  # $1 = hilos: tokens por segundo (entero x10) al escribir
            curl -s -m 300 "http://$OLLAMA_HOST/api/generate" -d "{\"model\":\"$MODELO\",\"prompt\":\"Cuenta del 1 al 60 con palabras.\",\"stream\":false,\"think\":false,\"keep_alive\":\"1m\",\"options\":{\"num_thread\":$1,\"num_predict\":64,\"num_ctx\":2048}}" \
                | jq -r 'if (.eval_duration // 0) > 0 then (.eval_count * 10000000000 / .eval_duration | floor) else 0 end' 2>/dev/null || echo 0
        }
        mejor="$cuota"; mejor_v=0
        for n in "$cuota" $((cuota * 3 / 4)) $((cuota / 2)); do
            [ "$n" -ge 1 ] || continue
            medir "$n" > /dev/null  # la primera vez carga el modelo
            v=$(medir "$n"); v="${v:-0}"
            echo "IA propia: con $n hilos, $((v / 10)).$((v % 10)) tokens/s"
            # Menos hilos ganan si rinden al menos el 95 % (misma velocidad, menos CPU que pagar)
            if [ "$v" -gt 0 ] && [ $((v * 100)) -ge $((mejor_v * 95)) ]; then mejor="$n"; [ "$v" -gt "$mejor_v" ] && mejor_v="$v"; fi
        done
        HILOS_LOCAL="$mejor"
        [ "$mejor_v" -gt 0 ] && echo "$MODELO $cuota $mejor $mejor_v" > "$guardado"
    }
    (
        echo "descargando $MODELO" > "$ESTADO_LOCAL"
        until ollama list > /dev/null 2>&1; do sleep 1; done
        # El disco es pequeño: fuera los modelos que ya no se usan antes de bajar el nuevo
        ollama list 2>/dev/null | awk 'NR > 1 { print $1 }' | while read -r viejo; do
            [ "$viejo" = "$MODELO" ] || [ "$viejo" = "$MODELO:latest" ] || ollama rm "$viejo" > /dev/null 2>&1 || true
        done
        intentos=0
        until ollama pull "$MODELO" > /tmp/ollama-descarga.log 2>&1; do
            intentos=$((intentos + 1))
            if [ "$intentos" -ge 5 ]; then echo "error al descargar $MODELO" > "$ESTADO_LOCAL"; exit 0; fi
            sleep 30
        done
        calibrar_hilos
        # Un alias con los hilos y el contexto ya puestos: lo usan igual el trabajador simple y Claude Code, y así
        # Ollama no recarga el modelo al pasar de uno a otro
        printf 'FROM %s\nPARAMETER num_thread %s\nPARAMETER num_ctx %s\n' "$MODELO" "$HILOS_LOCAL" "$CONTEXTO_LOCAL" > /tmp/Modelfile.estudio
        if ollama create estudio-ia -f /tmp/Modelfile.estudio > /dev/null 2>&1; then
            echo "estudio-ia" > "$DATA_DIR/ia-local-modelo.txt"
        else
            rm -f "$DATA_DIR/ia-local-modelo.txt"
        fi
        echo "lista" > "$ESTADO_LOCAL"
        echo "IA propia lista: $MODELO con $HILOS_LOCAL hilos"
    ) &
    i=0
    while [ "$i" -lt "$N" ]; do
        (while true; do NUMERO=$i sh ./trabajador-local.sh; sleep 2; done) &
        # La IA propia con herramientas: Claude Code contra Ollama (solo si Claude Code está instalado)
        if command -v claude > /dev/null 2>&1; then
            (while true; do COLA=o IA_OLLAMA=1 NUMERO=$i sh ./trabajador-claude.sh; sleep 2; done) &
        fi
        i=$((i + 1))
    done
fi
# Un único gitero: hace las operaciones con GitHub de una en una
(while true; do $GITERO; sleep 2; done) &
exec $SERVIDOR
