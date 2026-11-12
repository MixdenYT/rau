#!/usr/bin/env python3
"""Música chiptune a partir de un texto tipo «tracker». Hace un bucle que encaja sin saltos.

    python3 tools/kit/musica.py musica/tema.txt assets/audio/tema.ogg

Formato del .txt (# son comentarios):

    tempo 120          pulsos por minuto
    pasos 4            pasos por pulso (4 = semicorcheas)
    repetir 2          cuántas veces se repite el patrón en el archivo
    canal melodia cuadrada 0.30
    C5 . E5 . G5 . E5 . | D5 - - - B4 . G4 .
    canal bajo triangulo 0.45
    C3 - - - G2 - - - | A2 - - - F2 - - -
    canal ritmo bateria 0.35
    k . h . s . h . | k k h . s . h h

Notas: C D E F G A B con # o b y octava (C#4, Eb3). «.» = silencio, «-» = sigue sonando la nota anterior.
Bateria: k = bombo, s = caja, h = charles. «|» solo sirve para leer mejor. Instrumentos: cuadrada, pulso
(cuadrada estrecha), triangulo, sierra, seno, bateria. Todos los canales se alargan al más largo.
"""
import argparse
import re
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from sfx import SR, guardar  # noqa: E402

SEMITONOS = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}


def frecuencia(nota):
    letra, resto = nota[0].upper(), nota[1:]
    alter = 0
    while resto and resto[0] in "#b":
        alter += 1 if resto[0] == "#" else -1
        resto = resto[1:]
    midi = 12 * (int(resto) + 1) + SEMITONOS[letra] + alter
    return 440.0 * 2 ** ((midi - 69) / 12)


def tono(forma, f, n):
    fase = np.arange(n) * f / SR
    if forma == "cuadrada":
        s = np.where(fase % 1 < 0.5, 1.0, -1.0)
    elif forma == "pulso":
        s = np.where(fase % 1 < 0.25, 1.0, -1.0)
    elif forma == "triangulo":
        s = 4 * np.abs(fase % 1 - 0.5) - 1
    elif forma == "sierra":
        s = 2 * (fase % 1) - 1
    else:
        s = np.sin(2 * np.pi * fase)
    env = np.ones(n)
    a, r = min(n, int(0.004 * SR)), min(n, int(0.03 * SR))
    env[:a] = np.linspace(0, 1, a)
    env[-r:] *= np.linspace(1, 0, r)
    return s * env * (0.85 + 0.15 * np.exp(-np.arange(n) / (SR * 0.15)))


def golpe(letra, n, rng):
    t = np.arange(n) / SR
    if letra == "k":
        f = 120 * np.exp(-t * 25) + 45
        s = np.sin(2 * np.pi * np.cumsum(f) / SR) * np.exp(-t * 9)
    elif letra == "s":
        s = rng.uniform(-1, 1, n) * np.exp(-t * 22) * 0.8 + np.sin(2 * np.pi * 190 * t) * np.exp(-t * 30) * 0.4
    else:
        s = rng.uniform(-1, 1, n) * np.exp(-t * 70) * 0.5
    return s


def leer(ruta):
    cfg, canales, actual = {"tempo": 120, "pasos": 4, "repetir": 1}, [], None
    for linea in Path(ruta).read_text(encoding="utf-8").splitlines():
        if linea.strip().startswith("#"):
            continue
        limpia = re.sub(r"\s#\s.*$", "", linea).strip()  # «# comentario» al final; C#4 no es comentario
        if not limpia:
            continue
        partes = limpia.split()
        if partes[0] in ("tempo", "pasos", "repetir"):
            cfg[partes[0]] = float(partes[1])
        elif partes[0] == "canal":
            actual = {"nombre": partes[1], "forma": partes[2], "vol": float(partes[3]) if len(partes) > 3 else 0.3, "pasos": []}
            canales.append(actual)
        elif actual is not None:
            actual["pasos"] += [p for p in partes if p != "|"]
    return cfg, canales


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("entrada")
    p.add_argument("salida")
    a = p.parse_args()
    cfg, canales = leer(a.entrada)
    if not canales:
        sys.exit("no hay canales")
    paso = int(SR * 60 / cfg["tempo"] / cfg["pasos"])
    largo = max(len(c["pasos"]) for c in canales)
    total = np.zeros(paso * largo)
    rng = np.random.default_rng(1)
    for c in canales:
        pasos = c["pasos"] + ["."] * (largo - len(c["pasos"]))
        pista = np.zeros_like(total)
        i = 0
        while i < largo:
            simbolo = pasos[i]
            if simbolo in (".", "-"):
                i += 1
                continue
            dur = 1
            while i + dur < largo and pasos[i + dur] == "-":
                dur += 1
            n = paso * dur
            s = golpe(simbolo, n, rng) if c["forma"] == "bateria" else tono(c["forma"], frecuencia(simbolo), n)
            pista[i * paso:i * paso + n] += s
            i += dur
        total += pista * c["vol"]
    total = np.tile(total, int(cfg["repetir"]))
    total = total / max(np.abs(total).max(), 1e-9) * 0.85
    final = guardar(total, a.salida)
    print(f"{final}: {largo} pasos x {int(cfg['repetir'])}, {len(total) / SR:.1f} s")


if __name__ == "__main__":
    main()
