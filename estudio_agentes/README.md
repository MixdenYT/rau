# Estudio de agentes (en Rau)

Un estudio donde un equipo de agentes de IA desarrolla tus ideas. Los ves trabajar como muñequitos en una sala, tocas a uno para ver en qué está, eliges entre sus propuestas y escribes qué cambiar cuando algo no te gusta. Funciona en el móvil (se instala como app desde Chrome en Android).

El servidor y el trabajador están escritos en **Rau**. La página del navegador es HTML, CSS y JavaScript: Rau compila a WebAssembly, pero desde WebAssembly no puede tocar la página (no hay acceso al DOM), así que la interfaz va en JS y todo lo demás en Rau.

## Qué hace

- **Varios proyectos**: cada uno con su equipo, sus tareas, su pizarra y su registro (📁 arriba). Trabaja el que tengas abierto; los demás esperan guardados tal cual, y si un agente termina algo de otro proyecto se le guarda en su «buzón» para cuando vuelvas.
- **Quién hace el trabajo** (Proyecto → Ajustes de IA): **Claude Code en el servidor** (el estudio ejecuta `claude -p` con tu suscripción Pro/Max: trabaja solo, día y noche, sin la app de Claude ni créditos de API), **Cowork** (lo hace Claude desde la app), la **API** de Anthropic con una clave, o **demo**.
- **IA propia del servidor**: un modelo pequeño (Ollama, `qwen3:4b` por defecto) corre dentro del propio servidor, en CPU. Elige «IA propia» como cerebro de un agente y ese agente trabaja gratis y sin depender de nadie (más lento y menos listo que Claude), sea cual sea el modo del estudio.
- **GitHub de verdad**: con un token de GitHub, cada proyecto tiene su **repositorio privado** y cada tarea es una **rama y una Pull Request** con archivos reales. **GitHub Actions** ejecuta `.estudio/capturar.sh` (compilar, ejecutar y sacar capturas) y comenta las capturas en la PR; el **QA revisa** código, registro y capturas; si aprueba se **fusiona sola**, y si no, el agente corrige en la misma PR (hasta 3 rondas). Los agentes ven la lista de archivos del repo y lo que entregaron los demás.
- **Antes de empezar eliges el equipo**: de 1 a 8 agentes (más el director), con nombre, tipo de trabajo, color y figura. Hay plantillas (Estándar, Juego indie, Web/App, Vídeo YouTube, Solo 1) y un tipo «Personalizado» donde escribes tú qué hace. El equipo se puede cambiar a mitad de proyecto; las tareas de un agente que quitas pasan a otro.
- **El director** divide la idea en fases y tareas y las reparte según lo que sabe hacer cada uno.
- **La pizarra**: el roadmap del proyecto. El director dibuja las fases al planificar y la repasa sola cada 3 tareas terminadas (o cuando se lo pides, con un comentario si quieres). El avance de cada fase se calcula en directo con sus tareas. Se ve en la pestaña «Pizarra», en grande en `/pizarra` (se actualiza sola) y se puede descargar como `.html`.
- **Qué IA usa cada uno**: un modelo y un esfuerzo generales (por defecto **Sonnet 5.5 · esfuerzo medio**) y, si quieres que un agente sea más listo que otro, uno propio para cada agente (Haiku 5.5, Sonnet 5.5, Opus 5.5, Fable 5.1 o el que escribas; esfuerzo bajo, medio, alto, muy alto o máximo).
- **Si se acaban los tokens se retoma**: si la respuesta se corta por falta de espacio, se guarda lo escrito y el agente sigue justo donde lo dejó (hasta 3 veces, con más espacio cada vez). Si la cuenta se queda sin saldo, el estudio se pausa solo sin perder nada y aparece «▶ Retomar»; si la API pide calma (límite por minuto, saturada), reintenta sola al rato.
- **Preguntas**: cuando una decisión te toca a ti, el agente te da opciones (y una recomendada); puedes elegir una o escribir tu respuesta.
- **Manual / Auto**: en manual, el agente que pregunta espera; en auto, esa parte queda aparte con lo que ya adelantó y el agente sigue con otra cosa.
- **Indicaciones para todo el equipo** (pestaña Proyecto): un enlace, una regla o un dato que todos los agentes tienen en cuenta en sus próximas tareas, sin rehacer nada.
- **Nadie se queda colgado**: un vigilante devuelve a la cola cualquier tarea «en curso» que nadie esté haciendo y libera a los agentes atascados. Replanificar conserva las tareas hechas y en marcha.
- **¿Algo se ve mal?**: comenta cualquier tarea y pulsa «Rehacer con cambios». También puedes editar, borrar y crear tareas.
- **Ajustes de IA desde la web**: clave de API, modelo, límite de llamadas por proyecto y un botón para probar la conexión.
- **Entrega final** del director cuando todo está hecho, y descarga de todos los resultados en `.md`.
- Sin clave de API funciona en **modo demo** (los agentes simulan el trabajo).

## Cómo está hecho

```
servidor.rau        servidor HTTP (tcp_esperar), estado, agentes, tareas, preguntas y guardado
trabajador.rau      hace las llamadas a la API de Claude (http_pedir)
trabajador-claude.sh  hace el trabajo con Claude Code (`claude -p`) y tu suscripción
gitero.rau          hace las operaciones con GitHub (repos, ramas, Pull Requests, capturas, fusiones)
plantillas/         lo que se sube al crear cada repo (flujo de capturas, capturar.sh, README)
estudio/textos.rau  utilidades de texto (escapar JSON, leer formularios...)
estudio/modelo.rau  estructuras: Agente, Tarea, Trabajador...
estudio/ia.rau      instrucciones para la IA y cómo se entienden sus respuestas
publico/            la web (index.html, app.js, pizarra.html, pizarra.js, estilos.css, iconos y manifiesto)
arrancar.sh         lanza los trabajadores y el servidor
Dockerfile          para Railway o cualquier plataforma con contenedores
```

- **Varios agentes a la vez sin hilos.** Una llamada a la IA tarda de segundos a minutos y Rau atiende las conexiones en un solo hilo. Por eso el servidor no llama él mismo: deja el pedido en un archivo (`cola-wN-pedido.txt`) y uno de los procesos `trabajador` lo hace y deja la respuesta (`cola-wN-respuesta.txt`). Con `TRABAJADORES=4`, cuatro agentes trabajan a la vez y la web sigue respondiendo al instante.
- **Todo el texto se guarda escapado como en JSON** (`\n`, `\"`, `\uXXXX`). Así el archivo de guardado tiene una línea por dato, la API lo recibe tal cual y el navegador lo descodifica. Rau no necesita descodificar `á` y compañía.
- **La IA responde con etiquetas** (`@@TIPO`, `@@PREGUNTA`, `@@OPCION`, `@@CONTENIDO`...) en vez de JSON, que es mucho más fácil de leer en Rau con `dividir`.
- **El estado** se guarda en `DATA_DIR/estado.txt` (ajustes y lista de proyectos) y cada proyecto en `DATA_DIR/proyecto-<id>.txt`, siempre con una copia `.respaldo.txt` por si el programa se corta a mitad de escribir.
- **Modo Cowork**: en vez de llamar a la API, el servidor deja cada pedido (las mismas instrucciones) en una cola: `GET /api/cowork` la lista y `POST /api/entregar` (campos `id` y `texto`) entrega la respuesta, que se trata igual que una de la API.

## Ejecutarlo en tu PC

Desde esta carpeta, con Rau construido (`sh herramientas/construir.sh` en la raíz):

```bash
mkdir datos
NUMERO=0 ../target/rau-propio/rau trabajador.rau &    # uno o más trabajadores (NUMERO = 0, 1, 2...)
TRABAJADORES=1 ../target/rau-propio/rau servidor.rau  # http://localhost:8080
```

O con los ejecutables compilados: `rau compilar servidor.rau -o servidor`, `rau compilar trabajador.rau -o trabajador` y `sh arrancar.sh`.

## IA propia del servidor

Al arrancar, el servidor lanza Ollama y descarga el modelo una vez al volumen (`/data/ollama`, unos 2,5 GB). Mientras se descarga, los agentes con «IA propia» esperan; si no se puede instalar, usan el modelo general. Ollama suelta el modelo de la memoria tras 10 minutos sin trabajo. Hace un trabajo a la vez. Variables: `MODELO_LOCAL` (otro modelo de Ollama), `IA_LOCAL=no` (apagarla), `CONTEXTO_LOCAL` (tokens de contexto, 16384).

## Herramientas de los agentes y kit del estudio

Con repositorio, cada agente (con Claude Code o con la IA propia) trabaja dentro de una copia de la rama de su tarea, como el usuario sin privilegios `agente` (no ve `/data` ni el token de GitHub). Según su profesión tiene Bash con Python + Pillow + numpy, Godot 4, Blender, ImageMagick y ffmpeg; lo que cambie en la copia (imágenes, audio y modelos incluidos) se sube a su Pull Request. Todos llevan siempre las habilidades de `estudio/habilidades.rau` (caveman, ponytail, pulido de juegos, arte de verdad).

`plantillas/kit/` va en cada repo como `tools/kit/`: `pixelart.py` (sprites desde texto), `vector2d.py` (animación vectorial por piezas → escena de Godot), `textura.py` (texturas sin costuras), `sfx.py` y `musica.py` (sonido chiptune), `modelo3d.py` (low-poly animado con Blender) y `captura.sh` (ver el juego). En la web, las imágenes y los sonidos de una tarea se ven y se oyen en «Ver archivos».

## Claude Code en el servidor

1. En tu PC, con Claude Code instalado: `claude setup-token` (abre el navegador, apruebas y te da un token `sk-ant-oat01-…` válido un año).
2. Pégalo en el estudio (Proyecto → Ajustes de IA → «Claude Code en el servidor») o ponlo en Railway como `CLAUDE_CODE_OAUTH_TOKEN`.
3. Listo: `trabajador-claude.sh` hace cada trabajo con `claude -p` (con búsqueda web para investigar). Cuenta para los límites de tu plan; si llegas al límite, el estudio espera y sigue solo.

Es para tu uso personal: no compartas el estudio con otras personas usando tu token.

## GitHub

1. Crea un token: GitHub → Settings → Developer settings → Personal access tokens. Lo más sencillo es uno *classic* con los permisos `repo` y `workflow` (uno *fine-grained* también vale: todos los repositorios, con Administration, Contents, Pull requests y Workflows en lectura y escritura).
2. Pégalo en el estudio (Proyecto → GitHub) o ponlo en Railway como `GITHUB_TOKEN`.
3. Cada proyecto nuevo crea `tu-usuario/estudio-<nombre>` (privado) con el flujo de capturas (`.github/workflows/estudio-capturas.yml`). Las Actions de repos privados gastan minutos de tu cuenta (los gratuitos suelen bastar).

`gitero.rau` hace todas las llamadas a GitHub (una a una) y `plantillas/` tiene lo que se sube al crear cada repo.

## Variables de entorno

| Variable | Para qué |
|---|---|
| `ESTUDIO_CLAVE` o `STUDIO_PASSWORD` | Contraseña para entrar. **Ponla siempre** si el estudio está en internet |
| `PROVEEDOR_IA` | Quién hace el trabajo por defecto: `claude`, `cowork`, `api` o `demo` (`claude` si hay token de Claude Code, si no `cowork`; se cambia desde la web) |
| `CLAUDE_CODE_OAUTH_TOKEN` | Token de `claude setup-token`: los agentes trabajan con Claude Code en el servidor (también se pone desde la web) |
| `GITHUB_TOKEN` | Token de GitHub: repos privados, Pull Requests y capturas (también se pone desde la web) |
| `ANTHROPIC_API_KEY` | Clave de la API de Claude (también se puede poner desde la web, en Proyecto → Ajustes de IA) |
| `MODELO_IA` | Modelo general (`claude-sonnet-5-5`; se cambia desde la web) |
| `ESFUERZO_IA` | Esfuerzo general: `low`, `medium`, `high`, `xhigh` o `max` (`medium`; se cambia desde la web) |
| `MAX_CALLS_PER_PROJECT` | Máximo de llamadas a la IA por proyecto (0 = sin límite; se cambia desde la web) |
| `TRABAJADORES` | Cuántos agentes pueden trabajar a la vez (4 por defecto, de 1 a 9) |
| `DATA_DIR` | Carpeta donde se guarda todo (`/data` en el contenedor) |
| `PORT` | Puerto (Railway lo pone solo) |

## Railway

1. Sube el repositorio a GitHub.
2. En el servicio: origen = el repositorio, variable `RAILWAY_DOCKERFILE_PATH=estudio_agentes/Dockerfile`, comprobación de salud en `/salud`.
3. Un volumen montado en `/data` para que no se pierdan los proyectos.
4. Variables `STUDIO_PASSWORD` (o `ESTUDIO_CLAVE`) y, si quieres, `ANTHROPIC_API_KEY`.

## Límites

- Una llamada a la IA puede tardar hasta 10 minutos; si no responde, la tarea vuelve a la cola y se reintenta sola.
- Los modelos 4.5 y anteriores no tienen el parámetro de esfuerzo: con ellos no se manda.
- El TLS de `http_pedir` (rustls) no se ha podido probar contra la API real en el entorno donde se escribió: usa «Probar conexión» en los ajustes después de desplegar.
- Los textos muy largos se recortan por palabras antes de mandarlos a la IA (Rau no tiene aún una función para cortar textos por posición).
