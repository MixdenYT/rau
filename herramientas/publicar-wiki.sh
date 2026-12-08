#!/bin/sh
# Copia la documentación de docs/ a la wiki de GitHub (un repositorio aparte: <repositorio>.wiki.git).
# Uso, desde la raíz del repositorio y con permiso para escribir en él:
#     sh herramientas/publicar-wiki.sh            (prepara las páginas y las sube)
#     sh herramientas/publicar-wiki.sh --probar   (solo las prepara, en target/wiki)
# Los enlaces entre documentos pasan a ser enlaces entre páginas de la wiki; los que apuntan a archivos del
# repositorio (ejemplos, imágenes), enlaces al repositorio.
set -e
REPO=${RAU_REPO:-MixdenYT/rau}
RAMA=${RAU_RAMA:-main}
BLOB="https://github.com/$REPO/blob/$RAMA"
RAW="https://raw.githubusercontent.com/$REPO/$RAMA"

rm -rf target/wiki
if [ "$1" = "--probar" ]; then
    mkdir -p target/wiki
else
    git clone -q "https://github.com/$REPO.wiki.git" target/wiki
    # (Fuera lo que hubiera: la wiki es una copia de docs/.)
    rm -f target/wiki/*.md
fi

pagina() {
    # $1: el archivo de docs/; $2: el nombre de la página.
    sed -e 's#](GUIA\.md#](Guía#g' \
        -e 's#](ESPECIFICACION\.md#](Especificación#g' \
        -e 's#](NATIVO\.md#](Nativo#g' \
        -e 's#](WASM\.md#](WebAssembly#g' \
        -e 's#](JUEGOS\.md#](Juegos#g' \
        -e 's#](INVESTIGACION\.md#](Investigación#g' \
        -e "s#](img/#]($RAW/docs/img/#g" \
        -e "s#](\.\./#]($BLOB/#g" \
        "docs/$1" > "target/wiki/$2.md"
}
pagina GUIA.md Guía
pagina ESPECIFICACION.md Especificación
pagina NATIVO.md Nativo
pagina WASM.md WebAssembly
pagina JUEGOS.md Juegos
pagina INVESTIGACION.md Investigación

cat > target/wiki/Home.md <<FIN
# Rau

Rau es un lenguaje de programación en español, con archivos \`.rau\`, que se compila a sí mismo y genera ejecutables nativos y WebAssembly sin depender de otro lenguaje.

Esta wiki recoge la documentación del lenguaje. La fuente es la carpeta [\`docs/\`](https://github.com/$REPO/tree/$RAMA/docs) del repositorio.

## Páginas

- **[Guía](Guía)**: el lenguaje paso a paso, con ejemplos.
- **[Especificación](Especificación)**: la referencia de la sintaxis y de lo que hace cada construcción.
- **[Nativo](Nativo)**: los ejecutables nativos: memoria, archivos, ventanas y gráficos.
- **[WebAssembly](WebAssembly)**: compilar a WebAssembly y usarlo desde la web.
- **[Juegos](Juegos)**: hacer juegos con Rau.
- **[Investigación](Investigación)**: notas de diseño del compilador.

## Empezar

Instalación, primeros pasos y comparativa de velocidad: en el [README del repositorio](https://github.com/$REPO#readme).
FIN

cat > target/wiki/_Sidebar.md <<FIN
**[Rau](Home)**

- [Guía](Guía)
- [Especificación](Especificación)
- [Nativo](Nativo)
- [WebAssembly](WebAssembly)
- [Juegos](Juegos)
- [Investigación](Investigación)
FIN

if [ "$1" = "--probar" ]; then
    echo "wiki preparada en target/wiki"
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
