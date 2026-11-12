# Kit del estudio

Herramientas listas para usar que el estudio pone en cada repositorio. Hacen en un comando lo que costaría
cientos de líneas: úsalas antes de escribir algo propio. No las edites (el estudio las sobrescribe); si
necesitas algo distinto, copia la que se parezca a `tools/` con otro nombre.

| Qué | Comando |
|---|---|
| Sprites y animaciones pixel art desde texto (PNG + tira + SpriteFrames `.tres` + vista previa) | `python3 tools/kit/pixelart.py sprites/heroe.txt assets/sprites/heroe.png --godot res://assets/sprites/heroe.png` |
| Animación 2D vectorial por piezas (escena `.tscn` con Polygon2D + AnimationPlayer, más tira PNG) | `python3 tools/kit/vector2d.py anim/slime.json assets/anim/slime --godot res://assets/anim/slime.png` |
| Texturas que se repiten sin costuras (hierba, piedra, tierra, arena, agua, madera, nieve, lava, ladrillo, ruido) | `python3 tools/kit/textura.py hierba assets/texturas/hierba.png --tam 32 --semilla 3` |
| Efectos de sonido retro (salto, moneda, golpe, explosion, disparo, powerup, dano, click, paso, muerte, laser) | `python3 tools/kit/sfx.py salto assets/audio/salto.ogg --semilla 2` |
| Música chiptune desde un texto tipo tracker | `python3 tools/kit/musica.py musica/tema.txt assets/audio/tema.ogg` |
| Modelos 3D low-poly con animaciones (`.glb` + vista previa) desde un JSON | `blender -b -P tools/kit/modelo3d.py -- modelos/robot.json assets/modelos/robot.glb` |
| Ver el juego: arranca una escena y saca capturas | `bash tools/kit/captura.sh res://scenes/main.tscn capturas/main.png 2 3` |

Cada script explica su formato con `--help` (o al principio del archivo). Los que crean imágenes dejan también
una `_vista.png` ampliada: mírala con Read y corrige lo que no se vea bien antes de entregar.
