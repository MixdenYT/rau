#!/bin/sh
# Trabajador «IA propia» del estudio: hace el trabajo de los agentes con un modelo pequeño que corre dentro del propio
# servidor (Ollama, en CPU). Gratis y sin depender de nadie; más lento y menos listo que Claude.
#
#   NUMERO=0 sh trabajador-local.sh      (uno por número, como los demás trabajadores)
#
# Mismo protocolo que trabajador-claude.sh, con sus propios archivos: cola-lN-pedido.txt y cola-lN-numero.txt los
# escribe el servidor; cola-lN-respuesta.txt y cola-lN-hecho.txt los escribe este trabajador. El pedido es el cuerpo
# de la API de Claude y la respuesta imita la de la API, así el servidor no distingue quién lo hizo.
#
# La respuesta llega en streaming: así se ve en el registro que avanza y, si Ollama se queda callado demasiado
# tiempo (colgado, sin memoria...), se corta enseguida en vez de esperar al límite.
set -u
DATOS="${DATA_DIR:-datos}"
N="${NUMERO:-0}"
OLLAMA="${OLLAMA_URL:-http://127.0.0.1:11434}"
CONTEXTO="${CONTEXTO_LOCAL:-12288}"
HILOS="${HILOS_LOCAL:-0}"          # 0 = que lo decida Ollama
MAXIMO="${TIEMPO_LOCAL:-2400}"     # segundos como mucho por trabajo (el servidor espera 2700)
SILENCIO="${SILENCIO_LOCAL:-1200}" # segundos sin recibir nada = colgado (leer un pedido largo en CPU tarda)
TMP="${TMPDIR:-/tmp}/estudio-l$N"
mkdir -p "$TMP"
# Lo que quedó pedido antes de arrancar ya no lo espera nadie (el servidor también lo ignora): no se repite
pendiente=$(cat "$DATOS/cola-l$N-numero.txt" 2>/dev/null || true)
if [ -n "$pendiente" ]; then printf '%s' "$pendiente" > "$DATOS/cola-l$N-hecho.txt"; fi
hecho="$pendiente"
echo "Trabajador IA propia $N listo (datos en $DATOS)"

responder_error() {  # $1 = tipo de error de la API, $2 = mensaje
    jq -cn --arg t "$1" --arg m "$2" '{type:"error",error:{type:$t,message:$m}}'
}

# Traduce el pedido (formato de la API de Claude) al de Ollama. $1 = true/false: pedir que no «piense» en voz alta.
pedido_ollama() {
    # Con el alias «estudio-ia» (hilos y contexto ya calibrados) no se mandan opciones que harían recargar el modelo
    alias_ia=$(cat "$DATOS/ia-local-modelo.txt" 2>/dev/null || true)
    jq -c --argjson ctx "$CONTEXTO" --argjson hilos "$HILOS" --argjson sinpensar "$1" --arg alias "$alias_ia" '
        def texto: if type == "string" then . else (map(.text // "") | join("")) end;
        {model: (if $alias != "" then $alias else .model end), stream: true, keep_alive: "10m",
         options: ({num_predict: .max_tokens, temperature: 0.7}
                   + (if $alias != "" then {} else {num_ctx: $ctx} + (if $hilos > 0 then {num_thread: $hilos} else {} end) end)),
         messages: ([{role: "system", content: (.system // "")}] + [.messages[] | {role: .role, content: (.content | texto)}])}
        + (if $sinpensar then {think: false} else {} end)' "$TMP/cuerpo.json"
}

# Manda el pedido y deja en $TMP/trozos.ndjson lo que llegue (una línea JSON por trozo)
llamar() {
    : > "$TMP/trozos.ndjson"
    curl -sN -m "$MAXIMO" -y "$SILENCIO" -Y 1 -H 'content-type: application/json' \
        --data-binary @"$TMP/ollama.json" "$OLLAMA/api/chat" > "$TMP/trozos.ndjson" 2> "$TMP/errores.txt"
    echo $?
}

while true; do
    pedido=""
    [ -f "$DATOS/cola-l$N-numero.txt" ] && read -r pedido < "$DATOS/cola-l$N-numero.txt"  # sin lanzar procesos
    if [ -n "$pedido" ] && [ "$pedido" != "$hecho" ]; then
        sed -n '3p' "$DATOS/cola-l$N-pedido.txt" > "$TMP/cuerpo.json"
        inicio=$(date +%s)
        if ! jq -e . "$TMP/cuerpo.json" > /dev/null 2>&1; then
            responder_error invalid_request_error "Pedido ilegible" > "$TMP/respuesta.json"
        else
            echo "Trabajador IA propia $N: empieza el pedido $pedido ($(wc -c < "$TMP/cuerpo.json") bytes)"
            pedido_ollama true > "$TMP/ollama.json"
            codigo=$(llamar)
            # Modelos que no saben «no pensar»: otra vez sin pedírselo (solo si Ollama lo dice, nunca tras un corte)
            if [ "$codigo" = "0" ] && head -n 1 "$TMP/trozos.ndjson" | jq -e '(.error // "") | test("think"; "i")' > /dev/null 2>&1; then
                pedido_ollama false > "$TMP/ollama.json"
                codigo=$(llamar)
            fi
            # Junta los trozos: el texto, por qué terminó y lo que gastó
            jq -s '{texto: (map(.message.content // "") | join("")),
                    error: (map(.error // empty) | first),
                    fin: (map(select(.done == true)) | last)}' "$TMP/trozos.ndjson" > "$TMP/junto.json" 2> /dev/null \
                || echo '{"texto":"","error":null,"fin":null}' > "$TMP/junto.json"
            if jq -e '.error != null' "$TMP/junto.json" > /dev/null; then
                msg=$(jq -r '.error | tostring' "$TMP/junto.json")
                responder_error overloaded_error "IA propia: $msg" > "$TMP/respuesta.json"
            elif jq -e '(.texto | length) > 0' "$TMP/junto.json" > /dev/null; then
                # Si se cortó por tiempo, lo escrito vale como «parcial»: el servidor le pide que siga
                corte="end_turn"
                if [ "$codigo" != "0" ] || jq -e '.fin == null or .fin.done_reason == "length"' "$TMP/junto.json" > /dev/null; then corte="max_tokens"; fi
                jq -c --arg corte "$corte" '{type:"message",role:"assistant",
                        content:[{type:"text",text:(.texto | gsub("(?s)<think>.*?</think>\\s*"; ""))}],
                        stop_reason:$corte,
                        usage:{input_tokens:(.fin.prompt_eval_count // 0),output_tokens:(.fin.eval_count // 0)}}' "$TMP/junto.json" > "$TMP/respuesta.json"
            else
                case "$codigo" in
                    7) motivo="Ollama no está arrancado" ;;
                    28) motivo="Ollama no contestó nada en ${SILENCIO} s (colgado o sin memoria)" ;;
                    *) motivo="Ollama no respondió (curl $codigo) $(tail -c 200 "$TMP/errores.txt" 2>/dev/null)" ;;
                esac
                responder_error overloaded_error "IA propia: $motivo" > "$TMP/respuesta.json"
            fi
        fi
        resumen=$(jq -r 'if .type == "error" then "error: " + .error.message else "\(.usage.input_tokens) tokens leídos, \(.usage.output_tokens) escritos, \(.stop_reason)" end' "$TMP/respuesta.json" 2>/dev/null)
        echo "Trabajador IA propia $N: pedido $pedido en $(( $(date +%s) - inicio )) s · $resumen"
        cp "$TMP/respuesta.json" "$DATOS/cola-l$N-respuesta.txt"
        printf '%s' "$pedido" > "$DATOS/cola-l$N-hecho.txt"
        hecho="$pedido"
    fi
    sleep 1
done
