#!/usr/bin/env python3
"""Animación 2D vectorial (estilo «cut-out»): describes las piezas y cómo se mueven en un JSON y sale
  1) una escena de Godot (.tscn) con Polygon2D + AnimationPlayer: vectorial de verdad, nítida a cualquier tamaño;
  2) una tira de fotogramas PNG con suavizado (y su SpriteFrames .tres si das --godot), por si la quieres como sprite;
  3) una vista previa para mirarla con Read.

    python3 tools/kit/vector2d.py anim/slime.json assets/anim/slime --godot res://assets/anim/slime.png

JSON (coordenadas en píxeles, Y hacia abajo como en Godot):
{
  "tam": [128, 128], "fps": 12,
  "partes": [
    {"nombre": "cuerpo", "forma": "elipse", "centro": [64, 84], "radio": [34, 28], "color": "#4ade80",
     "borde": "#14532d", "grosor": 3},
    {"nombre": "ojo", "forma": "circulo", "centro": [54, 76], "radio": 6, "color": "#ffffff", "padre": "cuerpo"},
    {"nombre": "brazo", "forma": "rect", "pos": [90, 74], "tam": [8, 26], "pivote": [94, 76], "color": "#16a34a", "padre": "cuerpo"},
    {"nombre": "pico", "forma": "poligono", "puntos": [[60, 90], [68, 90], [64, 98]], "color": "#f97316", "padre": "cuerpo"}
  ],
  "animaciones": [
    {"nombre": "botar", "duracion": 0.8, "bucle": true, "suave": true, "pistas": [
      {"parte": "cuerpo", "propiedad": "escala_y", "valores": [1, 0.8, 1.1, 1]},
      {"parte": "cuerpo", "propiedad": "y", "valores": [0, 4, -10, 0]},
      {"parte": "brazo", "propiedad": "rot", "valores": [0, -40, 0]}
    ]}
  ]
}

Formas: circulo (centro, radio), elipse (centro, radio [rx, ry]), rect (pos = esquina, tam), poligono (puntos).
Cada pieza gira y escala alrededor de su «pivote» (por defecto, su centro). Las hijas («padre») siguen a su madre.
Se dibujan en el orden de la lista (las últimas, delante). Propiedades de pista: x, y (desplazamiento en píxeles),
rot (grados), escala, escala_x, escala_y, opacidad (0-1). Los valores se reparten a lo largo de la duración;
«suave»: true hace las transiciones con aceleración y frenado (como hace Godot con ease in-out).
"""
import argparse
import json
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pixelart import tres  # noqa: E402

SS = 4  # supermuestreo para bordes suaves


def rgba(h, alfa=1.0):
    h = h.lstrip("#")
    if len(h) == 3:
        h = "".join(c * 2 for c in h)
    r, g, b = (int(h[i:i + 2], 16) for i in (0, 2, 4))
    a = int(h[6:8], 16) if len(h) == 8 else 255
    return (r, g, b, round(a * alfa))


def puntos_de(p):
    forma = p.get("forma", "poligono")
    if forma in ("circulo", "elipse"):
        cx, cy = p["centro"]
        rx, ry = (p["radio"], p["radio"]) if not isinstance(p["radio"], list) else p["radio"]
        n = p.get("lados", 32)
        return [(cx + rx * math.cos(2 * math.pi * i / n), cy + ry * math.sin(2 * math.pi * i / n)) for i in range(n)]
    if forma == "rect":
        x, y = p["pos"]
        w, h = p["tam"]
        return [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
    if forma == "poligono":
        return [tuple(q) for q in p["puntos"]]
    sys.exit(f"forma desconocida: {forma}")


def centro(pts):
    return (sum(x for x, _ in pts) / len(pts), sum(y for _, y in pts) / len(pts))


def facil(t, suave):
    """Lo mismo que ease(t, -2.0) de Godot (entrada y salida suaves) si «suave»; si no, lineal."""
    if not suave:
        return t
    return (2 * t) ** 2 * 0.5 if t < 0.5 else (1 - (1 - (t - 0.5) * 2) ** 2) * 0.5 + 0.5


def valor(valores, t, duracion, suave):
    if len(valores) == 1:
        return valores[0]
    pos = min(max(t / duracion, 0), 1) * (len(valores) - 1)
    i = min(int(pos), len(valores) - 2)
    f = facil(pos - i, suave)
    return valores[i] + (valores[i + 1] - valores[i]) * f


class Pieza:
    def __init__(self, p):
        self.p = p
        self.nombre = p["nombre"]
        self.puntos = puntos_de(p)
        self.pivote = tuple(p.get("pivote", centro(self.puntos)))
        self.padre = p.get("padre")


def estado(piezas, anim, t):
    """Pose en el instante t: para cada pieza, su desplazamiento, giro, escala y opacidad."""
    base = {n: {"x": 0.0, "y": 0.0, "rot": 0.0, "escala_x": 1.0, "escala_y": 1.0, "opacidad": 1.0} for n in piezas}
    if anim:
        for pista in anim["pistas"]:
            v = valor(pista["valores"], t, anim.get("duracion", 1.0), anim.get("suave", False))
            prop = pista["propiedad"]
            if prop == "escala":
                base[pista["parte"]]["escala_x"] = base[pista["parte"]]["escala_y"] = v
            else:
                base[pista["parte"]][prop] = v
    return base


def transformar(punto, pieza, pose, piezas):
    """Aplica la transformación de la pieza y luego la de sus antepasadas (cada una alrededor de su pivote)."""
    x, y = punto
    actual = pieza
    while actual is not None:
        e = pose[actual.nombre]
        px, py = actual.pivote
        dx, dy = (x - px) * e["escala_x"], (y - py) * e["escala_y"]
        ang = math.radians(e["rot"])
        x = px + dx * math.cos(ang) - dy * math.sin(ang) + e["x"]
        y = py + dx * math.sin(ang) + dy * math.cos(ang) + e["y"]
        actual = piezas.get(actual.padre) if actual.padre else None
    return x, y


def opacidad(pieza, pose, piezas):
    a, actual = 1.0, pieza
    while actual is not None:
        a *= pose[actual.nombre]["opacidad"]
        actual = piezas.get(actual.padre) if actual.padre else None
    return a


def dibujar(piezas, orden, pose, tam):
    w, h = tam
    img = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
    for nombre in orden:
        pz = piezas[nombre]
        alfa = opacidad(pz, pose, piezas)
        if alfa <= 0:
            continue
        capa = Image.new("RGBA", img.size, (0, 0, 0, 0))
        d = ImageDraw.Draw(capa)
        pts = [(x * SS, y * SS) for x, y in (transformar(q, pz, pose, piezas) for q in pz.puntos)]
        d.polygon(pts, fill=rgba(pz.p.get("color", "#ffffff"), alfa))
        if pz.p.get("borde"):
            d.line(pts + [pts[0]], fill=rgba(pz.p["borde"], alfa), width=max(1, round(pz.p.get("grosor", 2) * SS)), joint="curve")
        img.alpha_composite(capa)
    return img.resize((w, h), Image.LANCZOS)


# ── Escena de Godot ──

def ruta_nodo(pz, piezas):
    partes = []
    actual = pz
    while actual is not None:
        partes.append(nombre_nodo(actual.nombre))
        actual = piezas.get(actual.padre) if actual.padre else None
    return "/".join(reversed(partes))


def nombre_nodo(n):
    return "".join(c if c.isalnum() or c == "_" else "_" for c in n)


def f(x):
    return f"{x:.4f}".rstrip("0").rstrip(".") if isinstance(x, float) else str(x)


def escena(piezas, orden, anims, fps):
    lineas, subs = [], []
    for i, a in enumerate(anims):
        dur = a.get("duracion", 1.0)
        pistas = []
        for pista in a["pistas"]:
            pz = piezas[pista["parte"]]
            vals = pista["valores"]
            tiempos = [dur * k / max(1, len(vals) - 1) for k in range(len(vals))] if len(vals) > 1 else [0.0]
            prop = pista["propiedad"]
            if prop in ("x", "y"):
                base = (0.0, 0.0)  # la posición en la escena es el pivote relativo a la madre
                madre = piezas.get(pz.padre) if pz.padre else None
                bx = pz.pivote[0] - (madre.pivote[0] if madre else 0)
                by = pz.pivote[1] - (madre.pivote[1] if madre else 0)
                base = (bx, by)
                otros = {"x": base[0], "y": base[1]}
                # Godot anima «position» entera: combina con la otra coordenada si también se anima
                hermana = next((q for q in a["pistas"] if q["parte"] == pista["parte"] and q["propiedad"] == ("y" if prop == "x" else "x")), None)
                if hermana and prop == "y":
                    continue  # ya va junto con la x
                valores = []
                for k, tt in enumerate(tiempos):
                    vx = valor(hermana["valores"], tt, dur, a.get("suave", False)) if hermana and prop == "x" else 0.0
                    if prop == "x":
                        valores.append(f"Vector2({f(float(base[0] + vals[k]))}, {f(float(base[1] + vx))})")
                    else:
                        valores.append(f"Vector2({f(float(base[0]))}, {f(float(base[1] + vals[k]))})")
                ruta, campo = ruta_nodo(pz, piezas), "position"
            elif prop == "rot":
                valores = [f(math.radians(v)) for v in vals]
                ruta, campo = ruta_nodo(pz, piezas), "rotation"
            elif prop in ("escala", "escala_x", "escala_y"):
                otra = {"escala_x": "escala_y", "escala_y": "escala_x"}.get(prop)
                hermana = next((q for q in a["pistas"] if q["parte"] == pista["parte"] and q["propiedad"] == otra), None) if otra else None
                if hermana and prop == "escala_y":
                    continue
                valores = []
                for k, tt in enumerate(tiempos):
                    v = float(vals[k])
                    o = valor(hermana["valores"], tt, dur, a.get("suave", False)) if hermana else (v if prop == "escala" else 1.0)
                    sx, sy = (v, o) if prop in ("escala", "escala_x") else (o, v)
                    valores.append(f"Vector2({f(float(sx))}, {f(float(sy))})")
                ruta, campo = ruta_nodo(pz, piezas), "scale"
            elif prop == "opacidad":
                valores = [f"Color(1, 1, 1, {f(float(v))})" for v in vals]
                ruta, campo = ruta_nodo(pz, piezas), "modulate"
            else:
                sys.exit(f"propiedad desconocida: {prop}")
            n = len(pistas)
            trans = "-2" if a.get("suave") else "1"
            pistas.append(
                f'tracks/{n}/type = "value"\ntracks/{n}/imported = false\ntracks/{n}/enabled = true\n'
                f'tracks/{n}/path = NodePath("{ruta}:{campo}")\ntracks/{n}/interp = 1\ntracks/{n}/loop_wrap = true\n'
                f'tracks/{n}/keys = {{\n"times": PackedFloat32Array({", ".join(f(float(t)) for t in tiempos)}),\n'
                f'"transitions": PackedFloat32Array({", ".join([trans] * len(tiempos))}),\n"update": 0,\n'
                f'"values": [{", ".join(valores)}]\n}}')
        subs.append(f'[sub_resource type="Animation" id="Animation_{i}"]\nresource_name = "{a["nombre"]}"\n'
                    f'length = {f(float(dur))}\nloop_mode = {1 if a.get("bucle", True) else 0}\nstep = {f(1 / fps)}\n' + "\n".join(pistas) + "\n")
    datos = ",\n".join(f'&"{a["nombre"]}": SubResource("Animation_{i}")' for i, a in enumerate(anims))
    if anims:
        subs.append(f'[sub_resource type="AnimationLibrary" id="AnimationLibrary_1"]\n_data = {{\n{datos}\n}}\n')
    lineas.append('[gd_scene format=3]\n')
    lineas += subs
    lineas.append('[node name="Animacion" type="Node2D"]\n')
    for nombre in orden:
        pz = piezas[nombre]
        madre = piezas.get(pz.padre) if pz.padre else None
        padre_ruta = "." if madre is None else ruta_nodo(madre, piezas)
        px = pz.pivote[0] - (madre.pivote[0] if madre else 0)
        py = pz.pivote[1] - (madre.pivote[1] if madre else 0)
        pts = ", ".join(f"{f(float(x - pz.pivote[0]))}, {f(float(y - pz.pivote[1]))}" for x, y in pz.puntos)
        r, g, b, al = rgba(pz.p.get("color", "#ffffff"))
        lineas.append(f'[node name="{nombre_nodo(nombre)}" type="Polygon2D" parent="{padre_ruta}"]\n'
                      f"position = Vector2({f(float(px))}, {f(float(py))})\n"
                      f"color = Color({f(r / 255)}, {f(g / 255)}, {f(b / 255)}, {f(al / 255)})\n"
                      f"polygon = PackedVector2Array({pts})\n")
        if pz.p.get("borde"):
            r, g, b, al = rgba(pz.p["borde"])
            lineas.append(f'[node name="Borde" type="Line2D" parent="{ruta_nodo(pz, piezas)}"]\n'
                          f"points = PackedVector2Array({pts})\nclosed = true\n"
                          f"width = {f(float(pz.p.get('grosor', 2)))}\n"
                          f"default_color = Color({f(r / 255)}, {f(g / 255)}, {f(b / 255)}, {f(al / 255)})\n"
                          "joint_mode = 2\n")
    if anims:
        lineas.append('[node name="AnimationPlayer" type="AnimationPlayer" parent="."]\n'
                      'libraries = {\n&"": SubResource("AnimationLibrary_1")\n}\n'
                      f'autoplay = &"{anims[0]["nombre"]}"\n')
    return "\n".join(lineas)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("entrada")
    ap.add_argument("salida", help="ruta sin extensión: crea <salida>.tscn, <salida>.png y <salida>_vista.png")
    ap.add_argument("--godot", help="ruta res:// del PNG: escribe también <salida>_frames.tres")
    a = ap.parse_args()
    spec = json.loads(Path(a.entrada).read_text(encoding="utf-8"))
    tam, fps = spec.get("tam", [128, 128]), spec.get("fps", 12)
    piezas = {p["nombre"]: Pieza(p) for p in spec["partes"]}
    orden = [p["nombre"] for p in spec["partes"]]
    for pz in piezas.values():
        if pz.padre and pz.padre not in piezas:
            sys.exit(f"«{pz.nombre}» tiene un padre que no existe: {pz.padre}")
    anims = spec.get("animaciones", [])
    salida = Path(a.salida)
    salida.parent.mkdir(parents=True, exist_ok=True)
    salida.with_suffix(".tscn").write_text(escena(piezas, orden, anims, fps), encoding="utf-8")
    cuadros, grupos = [], []
    for an in anims or [None]:
        n = max(1, round((an.get("duracion", 1.0) if an else 0) * fps)) if an else 1
        grupo = {"nombre": an["nombre"] if an else "defecto", "fotogramas": []}
        for k in range(n):
            cuadros.append(dibujar(piezas, orden, estado(piezas, an, k / fps), tam))
            grupo["fotogramas"].append(k)
        grupos.append(grupo)
    tira = Image.new("RGBA", (tam[0] * len(cuadros), tam[1]), (0, 0, 0, 0))
    for i, c in enumerate(cuadros):
        tira.paste(c, (i * tam[0], 0))
    tira.save(salida.with_suffix(".png"))
    vista = Image.new("RGBA", tira.size, (40, 40, 52, 255))
    vista.alpha_composite(tira)
    escala = max(1, min(4, 1600 // max(1, tira.width)))
    vista.resize((tira.width * escala, tira.height * escala), Image.LANCZOS).save(salida.with_name(salida.name + "_vista.png"))
    if a.godot:
        salida.with_name(salida.name + "_frames.tres").write_text(tres(a.godot, grupos, tam[0], tam[1], fps), encoding="utf-8")
    print(f"{salida}.tscn + .png: {len(piezas)} piezas, {len(anims)} animaciones, {len(cuadros)} fotogramas")


if __name__ == "__main__":
    main()
