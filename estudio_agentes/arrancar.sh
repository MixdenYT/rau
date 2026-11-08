#!/bin/sh
# Arranca el estudio: varios trabajadores (llamadas a la IA) y el servidor web, todos escritos en Ara.
# Si un trabajador se cae, se vuelve a lanzar; si se cae el servidor, se cae el contenedor y la plataforma lo reinicia.
set -e
cd "$(dirname "$0")"
export DATA_DIR="${DATA_DIR:-datos}"
mkdir -p "$DATA_DIR"
N="${TRABAJADORES:-4}"
SERVIDOR="${SERVIDOR:-./servidor}"
TRABAJADOR="${TRABAJADOR:-./trabajador}"
i=0
while [ "$i" -lt "$N" ]; do
    (while true; do NUMERO=$i $TRABAJADOR; sleep 2; done) &
    i=$((i + 1))
done
exec $SERVIDOR
