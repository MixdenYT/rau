"""Modelos 3D low-poly (y sus animaciones) a partir de un JSON, con Blender sin pantalla. Exporta un .glb que
Godot importa con sus animaciones, y una vista previa en PNG para mirarla con Read.

    blender -b -P tools/kit/modelo3d.py -- modelos/robot.json assets/modelos/robot.glb

JSON (medidas en metros, Z es arriba en Blender; Godot lo gira solo a Y arriba):

{
  "partes": [
    {"nombre": "cuerpo", "forma": "caja", "tam": [0.6, 0.4, 0.8], "pos": [0, 0, 1.0], "color": "#3b82f6"},
    {"nombre": "cabeza", "forma": "esfera", "tam": [0.45, 0.45, 0.45], "pos": [0, 0, 1.65], "color": "#fbbf24", "padre": "cuerpo"},
    {"nombre": "pierna_izq", "forma": "caja", "tam": [0.18, 0.18, 0.6], "pos": [-0.15, 0, 0.6], "pivote": "arriba", "color": "#1e293b", "padre": "cuerpo"}
  ],
  "animaciones": [
    {"nombre": "andar", "duracion": 0.8, "bucle": true, "pistas": [
      {"parte": "pierna_izq", "propiedad": "rot_x", "valores": [25, -25, 25]},
      {"parte": "cuerpo", "propiedad": "pos_z", "valores": [1.0, 1.05, 1.0, 1.05, 1.0]}
    ]}
  ]
}

Formas: caja, cilindro, esfera, cono, toro. Opcionales por parte: rot (grados XYZ), lados (para cilindro, cono
y esfera; low-poly por defecto), pivote "arriba"/"abajo" (el punto de giro queda en ese extremo: piernas, brazos),
rugosidad (0-1), metal (0-1), emision (true: brilla con su color), suave (true: sombreado suave).
Propiedades de pista: pos_x/y/z, rot_x/y/z (grados), esc (escala uniforme). Los valores se reparten a lo largo de
la duración.
"""
import json
import math
import sys
from pathlib import Path

import bpy
from mathutils import Vector

FPS = 30


def color(h):
    h = h.lstrip("#")
    srgb = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
    # Blender guarda los colores en lineal
    return [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in srgb] + [1.0]


def material(p):
    m = bpy.data.materials.new(p["nombre"])
    m.use_nodes = True
    bsdf = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    c = color(p.get("color", "#cccccc"))
    bsdf.inputs["Base Color"].default_value = c
    bsdf.inputs["Roughness"].default_value = p.get("rugosidad", 0.8)
    bsdf.inputs["Metallic"].default_value = p.get("metal", 0.0)
    if p.get("emision"):
        nombre = "Emission Color" if "Emission Color" in bsdf.inputs else "Emission"
        bsdf.inputs[nombre].default_value = c
        if "Emission Strength" in bsdf.inputs:
            bsdf.inputs["Emission Strength"].default_value = 2.0
    m.diffuse_color = c  # para la vista previa rápida
    return m


def crear(p):
    forma, lados = p.get("forma", "caja"), p.get("lados", 8)
    if forma == "caja":
        bpy.ops.mesh.primitive_cube_add(size=1)
    elif forma == "cilindro":
        bpy.ops.mesh.primitive_cylinder_add(vertices=lados, radius=0.5, depth=1)
    elif forma == "esfera":
        bpy.ops.mesh.primitive_uv_sphere_add(segments=max(6, lados), ring_count=max(4, lados // 2), radius=0.5)
    elif forma == "cono":
        bpy.ops.mesh.primitive_cone_add(vertices=lados, radius1=0.5, depth=1)
    elif forma == "toro":
        bpy.ops.mesh.primitive_torus_add(major_segments=max(8, lados * 2), minor_segments=6, major_radius=0.4, minor_radius=0.1)
    else:
        sys.exit(f"forma desconocida: {forma}")
    o = bpy.context.active_object
    o.name = p["nombre"]
    o.data.name = p["nombre"]
    o.scale = p.get("tam", [1, 1, 1])
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    alto = o.dimensions.z
    if p.get("pivote") in ("arriba", "abajo"):
        desp = -alto / 2 if p["pivote"] == "arriba" else alto / 2
        for v in o.data.vertices:
            v.co.z += desp
    o.location = p.get("pos", [0, 0, 0])
    o.rotation_euler = [math.radians(a) for a in p.get("rot", [0, 0, 0])]
    o.data.materials.append(material(p))
    for poly in o.data.polygons:
        poly.use_smooth = bool(p.get("suave"))
    return o


def animar(objetos, anims):
    for a in anims:
        fotogramas = max(2, round(a.get("duracion", 1.0) * FPS))
        for pista in a["pistas"]:
            o = objetos[pista["parte"]]
            prop = pista["propiedad"]
            valores = pista["valores"]
            if o.animation_data is None:
                o.animation_data_create()
            accion = bpy.data.actions.get(f"{a['nombre']}_{o.name}") or bpy.data.actions.new(f"{a['nombre']}_{o.name}")
            o.animation_data.action = accion
            for i, v in enumerate(valores):
                f = 1 + round(i * (fotogramas - 1) / max(1, len(valores) - 1))
                if prop.startswith("pos_"):
                    eje = "xyz".index(prop[-1])
                    o.location[eje] = v
                    o.keyframe_insert("location", index=eje, frame=f)
                elif prop.startswith("rot_"):
                    eje = "xyz".index(prop[-1])
                    o.rotation_euler[eje] = math.radians(v)
                    o.keyframe_insert("rotation_euler", index=eje, frame=f)
                elif prop == "esc":
                    o.scale = (v, v, v)
                    o.keyframe_insert("scale", frame=f)
            o.animation_data.action = None
        # Cada animación es una pista NLA con su nombre en todos los objetos que mueve: el exportador de glTF
        # las junta en una sola animación con ese nombre
        for o in objetos.values():
            accion = bpy.data.actions.get(f"{a['nombre']}_{o.name}")
            if accion is None:
                continue
            pista_nla = o.animation_data.nla_tracks.new()
            pista_nla.name = a["nombre"]
            pista_nla.strips.new(a["nombre"], 1, accion)


def vista_previa(objetos, ruta):
    pts = [o.matrix_world @ Vector(c) for o in objetos.values() for c in o.bound_box]
    minimo = Vector((min(p.x for p in pts), min(p.y for p in pts), min(p.z for p in pts)))
    maximo = Vector((max(p.x for p in pts), max(p.y for p in pts), max(p.z for p in pts)))
    centro, tam = (minimo + maximo) / 2, max((maximo - minimo).length, 0.5)
    cam = bpy.data.objects.new("camara", bpy.data.cameras.new("camara"))
    bpy.context.scene.collection.objects.link(cam)
    cam.location = centro + Vector((tam * 1.1, -tam * 1.4, tam * 0.8))
    cam.rotation_euler = (centro - cam.location).to_track_quat("-Z", "Y").to_euler()
    escena = bpy.context.scene
    escena.camera = cam
    escena.render.engine = "BLENDER_WORKBENCH"
    escena.display.shading.light = "STUDIO"
    escena.display.shading.color_type = "MATERIAL"
    escena.display.shading.show_shadows = True
    escena.render.resolution_x = escena.render.resolution_y = 512
    escena.render.film_transparent = False
    escena.render.filepath = str(ruta)
    bpy.ops.render.render(write_still=True)
    bpy.data.objects.remove(cam)


def main():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if len(argv) < 2:
        sys.exit("uso: blender -b -P tools/kit/modelo3d.py -- entrada.json salida.glb")
    spec = json.loads(Path(argv[0]).read_text(encoding="utf-8"))
    salida = Path(argv[1]).resolve()
    salida.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = FPS
    objetos = {}
    for p in spec["partes"]:
        objetos[p["nombre"]] = crear(p)
    for p in spec["partes"]:
        if p.get("padre"):
            hijo, padre = objetos[p["nombre"]], objetos[p["padre"]]
            mundo = hijo.matrix_world.copy()
            hijo.parent = padre
            hijo.matrix_world = mundo
    animar(objetos, spec.get("animaciones", []))
    try:  # una animación por nombre de pista NLA (Blender 3.6 o más nuevo)
        bpy.ops.export_scene.gltf(filepath=str(salida), export_format="GLB", export_animations=True,
                                  export_animation_mode="NLA_TRACKS")
    except TypeError:
        bpy.ops.export_scene.gltf(filepath=str(salida), export_format="GLB", export_animations=True)
    vista_previa(objetos, salida.with_name(salida.stem + "_vista.png"))
    print(f"{salida}: {len(objetos)} partes, {len(spec.get('animaciones', []))} animaciones")


main()
