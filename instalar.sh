#!/bin/sh
# Instala la orden `rau` sin compilar nada: descarga de la última publicación el ejecutable escrito en Rau y
# compilado por sí mismo (un solo archivo de unos 3 MB, sin dependencias) y lo deja en ~/.local/bin.
#
#     curl -fsSL https://raw.githubusercontent.com/MixdenYT/ara/main/instalar.sh | sh
#
# Variables: RAU_DESTINO (la carpeta donde dejarlo), RAU_VERSION (una etiqueta, como v1.0.0; por defecto la última)
# y RAU_ORIGEN (otra dirección de la que descargar, para probar el instalador).
set -eu
repositorio="MixdenYT/ara"
destino="${RAU_DESTINO:-$HOME/.local/bin}"
case "$(uname -s) $(uname -m)" in
    "Linux x86_64" | "Linux amd64") archivo=rau-propio-linux-x86_64 ;;
    *)
        echo "error: por ahora este instalador solo tiene la rau sin Rust de Linux x86-64." >&2
        echo "Para $(uname -s) $(uname -m) descarga el paquete de https://github.com/$repositorio/releases" >&2
        exit 1
        ;;
esac
if [ -n "${RAU_ORIGEN:-}" ]; then
    origen="$RAU_ORIGEN"
elif [ -n "${RAU_VERSION:-}" ]; then
    origen="https://github.com/$repositorio/releases/download/$RAU_VERSION"
else
    origen="https://github.com/$repositorio/releases/latest/download"
fi
descargar() {
    if command -v curl > /dev/null 2>&1; then
        curl -fsSL "$1" -o "$2"
    elif command -v wget > /dev/null 2>&1; then
        wget -q "$1" -O "$2"
    else
        echo "error: hace falta curl o wget" >&2
        exit 1
    fi
}
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
echo "Descargando $archivo…"
if ! descargar "$origen/$archivo" "$tmp/$archivo"; then
    echo "error: no se pudo descargar $origen/$archivo" >&2
    exit 1
fi
# La suma de comprobación de la publicación, si se puede mirar.
if command -v sha256sum > /dev/null 2>&1 && descargar "$origen/SHA256SUMS.txt" "$tmp/sumas" 2> /dev/null; then
    esperada="$(grep " $archivo\$" "$tmp/sumas" | cut -d' ' -f1 || true)"
    if [ -n "$esperada" ] && [ "$esperada" != "$(sha256sum "$tmp/$archivo" | cut -d' ' -f1)" ]; then
        echo "error: la suma de comprobación de $archivo no coincide con la publicada" >&2
        exit 1
    fi
fi
chmod +x "$tmp/$archivo"
if ! "$tmp/$archivo" version > /dev/null 2>&1; then
    echo "error: el ejecutable descargado no funciona en este equipo" >&2
    exit 1
fi
mkdir -p "$destino"
mv "$tmp/$archivo" "$destino/rau"
echo "Instalado: $destino/rau ($("$destino/rau" version))"
case ":$PATH:" in
    *":$destino:"*) ;;
    *) echo "Añade $destino a tu PATH para usarla como \`rau\`:  export PATH=\"$destino:\$PATH\"" ;;
esac
