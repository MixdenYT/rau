#!/usr/bin/env python3
"""Texturas que se repiten sin costuras (tileables), por procedimiento: hierba, piedra, tierra, arena, agua,
madera, nieve, lava, ladrillo o ruido. En estilo pixel art (pocos colores) o suave.

    python3 tools/kit/textura.py hierba assets/texturas/hierba.png --tam 32 --semilla 4
    python3 tools/kit/textura.py piedra assets/texturas/piedra.png --tam 64 --suave
    python3 tools/kit/textura.py ladrillo out.png --colores "#5a2e1e,#8a4b2f,#b8683f,#3b1f17"
    python3 tools/kit/textura.py hierba tiles.png --variantes 4        (tira con 4 variantes)

Además deja <salida>_vista.png (3x3 repeticiones, ampliada) para comprobar con Read que no se notan costuras.
"""
import argparse
from pathlib import Path

import numpy as np
from PIL import Image

PALETAS = {
    "hierba": ["#2d5a27", "#3e7a35", "#5a9e48", "#7cc35f"],
    "piedra": ["#3d3d46", "#5b5b66", "#7c7c88", "#a3a3ad"],
    "tierra": ["#4a2f1d", "#6b4428", "#8a5a36", "#a8744a"],
    "arena": ["#c9a66b", "#dbbb7e", "#e8cc92", "#f3dcaa"],
    "agua": ["#1b3a6b", "#24508f", "#3470b5", "#5c97d6"],
    "madera": ["#4a2c17", "#6a3f20", "#8b562d", "#a86d3c"],
    "nieve": ["#a9b8cc", "#c7d3e3", "#e1e9f3", "#ffffff"],
    "lava": ["#3a0b06", "#9c1c0c", "#e04d14", "#ffb02e"],
    "ladrillo": ["#3b1f17", "#5a2e1e", "#8a4b2f", "#b8683f"],
    "ruido": ["#202020", "#606060", "#a0a0a0", "#e0e0e0"],
}


def hex_rgb(h):
    h = h.strip().lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


def ruido(tam, celdas, rng):
    """Ruido de valor que se repite: la rejilla es periódica y se interpola con suavizado."""
    rej = rng.random((celdas, celdas))
    coord = np.arange(tam) * celdas / tam
    i0 = np.floor(coord).astype(int)
    f = coord - i0
    f = f * f * (3 - 2 * f)
    i1 = (i0 + 1) % celdas
    a = rej[np.ix_(i0, i0)]
    b = rej[np.ix_(i0, i1)]
    c = rej[np.ix_(i1, i0)]
    d = rej[np.ix_(i1, i1)]
    fy, fx = f[:, None], f[None, :]
    return (a * (1 - fx) + b * fx) * (1 - fy) + (c * (1 - fx) + d * fx) * fy


def fbm(tam, rng, base=4, octavas=4):
    total, peso, suma = np.zeros((tam, tam)), 1.0, 0.0
    for o in range(octavas):
        celdas = min(base * 2 ** o, tam)
        total += ruido(tam, celdas, rng) * peso
        suma += peso
        peso *= 0.5
    return total / suma


def celulas(tam, n, rng):
    """Distancia al punto más cercano (Worley), repetible: los puntos se copian en las 9 casillas vecinas."""
    pts = rng.random((n, 2)) * tam
    yy, xx = np.mgrid[0:tam, 0:tam]
    mejor = np.full((tam, tam), np.inf)
    for dy in (-tam, 0, tam):
        for dx in (-tam, 0, tam):
            for py, px in pts:
                mejor = np.minimum(mejor, np.hypot(yy - (py + dy), xx - (px + dx)))
    return mejor / mejor.max()


def campo(tipo, tam, rng):
    yy, xx = np.mgrid[0:tam, 0:tam] / tam
    if tipo == "hierba":
        return 0.6 * fbm(tam, rng, 4) + 0.4 * fbm(tam, rng, max(8, tam // 4), 2)
    if tipo == "piedra":
        return 0.55 * celulas(tam, 6, rng) + 0.45 * fbm(tam, rng, 4)
    if tipo == "agua":
        return 0.5 + 0.25 * np.sin(2 * np.pi * (3 * xx + 2 * yy) + 4 * fbm(tam, rng, 2)) + 0.25 * fbm(tam, rng, 4) - 0.25
    if tipo == "madera":
        return 0.5 + 0.5 * np.sin(2 * np.pi * (6 * xx + 1.5 * fbm(tam, rng, 2, 2)))
    if tipo == "lava":
        return 1 - celulas(tam, 7, rng) * 0.7 - fbm(tam, rng, 4) * 0.3
    if tipo == "ladrillo":
        filas = 4
        fila = np.floor(yy * filas)
        desplaz = (fila % 2) * 0.25
        jx = ((xx + desplaz) * 2) % 1
        jy = (yy * filas) % 1
        junta = (jx < 0.06) | (jy < 0.1)
        return np.where(junta, 0.0, 0.45 + 0.55 * fbm(tam, rng, 4))
    return fbm(tam, rng, 4)  # tierra, arena, nieve, ruido


def colorear(v, colores, suave):
    v = (v - v.min()) / max(v.max() - v.min(), 1e-9)
    cols = np.array([hex_rgb(c) for c in colores], dtype=float)
    if suave:
        pos = v * (len(cols) - 1)
        i = np.clip(np.floor(pos).astype(int), 0, len(cols) - 2)
        t = (pos - i)[..., None]
        rgb = cols[i] * (1 - t) + cols[i + 1] * t
    else:
        rgb = cols[np.clip((v * len(cols)).astype(int), 0, len(cols) - 1)]
    return Image.fromarray(rgb.astype(np.uint8), "RGB")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("tipo", choices=sorted(PALETAS))
    p.add_argument("salida")
    p.add_argument("--tam", type=int, default=32)
    p.add_argument("--semilla", type=int, default=1)
    p.add_argument("--colores", help="paleta propia, de oscuro a claro: \"#111,#222,...\"")
    p.add_argument("--suave", action="store_true", help="degradado suave en vez de pocos colores (pixel art)")
    p.add_argument("--variantes", type=int, default=1, help="varias versiones en una tira horizontal")
    a = p.parse_args()
    colores = a.colores.split(",") if a.colores else PALETAS[a.tipo]
    rng = np.random.default_rng(a.semilla)
    imgs = [colorear(campo(a.tipo, a.tam, rng), colores, a.suave) for _ in range(a.variantes)]
    tira = Image.new("RGB", (a.tam * len(imgs), a.tam))
    for i, im in enumerate(imgs):
        tira.paste(im, (i * a.tam, 0))
    salida = Path(a.salida)
    salida.parent.mkdir(parents=True, exist_ok=True)
    tira.save(salida)
    vista = Image.new("RGB", (a.tam * 3, a.tam * 3))
    for y in range(3):
        for x in range(3):
            vista.paste(imgs[0], (x * a.tam, y * a.tam))
    escala = max(1, 384 // (a.tam * 3))
    vista.resize((vista.width * escala, vista.height * escala), Image.NEAREST).save(salida.with_name(salida.stem + "_vista.png"))
    print(f"{salida}: {a.tipo} {a.tam}x{a.tam}, {len(imgs)} variante(s)")


if __name__ == "__main__":
    main()
