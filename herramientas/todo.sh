#!/bin/sh
# Rehace todo lo que se genera, en orden, después de cambiar el runtime o el compilador: el runtime y la orden
# `rau` (el punto fijo), el código de sistema de Linux (si hay `as`) y el compilador para JavaScript.
set -e
cd "$(dirname "$0")/.."
sh herramientas/construir.sh
if command -v as >/dev/null && [ "$(uname -s)" = Linux ]; then
    sh herramientas/sistema-linux.sh > /dev/null
    # Si el código de sistema cambió, la orden se rehace con él dentro.
    git diff --quiet -- compilador/nativo.rau 2>/dev/null || sh herramientas/construir.sh
fi
sh herramientas/compilador-rau.sh
