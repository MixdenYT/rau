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
# Un único gitero: hace las operaciones con GitHub de una en una
(while true; do $GITERO; sleep 2; done) &
exec $SERVIDOR
