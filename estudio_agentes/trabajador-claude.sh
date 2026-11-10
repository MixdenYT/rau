#!/bin/sh
# Trabajador «Claude Code» del estudio: hace el trabajo de los agentes con Claude Code en modo no interactivo
# (`claude -p`), con la suscripción de Claude del dueño (token de `claude setup-token`). Así el estudio funciona
# solo, en el servidor, sin la web de Claude ni créditos de API.
#
#   NUMERO=0 sh trabajador-claude.sh      (uno por número, como los trabajadores de la API)
#
# Mismo protocolo que trabajador.ara, con sus propios archivos: cola-cN-pedido.txt y cola-cN-numero.txt los escribe
# el servidor; cola-cN-respuesta.txt y cola-cN-hecho.txt los escribe este trabajador. El pedido es el mismo que se
# mandaría a la API (URL, cabeceras y cuerpo JSON) y la respuesta imita la de la API, así el servidor no cambia.
set -u
DATOS="${DATA_DIR:-datos}"
N="${NUMERO:-0}"
TMP="${TMPDIR:-/tmp}/estudio-c$N"
mkdir -p "$TMP"
export HOME="${CLAUDE_HOME:-$TMP/home}"
mkdir -p "$HOME"
# Lo que quedó pedido antes de arrancar ya no lo espera nadie (el servidor también lo ignora): no se repite
hecho=$(cat "$DATOS/cola-c$N-numero.txt" 2>/dev/null || true)
if [ -n "$hecho" ]; then printf '%s' "$hecho" > "$DATOS/cola-c$N-hecho.txt"; fi
echo "Trabajador Claude Code $N listo (datos en $DATOS)"

responder_error() {  # $1 = tipo de error de la API, $2 = mensaje
    jq -cn --arg t "$1" --arg m "$2" '{type:"error",error:{type:$t,message:$m}}'
}

while true; do
    pedido=$(cat "$DATOS/cola-c$N-numero.txt" 2>/dev/null || true)
    if [ -n "$pedido" ] && [ "$pedido" != "$hecho" ]; then
        sed -n '3p' "$DATOS/cola-c$N-pedido.txt" > "$TMP/cuerpo.json"
        token=$(sed -n '2p' "$DATOS/cola-c$N-pedido.txt" | tr '\t' '\n' | sed -n 's/^claude-token: //p')
        inicio=$(date +%s)
        if ! jq -e . "$TMP/cuerpo.json" > /dev/null 2>&1; then
            responder_error invalid_request_error "Pedido ilegible" > "$TMP/respuesta.json"
        elif [ -z "$token" ] && [ -z "${CLAUDE_CODE_OAUTH_TOKEN:-}" ]; then
            responder_error authentication_error "Falta el token de Claude Code (claude setup-token)" > "$TMP/respuesta.json"
        else
            jq -r '.system' "$TMP/cuerpo.json" > "$TMP/sistema.txt"
            # La conversación: el mensaje; y si la IA se cortó, lo que ya escribió y la petición de seguir
            jq -r 'if (.messages | length) == 1 then .messages[0].content
                   else .messages[0].content + "\n\n=== LO QUE YA ESCRIBISTE ANTES DE CORTARTE ===\n" + .messages[1].content + "\n=== FIN ===\n\n" + .messages[2].content end' "$TMP/cuerpo.json" > "$TMP/mensaje.txt"
            modelo=$(jq -r '.model // "sonnet"' "$TMP/cuerpo.json")
            esfuerzo=$(jq -r '.output_config.effort // empty' "$TMP/cuerpo.json")
            set -- --system-prompt-file "$TMP/sistema.txt" --model "$modelo" --output-format json \
                --tools "WebSearch,WebFetch" --allowedTools "WebSearch,WebFetch" --permission-mode dontAsk \
                --no-session-persistence --max-turns 40
            [ -n "$esfuerzo" ] && set -- "$@" --effort "$esfuerzo"
            if [ -n "$token" ]; then export CLAUDE_CODE_OAUTH_TOKEN="$token"; fi
            ( cd "$TMP" && timeout 1500 claude -p "$@" < "$TMP/mensaje.txt" > "$TMP/salida.json" 2> "$TMP/errores.txt" )
            if jq -e '.type == "result"' "$TMP/salida.json" > /dev/null 2>&1; then
                if jq -e '.is_error == false and (.result | length) > 0' "$TMP/salida.json" > /dev/null 2>&1; then
                    jq -c '{type:"message",role:"assistant",content:[{type:"text",text:.result}],stop_reason:"end_turn",
                            usage:{input_tokens:(.usage.input_tokens // 0),output_tokens:(.usage.output_tokens // 0)}}' "$TMP/salida.json" > "$TMP/respuesta.json"
                else
                    msg=$(jq -r '(.result // .subtype // "error de Claude Code") | tostring' "$TMP/salida.json")
                    case "$msg" in
                        *[Ll]imit*|*[Rr]ate*|*overloaded*|*Overloaded*) responder_error rate_limit_error "$msg" ;;
                        *[Ll]ogin*|*[Aa]uth*|*token*|*401*) responder_error authentication_error "$msg" ;;
                        *) responder_error api_error "$msg" ;;
                    esac > "$TMP/respuesta.json"
                fi
            else
                msg=$(tail -c 400 "$TMP/errores.txt" 2>/dev/null; tail -c 300 "$TMP/salida.json" 2>/dev/null)
                responder_error api_error "Claude Code no respondió bien: $msg" > "$TMP/respuesta.json"
            fi
        fi
        echo "Trabajador Claude Code $N: pedido $pedido en $(( $(date +%s) - inicio )) s"
        cp "$TMP/respuesta.json" "$DATOS/cola-c$N-respuesta.txt"
        printf '%s' "$pedido" > "$DATOS/cola-c$N-hecho.txt"
        hecho="$pedido"
    fi
    sleep 0.5
done
