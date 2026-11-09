#!/usr/bin/env bash
# Lo ejecuta GitHub Actions en cada Pull Request, en Ubuntu con una pantalla virtual (xvfb, 1280x720).
# Tiene que COMPILAR el proyecto, EJECUTARLO y dejar capturas PNG en .estudio/salida/
# (el QA del estudio las revisa antes de fusionar). Si algo falla, que termine con error.
#
# El equipo de programación lo adapta al proyecto. Ejemplos:
#   Web estática:
#     npx -y playwright@1.47.2 install --with-deps chromium
#     python3 -m http.server 8000 & sleep 2
#     npx -y playwright@1.47.2 screenshot --viewport-size=1280,720 http://localhost:8000 .estudio/salida/inicio.png
#   Programa de escritorio o juego (con pantalla virtual):
#     ./compilar.sh && (./mi_juego & sleep 8; import -window root .estudio/salida/juego.png; kill %1)
set -euo pipefail
mkdir -p .estudio/salida
echo "Todavía no hay capturas: falta adaptar .estudio/capturar.sh al proyecto."
