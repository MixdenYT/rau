#!/bin/sh
# Sube la documentación de docs/ a la wiki de GitHub (un repositorio aparte: <repositorio>.wiki.git). Las páginas
# las genera herramientas/wiki.rau; esto solo clona la wiki, las pone y las sube.
# Uso, desde la raíz del repositorio y con permiso para escribir en él:
#     sh herramientas/publicar-wiki.sh            (genera las páginas y las sube)
#     sh herramientas/publicar-wiki.sh --probar   (solo las genera, en target/wiki)
set -e
REPO=${RAU_REPO:-MixdenYT/rau}
RAU=${RAU:-target/rau-propio/rau}
[ -x "$RAU" ] || RAU=rau

rm -rf target/wiki
if [ "$1" != "--probar" ]; then
    git clone -q "https://github.com/$REPO.wiki.git" target/wiki
    # (Fuera lo que hubiera: la wiki es una copia de docs/.)
    rm -f target/wiki/*.md
fi
"$RAU" herramientas/wiki.rau target/wiki
if [ "$1" = "--probar" ]; then
    exit 0
fi
cd target/wiki
git add -A
if git diff --cached --quiet; then
    echo "la wiki ya está al día"
    exit 0
fi
git commit -q -m "Documentación al día con docs/"
git push -q origin HEAD
echo "wiki publicada: https://github.com/$REPO/wiki"
