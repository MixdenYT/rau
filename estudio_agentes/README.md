# Estudio de agentes (en Ara)

Un estudio donde un equipo de agentes de IA desarrolla tus ideas. Los ves trabajar como muñequitos en una sala, tocas a uno para ver en qué está, eliges entre sus propuestas y escribes qué cambiar cuando algo no te gusta. Funciona en el móvil (se instala como app desde Chrome en Android).

El servidor y el trabajador están escritos en **Ara**. La página del navegador es HTML, CSS y JavaScript: Ara compila a WebAssembly, pero desde WebAssembly no puede tocar la página (no hay acceso al DOM), así que la interfaz va en JS y todo lo demás en Ara.

## Qué hace

- **Varios proyectos**: cada uno con su equipo, sus tareas, su pizarra y su registro (📁 arriba). Trabaja el que tengas abierto; los demás esperan guardados tal cual, y si un agente termina algo de otro proyecto se le guarda en su «buzón» para cuando vuelvas.
- **Quién hace el trabajo** (Proyecto → Ajustes de IA): **Cowork** (por defecto: Claude lo hace desde Cowork con tu plan, sin créditos de API), la **API** de Anthropic con una clave (solo y al momento) o **demo**.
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
servidor.ara        servidor HTTP (tcp_esperar), estado, agentes, tareas, preguntas y guardado
trabajador.ara      hace las llamadas a la API de Claude (http_pedir)
estudio/textos.ara  utilidades de texto (escapar JSON, leer formularios...)
estudio/modelo.ara  estructuras: Agente, Tarea, Trabajador...
estudio/ia.ara      instrucciones para la IA y cómo se entienden sus respuestas
publico/            la web (index.html, app.js, pizarra.html, pizarra.js, estilos.css, iconos y manifiesto)
arrancar.sh         lanza los trabajadores y el servidor
Dockerfile          para Railway o cualquier plataforma con contenedores
```

- **Varios agentes a la vez sin hilos.** Una llamada a la IA tarda de segundos a minutos y Ara atiende las conexiones en un solo hilo. Por eso el servidor no llama él mismo: deja el pedido en un archivo (`cola-wN-pedido.txt`) y uno de los procesos `trabajador` lo hace y deja la respuesta (`cola-wN-respuesta.txt`). Con `TRABAJADORES=4`, cuatro agentes trabajan a la vez y la web sigue respondiendo al instante.
- **Todo el texto se guarda escapado como en JSON** (`\n`, `\"`, `\uXXXX`). Así el archivo de guardado tiene una línea por dato, la API lo recibe tal cual y el navegador lo descodifica. Ara no necesita descodificar `á` y compañía.
- **La IA responde con etiquetas** (`@@TIPO`, `@@PREGUNTA`, `@@OPCION`, `@@CONTENIDO`...) en vez de JSON, que es mucho más fácil de leer en Ara con `dividir`.
- **El estado** se guarda en `DATA_DIR/estado.txt` (ajustes y lista de proyectos) y cada proyecto en `DATA_DIR/proyecto-<id>.txt`, siempre con una copia `.respaldo.txt` por si el programa se corta a mitad de escribir.
- **Modo Cowork**: en vez de llamar a la API, el servidor deja cada pedido (las mismas instrucciones) en una cola: `GET /api/cowork` la lista y `POST /api/entregar` (campos `id` y `texto`) entrega la respuesta, que se trata igual que una de la API.

## Ejecutarlo en tu PC

Desde esta carpeta, con Ara compilado (`cargo build --release` en la raíz):

```bash
mkdir datos
NUMERO=0 ../target/release/ara trabajador.ara &    # uno o más trabajadores (NUMERO = 0, 1, 2...)
TRABAJADORES=1 ../target/release/ara servidor.ara  # http://localhost:8080
```

O con los ejecutables compilados: `ara compilar servidor.ara -o servidor`, `ara compilar trabajador.ara -o trabajador` y `sh arrancar.sh`.

## Variables de entorno

| Variable | Para qué |
|---|---|
| `ESTUDIO_CLAVE` o `STUDIO_PASSWORD` | Contraseña para entrar. **Ponla siempre** si el estudio está en internet |
| `PROVEEDOR_IA` | Quién hace el trabajo por defecto: `cowork`, `api` o `demo` (`cowork`; se cambia desde la web) |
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
- Los textos muy largos se recortan por palabras antes de mandarlos a la IA (Ara no tiene aún una función para cortar textos por posición).
