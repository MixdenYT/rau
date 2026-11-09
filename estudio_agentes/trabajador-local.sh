#!/bin/sh
# Trabajador «IA propia» del estudio: hace el trabajo de los agentes con un modelo pequeño que corre dentro del propio
# servidor (Ollama, en CPU). Gratis y sin depender de nadie; más lento y menos listo que Claude.
#
#   NUMERO=0 sh trabajador-local.sh      (uno por número, como los demás trabajadores)
#
# Mismo protocolo que trabajador-claude.sh, con sus propios archivos: cola-lN-pedido.txt y cola-lN-numero.txt los
# escribe el servidor; cola-lN-respuesta.txt y cola-lN-hecho.txt los escribe este trabajador. El pedido es el cuerpo
# de la API de Claude y la respuesta imita la de la API, así el servidor no distingue quién lo hizo.
set -u
DATOS="${DATA_DIR:-datos}"
N="${NUMERO:-0}"
OLLAMA="${OLLAMA_URL:-http://127.0.0.1:11434}"
CONTEXTO="${CONTEXTO_LOCAL:-16384}"
TMP="${TMPDIR:-/tmp}/estudio-l$N"
mkdir -p "$TMP"
hecho=$(cat "$DATOS/cola-l$N-hecho.txt" 2>/dev/null || true)
echo "Trabajador IA propia $N listo (datos en $DATOS)"

responder_error() {  # $1 = tipo de error de la API, $2 = mensaje
    jq -cn --arg t "$1" --arg m "$2" '{type:"error",error:{type:$t,message:$m}}'
}

# Traduce el pedido (formato de la API de Claude) al de Ollama. $1 = true/false: pedir que no «piense» en voz alta.
pedido_ollama() {
    jq -c --argjson ctx "$CONTEXTO" --argjson sinpensar "$1" '
        def texto: if type == "string" then . else (map(.text // "") | join("")) end;
        {model: .model, stream: false, keep_alive: "10m",
         options: {num_ctx: $ctx, num_predict: .max_tokens, temperature: 0.7},
         messages: ([{role: "system", content: (.system // "")}] + [.messages[] | {role: .role, content: (.content | texto)}])}
        + (if $sinpensar then {think: false} else {} end)' "$TMP/cuerpo.json"
}

while true; do
    pedido=$(cat "$DATOS/cola-l$N-numero.txt" 2>/dev/null || true)
    if [ -n "$pedido" ] && [ "$pedido" != "$hecho" ]; then
        sed -n '3p' "$DATOS/cola-l$N-pedido.txt" > "$TMP/cuerpo.json"
        inicio=$(date +%s)
        if ! jq -e . "$TMP/cuerpo.json" > /dev/null 2>&1; then
            responder_error invalid_request_error "Pedido ilegible" > "$TMP/respuesta.json"
        else
            pedido_ollama true > "$TMP/ollama.json"
            curl -s -m 2600 -H 'content-type: application/json' --data-binary @"$TMP/ollama.json" "$OLLAMA/api/chat" > "$TMP/salida.json" 2> "$TMP/errores.txt"
            # Modelos que no saben «no pensar»: otra vez sin pedírselo
            if jq -e '.error // "" | test("think"; "i")' "$TMP/salida.json" > /dev/null 2>&1; then
                pedido_ollama false > "$TMP/ollama.json"
                curl -s -m 2600 -H 'content-type: application/json' --data-binary @"$TMP/ollama.json" "$OLLAMA/api/chat" > "$TMP/salida.json" 2> "$TMP/errores.txt"
            fi
            if jq -e '(.message.content // "") | length > 0' "$TMP/salida.json" > /dev/null 2>&1; then
                jq -c '{type:"message",role:"assistant",
                        content:[{type:"text",text:(.message.content | gsub("(?s)<think>.*?</think>\\s*"; ""))}],
                        stop_reason:(if .done_reason == "length" then "max_tokens" else "end_turn" end),
                        usage:{input_tokens:(.prompt_eval_count // 0),output_tokens:(.eval_count // 0)}}' "$TMP/salida.json" > "$TMP/respuesta.json"
            elif jq -e '.error' "$TMP/salida.json" > /dev/null 2>&1; then
                msg=$(jq -r '.error | tostring' "$TMP/salida.json")
                case "$msg" in
                    *memory*|*busy*|*loading*) responder_error overloaded_error "IA propia: $msg" ;;
                    *) responder_error api_error "IA propia: $msg" ;;
                esac > "$TMP/respuesta.json"
            else
                msg=$(tail -c 300 "$TMP/errores.txt" 2>/dev/null; tail -c 300 "$TMP/salida.json" 2>/dev/null)
                responder_error overloaded_error "La IA propia no respondió (¿sigue arrancando?) $msg" > "$TMP/respuesta.json"
            fi
        fi
        echo "Trabajador IA propia $N: pedido $pedido en $(( $(date +%s) - inicio )) s"
        cp "$TMP/respuesta.json" "$DATOS/cola-l$N-respuesta.txt"
        printf '%s' "$pedido" > "$DATOS/cola-l$N-hecho.txt"
        hecho="$pedido"
    fi
    sleep 0.5
done
