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
#
# Si el proyecto tiene repo, las cabeceras traen git-repo, git-rama y git-token: el agente trabaja dentro de una
# copia de esa rama con herramientas de verdad (leer, escribir, Bash con Python + Pillow y Godot) y lo que cambie en
# la copia se añade a su respuesta como @@ARCHIVO / @@BORRAR (las imágenes, en base64). El agente corre como el
# usuario sin privilegios «agente»: no ve /data (tokens, estado) ni el token de GitHub (la copia va sin él).
#
# Con IA_OLLAMA=1 y COLA=o, el mismo trabajador mueve Claude Code con la IA propia del servidor (Ollama habla la API
# de Anthropic): los agentes con «IA propia» tienen así las mismas herramientas, aunque van más despacio.
set -u
COLA="${COLA:-c}"
OLLAMA="${IA_OLLAMA:-}"
DATOS="${DATA_DIR:-datos}"
N="${NUMERO:-0}"
TMP="${TMPDIR:-/tmp}/estudio-$COLA$N"
AGENTE="${AGENTE_USUARIO:-agente}"
MAX_TEXTO=400000      # bytes: archivos de texto más grandes no se suben
MAX_BINARIO=1500000   # bytes: imágenes, sonidos y modelos más grandes no se suben
mkdir -p "$TMP"
# Lo que quedó pedido antes de arrancar ya no lo espera nadie (el servidor también lo ignora): no se repite
hecho=$(cat "$DATOS/cola-$COLA$N-numero.txt" 2>/dev/null || true)
if [ -n "$hecho" ]; then printf '%s' "$hecho" > "$DATOS/cola-$COLA$N-hecho.txt"; fi
QUIEN="Trabajador Claude Code $N"
[ -n "$OLLAMA" ] && QUIEN="Trabajador IA propia con herramientas $N"
LIMITE=2400
[ -n "$OLLAMA" ] && LIMITE=3500  # en CPU cada vuelta tarda
echo "$QUIEN listo (datos en $DATOS)"

responder_error() {  # $1 = tipo de error de la API, $2 = mensaje
    jq -cn --arg t "$1" --arg m "$2" '{type:"error",error:{type:$t,message:$m}}'
}

cabecera() {  # $1 = nombre: su valor en la línea de cabeceras del pedido
    sed -n '2p' "$DATOS/cola-$COLA$N-pedido.txt" | tr '\t' '\n' | sed -n "s/^$1: //p"
}

# Ejecuta Claude Code como el usuario «agente» (si existe y somos root), con un entorno limpio.
claude_aislado() {  # $1 = carpeta de trabajo, $2 = token, resto = argumentos de claude
    dir="$1"; tok="$2"; shift 2
    # Con la IA propia: Claude Code habla con Ollama (API compatible con Anthropic) y todo modelo es el local
    if [ -n "$OLLAMA" ]; then
        set -- ANTHROPIC_BASE_URL="${OLLAMA_URL:-http://127.0.0.1:11434}" ANTHROPIC_AUTH_TOKEN=ollama ANTHROPIC_API_KEY= \
            ANTHROPIC_DEFAULT_HAIKU_MODEL="$MODELO_IA" ANTHROPIC_DEFAULT_SONNET_MODEL="$MODELO_IA" ANTHROPIC_DEFAULT_OPUS_MODEL="$MODELO_IA" \
            CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 MAX_THINKING_TOKENS=0 API_TIMEOUT_MS=1800000 claude -p "$@"
    else
        set -- CLAUDE_CODE_OAUTH_TOKEN="$tok" claude -p "$@"
    fi
    if [ "$(id -u)" = "0" ] && id "$AGENTE" > /dev/null 2>&1; then
        chown -R "$AGENTE" "$TMP/home" "$dir"
        ( cd "$dir" && timeout "$LIMITE" nice -n 5 runuser -u "$AGENTE" -- env -i HOME="$TMP/home" PATH="/usr/local/bin:/usr/bin:/bin" \
            LANG=C.UTF-8 DISABLE_AUTOUPDATER=1 "$@" )
    else
        ( cd "$dir" && timeout "$LIMITE" env HOME="$TMP/home" "$@" )
    fi
}

# Lo que el agente cambió en la copia del repo, como etiquetas @@ARCHIVO / @@BORRAR para el servidor.
# Los archivos que el agente ya escribió en su respuesta con @@ARCHIVO no se repiten.
cambios_del_repo() {  # $1 = carpeta del repo, $2 = archivo con la respuesta del agente
    copia="$1"
    git -c safe.directory='*' -C "$copia" add -A > /dev/null 2>&1
    git -c safe.directory='*' -C "$copia" diff --cached --name-status --no-renames | while IFS="$(printf '\t')" read -r estado ruta; do
        case "$ruta" in .godot/*|*.import|*.uid|.estudio/salida/*|.git/*|*__pycache__/*|*.pyc|tools/kit/*|capturas/*|*_vista.png|referencias/*) continue ;; esac
        if grep -qxF "@@ARCHIVO $ruta" "$2"; then continue; fi
        if [ "$estado" = "D" ]; then
            printf '\n@@BORRAR %s' "$ruta"
            continue
        fi
        f="$copia/$ruta"
        [ -f "$f" ] || continue
        tam=$(wc -c < "$f")
        if grep -Iq . "$f" 2>/dev/null || [ "$tam" -eq 0 ]; then
            [ "$tam" -le "$MAX_TEXTO" ] || continue
            printf '\n@@ARCHIVO %s\n' "$ruta"
            cat "$f"
        else
            [ "$tam" -le "$MAX_BINARIO" ] || continue
            printf '\n@@ARCHIVO %s\nbase64:' "$ruta"
            base64 -w0 "$f"
        fi
    done
}

while true; do
    pedido=""
    [ -f "$DATOS/cola-$COLA$N-numero.txt" ] && read -r pedido < "$DATOS/cola-$COLA$N-numero.txt"  # sin lanzar procesos
    if [ -n "$pedido" ] && [ "$pedido" != "$hecho" ]; then
        sed -n '3p' "$DATOS/cola-$COLA$N-pedido.txt" > "$TMP/cuerpo.json"
        token=$(cabecera claude-token)
        [ -n "$token" ] || token="${CLAUDE_CODE_OAUTH_TOKEN:-}"
        [ -n "$OLLAMA" ] && token="ollama"
        repo=$(cabecera git-repo); rama=$(cabecera git-rama); gtoken=$(cabecera git-token); bash_ok=$(cabecera agente-bash); refs=$(cabecera referencias)
        inicio=$(date +%s)
        rm -rf "$TMP/trabajo" "$TMP/salida.json" "$TMP/errores.txt" "$TMP/sistema.txt"
        mkdir -p "$TMP/trabajo" "$TMP/home"
        if ! jq -e . "$TMP/cuerpo.json" > /dev/null 2>&1; then
            responder_error invalid_request_error "Pedido ilegible" > "$TMP/respuesta.json"
        elif [ -z "$token" ]; then
            responder_error authentication_error "Falta el token de Claude Code (claude setup-token)" > "$TMP/respuesta.json"
        else
            jq -r '.system' "$TMP/cuerpo.json" > "$TMP/trabajo/.sistema.txt"
            # La conversación: el mensaje; y si la IA se cortó, lo que ya escribió y la petición de seguir
            jq -r 'if (.messages | length) == 1 then .messages[0].content
                   else .messages[0].content + "\n\n=== LO QUE YA ESCRIBISTE ANTES DE CORTARTE ===\n" + .messages[1].content + "\n=== FIN ===\n\n" + .messages[2].content end' "$TMP/cuerpo.json" > "$TMP/mensaje.txt"
            modelo=$(jq -r '.model // "sonnet"' "$TMP/cuerpo.json")
            MODELO_IA="$modelo"
            if [ -n "$OLLAMA" ] && [ -s "$DATOS/ia-local-modelo.txt" ]; then
                read -r MODELO_IA < "$DATOS/ia-local-modelo.txt"  # el alias calibrado (hilos y contexto)
                modelo="$MODELO_IA"
            fi
            esfuerzo=$(jq -r '.output_config.effort // empty' "$TMP/cuerpo.json")
            # Con repo: una copia de la rama, sin el token dentro
            dir="$TMP/trabajo"
            herramientas="WebSearch,WebFetch"
            [ -n "$OLLAMA" ] && herramientas="WebFetch"
            turnos=40
            if [ -n "$repo" ] && [ -n "$gtoken" ] && command -v git > /dev/null 2>&1; then
                url="${GIT_BASE_URL:-https://x-access-token:$gtoken@github.com}/$repo.git"
                if timeout 180 git clone -q --depth 1 -b "${rama:-main}" "$url" "$TMP/trabajo/repo" 2> /dev/null \
                   || timeout 180 git clone -q --depth 1 "$url" "$TMP/trabajo/repo" 2> /dev/null; then
                    git -C "$TMP/trabajo/repo" remote set-url origin "https://github.com/$repo.git"
                    # El kit del estudio, siempre al día en la copia (no cuenta como cambio del agente)
                    if [ -d "${KIT_DIR:-plantillas/kit}" ]; then
                        mkdir -p "$TMP/trabajo/repo/tools/kit" && cp "${KIT_DIR:-plantillas/kit}"/* "$TMP/trabajo/repo/tools/kit/" 2> /dev/null
                    fi
                    dir="$TMP/trabajo/repo"
                    mv "$TMP/trabajo/.sistema.txt" "$TMP/sistema.txt"
                    # Las herramientas según la profesión: las técnicas y artísticas también tienen Bash
                    herramientas="Read,Glob,Grep,Write,Edit,WebSearch,WebFetch"
                    # La IA propia, con menos herramientas: menos texto que leer en cada vuelta (va en CPU)
                    [ -n "$OLLAMA" ] && herramientas="Read,Glob,Write,Edit"
                    [ "$bash_ok" = "si" ] && herramientas="$herramientas,Bash"
                    turnos=80
                    [ -n "$OLLAMA" ] && turnos=30
                else
                    echo "$QUIEN: no pude clonar $repo ($rama); sigue sin copia del repo"
                fi
            fi
            [ -f "$TMP/sistema.txt" ] || mv "$TMP/trabajo/.sistema.txt" "$TMP/sistema.txt"
            # Las imágenes de referencia del dueño, en referencias/ (el agente las mira con Read; no se suben al repo)
            case "$refs" in *[!a-zA-Z0-9]*|"") ;; *)
                for b64 in "$DATOS"/ref-"$refs"-*.b64; do
                    [ -s "$b64" ] || continue
                    mkdir -p "$dir/referencias"
                    nombre=$(basename "$b64" .b64); nombre="${nombre#ref-$refs-}"
                    base64 -d "$b64" > "$dir/referencias/$nombre" 2> /dev/null || rm -f "$dir/referencias/$nombre"
                done
                if [ -d "$dir/referencias" ]; then case ",$herramientas," in *,Read,*) ;; *) herramientas="Read,$herramientas" ;; esac; fi ;;
            esac
            chmod 644 "$TMP/sistema.txt"
            set -- --system-prompt-file "$TMP/sistema.txt" --model "$modelo" --output-format json \
                --tools "$herramientas" --allowedTools "$herramientas" --permission-mode dontAsk \
                --no-session-persistence --max-turns "$turnos"
            [ -n "$esfuerzo" ] && [ -z "$OLLAMA" ] && set -- "$@" --effort "$esfuerzo"
            claude_aislado "$dir" "$token" "$@" < "$TMP/mensaje.txt" > "$TMP/salida.json" 2> "$TMP/errores.txt"
            if jq -e '.type == "result"' "$TMP/salida.json" > /dev/null 2>&1; then
                if jq -e '.is_error == false and (.result | length) > 0' "$TMP/salida.json" > /dev/null 2>&1; then
                    jq -r '.result' "$TMP/salida.json" > "$TMP/texto.txt"
                    if [ "$dir" != "$TMP/trabajo" ]; then
                        cambios_del_repo "$dir" "$TMP/texto.txt" >> "$TMP/texto.txt"
                    fi
                    jq -c --rawfile texto "$TMP/texto.txt" '{type:"message",role:"assistant",content:[{type:"text",text:$texto}],stop_reason:"end_turn",
                            usage:{input_tokens:((.usage.input_tokens // 0) + (.usage.cache_read_input_tokens // 0) + (.usage.cache_creation_input_tokens // 0)),
                                   output_tokens:(.usage.output_tokens // 0)}}' "$TMP/salida.json" > "$TMP/respuesta.json"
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
        cache=$(jq -r '"\(.usage.cache_read_input_tokens // 0) de caché"' "$TMP/salida.json" 2>/dev/null)
        echo "$QUIEN: pedido $pedido en $(( $(date +%s) - inicio )) s · ${repo:-sin repo} · ${cache:-}"
        cp "$TMP/respuesta.json" "$DATOS/cola-$COLA$N-respuesta.txt"
        printf '%s' "$pedido" > "$DATOS/cola-$COLA$N-hecho.txt"
        hecho="$pedido"
    fi
    sleep 1
done
