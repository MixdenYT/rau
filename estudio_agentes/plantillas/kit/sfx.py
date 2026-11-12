#!/usr/bin/env python3
"""Efectos de sonido retro (al estilo sfxr) con un solo comando. Cada semilla da una variación distinta.

    python3 tools/kit/sfx.py salto assets/audio/salto.ogg
    python3 tools/kit/sfx.py golpe assets/audio/golpe.ogg --semilla 7 --volumen 0.8
    python3 tools/kit/sfx.py moneda out.wav

Tipos: salto, moneda, golpe, explosion, disparo, powerup, dano, click, paso, muerte, laser.
Si la salida acaba en .ogg y hay ffmpeg, se convierte; si no, se guarda .wav.
"""
import argparse
import shutil
import subprocess
import wave
from pathlib import Path

import numpy as np

SR = 44100

# forma, frecuencia inicial, final (Hz), duración (s), ataque, caída, ruido extra, vibrato
PRESETS = {
    "salto": ("cuadrada", 280, 620, 0.22, 0.005, 0.18, 0.0, 0),
    "moneda": ("cuadrada", 990, 990, 0.25, 0.002, 0.2, 0.0, 0),
    "golpe": ("ruido", 600, 120, 0.15, 0.001, 0.13, 1.0, 0),
    "explosion": ("ruido", 400, 40, 0.7, 0.002, 0.65, 1.0, 0),
    "disparo": ("sierra", 900, 180, 0.18, 0.001, 0.16, 0.2, 0),
    "powerup": ("cuadrada", 300, 900, 0.5, 0.01, 0.2, 0.0, 6),
    "dano": ("sierra", 420, 160, 0.25, 0.001, 0.22, 0.4, 0),
    "click": ("cuadrada", 1400, 1200, 0.05, 0.001, 0.04, 0.0, 0),
    "paso": ("ruido", 300, 200, 0.07, 0.001, 0.06, 1.0, 0),
    "muerte": ("triangulo", 500, 60, 0.9, 0.005, 0.8, 0.1, 5),
    "laser": ("cuadrada", 1600, 300, 0.2, 0.001, 0.18, 0.0, 0),
}


def onda(forma, fase, rng):
    if forma == "cuadrada":
        return np.where((fase % 1) < 0.5, 1.0, -1.0)
    if forma == "sierra":
        return 2 * (fase % 1) - 1
    if forma == "triangulo":
        return 4 * np.abs((fase % 1) - 0.5) - 1
    if forma == "seno":
        return np.sin(2 * np.pi * fase)
    return rng.uniform(-1, 1, len(fase))


def generar(tipo, semilla, volumen):
    forma, f0, f1, dur, ataque, caida, extra_ruido, vibrato = PRESETS[tipo]
    rng = np.random.default_rng(semilla)
    var = 1 + rng.uniform(-0.15, 0.15)
    f0, f1, dur = f0 * var, f1 * var * (1 + rng.uniform(-0.1, 0.1)), dur * (1 + rng.uniform(-0.1, 0.1))
    n = int(SR * dur)
    t = np.arange(n) / SR
    freq = f0 * (f1 / f0) ** (t / dur)  # barrido exponencial
    if vibrato:
        freq *= 1 + 0.05 * np.sin(2 * np.pi * vibrato * t)
    if tipo == "moneda":  # arpegio de dos notas
        freq = np.where(t < dur * 0.3, f0, f0 * 4 / 3)
    if tipo == "powerup":  # escalera de notas
        freq = f0 * 2 ** (np.floor(t / dur * 6) * 2 / 12)
    fase = np.cumsum(freq / SR)
    if forma == "ruido":
        # ruido «con tono»: muestreado a la frecuencia actual, como los chips antiguos
        pasos = np.floor(fase * 2).astype(int)
        valores = rng.uniform(-1, 1, pasos.max() + 2)
        s = valores[pasos]
    else:
        s = onda(forma, fase, rng) * (1 - extra_ruido) + rng.uniform(-1, 1, n) * extra_ruido
    env = np.ones(n)
    na = max(1, int(ataque * SR))
    env[:na] = np.linspace(0, 1, na)
    nc = max(1, int(caida * SR))
    env[-nc:] *= np.linspace(1, 0, nc) ** 1.5
    s = s * env
    s = s / max(np.abs(s).max(), 1e-9) * volumen * 0.9
    return s


def guardar(muestras, salida):
    salida = Path(salida)
    salida.parent.mkdir(parents=True, exist_ok=True)
    wav = salida.with_suffix(".wav")
    with wave.open(str(wav), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes((np.clip(muestras, -1, 1) * 32767).astype("<i2").tobytes())
    if salida.suffix == ".ogg" and shutil.which("ffmpeg"):
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(wav), "-c:a", "libvorbis", "-q:a", "5", str(salida)], check=True)
        wav.unlink()
        return salida
    return wav


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("tipo", choices=sorted(PRESETS))
    p.add_argument("salida")
    p.add_argument("--semilla", type=int, default=1)
    p.add_argument("--volumen", type=float, default=0.7)
    a = p.parse_args()
    final = guardar(generar(a.tipo, a.semilla, a.volumen), a.salida)
    print(f"{final}: {a.tipo}")


if __name__ == "__main__":
    main()
