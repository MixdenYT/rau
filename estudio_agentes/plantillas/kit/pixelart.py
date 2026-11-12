#!/usr/bin/env python3
"""Pixel art a partir de texto: dibujas cada fotograma con letras y este script hace el PNG, la tira de
fotogramas (spritesheet), un SpriteFrames de Godot (.tres) y una vista previa grande para mirarla.

    python3 tools/kit/pixelart.py sprites/heroe.txt assets/sprites/heroe.png
    python3 tools/kit/pixelart.py sprites/heroe.txt assets/sprites/heroe.png --godot res://assets/sprites/heroe.png

Formato del .txt (líneas que empiezan por # son comentarios):

    paleta
    . transparente
    k #1a1c2c
    p #f4b41b
    fps 8
    animacion andar          (opcional: si no hay, todo va a «defecto»)
    fotograma
    ..kk..
    .kppk.
    fotograma
    ...

Todos los fotogramas miden lo mismo (el más grande manda; los pequeños se rellenan con transparente).
Salidas: <salida>.png (tira horizontal), <salida>_vista.png (x8, para mirarla con Read),
<salida>_frames.tres si das --godot (la ruta res:// del PNG).
"""
import argparse
import sys
from pathlib import Path

from PIL import Image


def color(texto):
    t = texto.strip().lower()
    if t in ("transparente", "none", "-"):
        return (0, 0, 0, 0)
    t = t.lstrip("#")
    if len(t) == 3:
        t = "".join(c * 2 for c in t)
    if len(t) == 6:
        t += "ff"
    if len(t) != 8:
        raise ValueError(f"color no válido: {texto}")
    return tuple(int(t[i:i + 2], 16) for i in (0, 2, 4, 6))


def leer(ruta):
    paleta, animaciones, fps = {}, [], 8
    actual, fotograma, modo = None, None, None
    for n, linea in enumerate(Path(ruta).read_text(encoding="utf-8").splitlines(), 1):
        limpia = linea.rstrip()
        if not limpia.strip() or limpia.lstrip().startswith("#"):
            continue
        palabra = limpia.split()[0].lower()
        if palabra == "paleta":
            modo = "paleta"
        elif palabra == "fps":
            fps = float(limpia.split()[1])
        elif palabra == "animacion":
            actual = {"nombre": limpia.split(None, 1)[1].strip(), "fotogramas": []}
            animaciones.append(actual)
            modo = None
        elif palabra == "fotograma":
            if actual is None:
                actual = {"nombre": "defecto", "fotogramas": []}
                animaciones.append(actual)
            fotograma = []
            actual["fotogramas"].append(fotograma)
            modo = "fotograma"
        elif modo == "paleta":
            partes = limpia.split(None, 1)
            if len(partes) != 2 or len(partes[0]) != 1:
                sys.exit(f"línea {n}: en la paleta va «letra color»")
            paleta[partes[0]] = color(partes[1])
        elif modo == "fotograma":
            fotograma.append(limpia.strip())
        else:
            sys.exit(f"línea {n}: no entiendo «{limpia}»")
    paleta.setdefault(".", (0, 0, 0, 0))
    if not animaciones or not any(a["fotogramas"] for a in animaciones):
        sys.exit("no hay ningún fotograma")
    return paleta, animaciones, fps


def pintar(filas, paleta, ancho, alto):
    img = Image.new("RGBA", (ancho, alto), (0, 0, 0, 0))
    for y, fila in enumerate(filas):
        for x, letra in enumerate(fila):
            if letra not in paleta:
                sys.exit(f"la letra «{letra}» no está en la paleta")
            img.putpixel((x, y), paleta[letra])
    return img


def tres(ruta_res, animaciones, ancho, alto, fps):
    subs, anims, i = [], [], 0
    for a in animaciones:
        cuadros = []
        for _ in a["fotogramas"]:
            subs.append(f'[sub_resource type="AtlasTexture" id="f{i}"]\natlas = ExtResource("1")\n'
                        f"region = Rect2({i * ancho}, 0, {ancho}, {alto})\n")
            cuadros.append(f'{{\n"duration": 1.0,\n"texture": SubResource("f{i}")\n}}')
            i += 1
        anims.append('{\n"frames": [' + ", ".join(cuadros) + f'],\n"loop": true,\n"name": &"{a["nombre"]}",\n'
                     f'"speed": {fps}\n}}')
    return ('[gd_resource type="SpriteFrames" format=3]\n\n'
            f'[ext_resource type="Texture2D" path="{ruta_res}" id="1"]\n\n' + "\n".join(subs) +
            "\n[resource]\nanimations = [" + ", ".join(anims) + "]\n")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("entrada")
    p.add_argument("salida", help="PNG de salida (tira horizontal de fotogramas)")
    p.add_argument("--godot", help="ruta res:// del PNG: escribe también <salida>_frames.tres")
    p.add_argument("--escala", type=int, default=1, help="multiplica el tamaño de los píxeles en el PNG final")
    a = p.parse_args()
    paleta, animaciones, fps = leer(a.entrada)
    todos = [f for an in animaciones for f in an["fotogramas"]]
    alto = max(len(f) for f in todos)
    ancho = max(len(fila) for f in todos for fila in f)
    tira = Image.new("RGBA", (ancho * len(todos), alto), (0, 0, 0, 0))
    for i, f in enumerate(todos):
        tira.paste(pintar(f, paleta, ancho, alto), (i * ancho, 0))
    salida = Path(a.salida)
    salida.parent.mkdir(parents=True, exist_ok=True)
    final = tira.resize((tira.width * a.escala, tira.height * a.escala), Image.NEAREST) if a.escala > 1 else tira
    final.save(salida)
    vista = Image.new("RGBA", tira.size, (40, 40, 52, 255))
    vista.alpha_composite(tira)
    vista.resize((tira.width * 8, tira.height * 8), Image.NEAREST).save(salida.with_name(salida.stem + "_vista.png"))
    if a.godot:
        salida.with_name(salida.stem + "_frames.tres").write_text(
            tres(a.godot, animaciones, ancho * a.escala, alto * a.escala, fps), encoding="utf-8")
    print(f"{salida}: {len(todos)} fotogramas de {ancho}x{alto} en {len(animaciones)} animaciones")


if __name__ == "__main__":
    main()
