# Roadmap de Ara

Plan para llegar a la versión 1.0. Cada fase termina con un hito comprobable.

## ✅ Fase 0 — Diseño

- [x] Palabras clave en español y sintaxis por sangría, como Python
- [x] Tipos estáticos con inferencia de variables locales; anotaciones en parámetros
- [x] Gestión de memoria: valores simples sin cajas y textos con conteo de referencias. Revisar en la fase 4
- [x] Programas de ejemplo como especificación viva (`ejemplos/`)

## ✅ Fase 1 — Núcleo

- [x] Lexer con sangría significativa (pila de niveles, como CPython) y soporte de tildes y `ñ`
- [x] Parser de descenso recursivo con mensajes de error en español
- [x] Informes de error con contexto visual (ariadne)
- [x] Hito: `imprimir("¡Hola, mundo!")`

## ✅ Fase 2 — Lenguaje básico

- [x] Tipos `entero`, `decimal`, `texto`, `booleano`
- [x] Funciones con recursión, que pueden llamarse antes de definirse
- [x] `si` / `sino si` / `sino`, `mientras`, `para … en rango(…)`, `romper`, `continuar`, `pasar`
- [x] Operadores con la semántica de Python (`/` da decimal, `//` redondea hacia abajo)
- [x] Comprobación de que todas las rutas de una función devuelven valor
- [x] HIR tipada con operaciones especializadas
- [x] Closures tipadas para todo lo que no es numérico
- [x] Hito: Fibonacci y FizzBuzz funcionando

## ✅ Fase 3 — Compilación nativa

- [x] Comparación de 7 motores de ejecución; gana el JIT con Cranelift
- [x] JIT del programa completo, con comprobación de desbordamiento, división entre cero y recursión
- [x] Textos con conteo de referencias en el código nativo, concatenación en el sitio y pruebas sin fugas
- [x] Hito: benchmark publicado contra Python (de 4× a 29× más rápido) y contra C
- [x] `ara compilar archivo.ara` genera un ejecutable independiente (copia de `ara` con el programa incrustado; sigue usando el JIT al arrancar, alrededor de 1 ms en programas pequeños; ver [`docs/AOT.md`](docs/AOT.md))
- [x] Ubicación (línea y columna) en los errores de ejecución, con el código subrayado como en los de compilación

## ✅ Fase 4 — Lenguaje real

Hecha, incluidos los detalles que quedaban (ver «Pendiente de la fase 4», ya cerrada, más abajo).

- [x] Listas tipadas: `lista[entero]`, indexado y `para x en lista` (comparación con `==` y concatenación con `+`; `+=` amplía en el sitio)
- [x] `estructura` con campos y métodos (anidadas, `lista[Estructura]`, `==` campo a campo y constructor propio `crear`)
- [x] Enumeraciones y `segun` (variantes simples y `segun` sobre enumeraciones, enteros, textos y booleanos; listas de enumeraciones y variantes con datos, con `segun` que las desarma)
- [x] Interpolación de texto: `"Hola {nombre}"`
- [x] Módulos e `importar` (`importar carpeta.archivo`; los nombres se pueden usar sin prefijo o como `modulo.nombre`)
- [x] Biblioteca estándar: consola (`leer`), matemáticas, textos (`mayusculas`, `dividir`, `reemplazar`...), archivos (`leer_archivo`, `escribir_archivo`...) y utilidades de listas (`ordenar`, `contiene`, `sacar`...)
- [x] Listas de listas (`lista[lista[entero]]`)
- [x] Diccionarios (`diccionario[texto, entero]`, `{}`, `claves`, `valores`, `tiene`, `quitar`)
- [x] Aleatorios (`aleatorio`, `aleatorio_entre`, `semilla`) y tiempo (`ahora`, `esperar`)
- [x] Red mínima (`tcp_*`, `entorno`) y una web servida por un programa en Ara (`sitio_mixden/`)
- [x] Cliente HTTP(S) (`http_obtener`, con TLS por rustls; el TLS real no se ha probado de extremo a extremo), archivos binarios (`tcp_enviar_archivo`), fechas con calendario (`crear_fecha`, `formatear_fecha`, en UTC)
- [x] Compresión gzip al enviar archivos (`tcp_enviar_archivo_gzip`)
- [x] Cliente HTTP con `POST`, `PUT`, `PATCH`, `DELETE` y cabeceras (`http_pedir`)
- [x] Fechas con desfase horario fijo (`formatear_fecha_en`, `%z`)
- [x] Varias conexiones a la vez en los servidores sin hilos (`tcp_esperar`: acepta, lee y envía sin bloquearse, con una cola de envío de hasta 4 MiB por conexión y cierre diferido; un cliente lento no frena a los demás). Los hilos se descartaron porque el recuento de referencias no es atómico y las tablas de la red son `thread_local`
- [x] Constantes globales (`const`)
- [x] Variables globales que cambian de valor (`global`; solo en el JIT, el motor de referencia no las soporta)

## ✅ Fase 5 — Velocidad máxima

- [x] Estudio del backend LLVM ([`docs/LLVM.md`](docs/LLVM.md)): no compensa por ahora; de él salió la división rápida de 32 bits en el JIT (`primos` ×3,7)
- [x] `agregar` en línea cuando la lista tiene sitio y `//`/`%` sin comprobaciones con divisor constante (`criba` de 107 a 86 ms, al nivel de C); `pi` y `fib` estudiados (ver `docs/LLVM.md`)
- [x] Análisis de rangos estudiado y descartado: quitar **todas** las comprobaciones de desbordamiento e índice gana menos del 2 % salvo en `pi` (11 %, y ahí un análisis correcto no podría quitarlas); ver `docs/LLVM.md`
- [x] Optimizaciones propias sobre la HIR: plegado de constantes y eliminación de código muerto (`ara_semantica/src/optimizar.rs`; no pliega lo que puede fallar)
- [x] *Inlining* de funciones pequeñas (un único `devolver` de una expresión corta, sin llamadas, y argumentos que sean variables o literales; `bench/inline.ara` va 1,7× más rápido)
- [x] Compilación incremental con `salsa`: **descartada por ahora**. Comprobar un programa tarda entre 0,04 y 0,15 ms (`ara --tiempo`, programas de `bench/`; generar el código máquina, que `salsa` no evitaría, entre 0,4 y 1,2 ms), así que no hay nada que ahorrar; `salsa` añadiría una dependencia y mucha complejidad. Se retomará si los programas llegan a miles de líneas o si el servidor de lenguaje (que ya re-analiza todo en cada edición, sin que se note) lo necesita

## ✅ Fase 6 — Ecosistema

Hecha; sin probar en real: el cliente de VS Code, la publicación de la web en GitHub Pages y la de la gramática tree-sitter.

- [x] Servidor de lenguaje mínimo (`ara lsp`, crate `ara_lsp` sobre `lsp-server`): errores en vivo y formato del documento
- [x] Servidor de lenguaje: autocompletado y cliente en la extensión de VS Code (el cliente no se ha probado en un VS Code real)
- [x] Servidor de lenguaje: «ir a la definición» (solo dentro del documento abierto)
- [x] Extensión de VS Code con resaltado de sintaxis (gramática TextMate en `editores/vscode`)
- [x] Gramática de tree-sitter (`editores/tree-sitter-ara`: escáner de sangría, resaltado y pruebas; falta publicarla)
- [x] Formateador `ara formato` (sangría, espacios, comas, comentarios y líneas en blanco; no reescribe operadores)
- [x] Gestor de paquetes mínimo: `ara.toml` con dependencias por ruta o git y `ara instalar` (crate `ara_paquetes`; sin registro central ni versiones)
- [x] Web y documentación: sitio estático generado desde los documentos (`web/construir.py`, tema claro/oscuro, enlaces comprobados) y flujo de GitHub Pages (`.github/workflows/web.yml`; sin ejecutar de verdad ni activar Pages)

## ✅ Pendiente de la fase 4

- [x] Concatenar listas (`a + b` crea una lista nueva; `a += b` amplía `a` en el sitio, como `extend` en Python)
- [x] Comparar estructuras con `==` y `!=` (campo a campo y a fondo, como las `dataclass`; también listas de estructuras)
- [x] Constructores propios en las estructuras (método `crear`, como `__init__`)
- [x] Listas de enumeraciones (`lista[Color]`, también como valores de diccionario y campos)
- [x] Enumeraciones con datos (`circulo(radio: decimal)`, `caso Forma.circulo(r):`, `==`, listas, campos y diccionarios)
- [x] Ejecutable nativo puro (AOT) con `cranelift-object`: **estudiado y descartado por ahora** ([`docs/AOT.md`](docs/AOT.md)). Ahorraría alrededor de 1 ms al arrancar un programa pequeño, a cambio de exigir un enlazador en el ordenador de cada usuario; si llegan programas de miles de líneas, antes se probará compilar cada función la primera vez que se llama. `ara --tiempo` separa ahora comprobar, generar código y ejecutar

## ✅ Fase 5b — Más velocidad para juegos

Medido con juegos de Falcon Engine (`docs/JUEGOS.md`, sección 6) y con `bench/bandada.ara` (nuevo: una estructura con listas, como en un juego).

- [x] Leer un campo sin contar referencias cuando nada puede cambiarlo mientras se usa (`Expr::sin_efectos`, en el JIT y en WebAssembly): la bandada va 4,3 veces más rápido con el JIT y 4,7 en WebAssembly
- [x] Cuentas de referencias en línea en el código generado (JIT y WebAssembly); solo se llama al runtime para liberar: `bench/objetos.ara` (nuevo: recorrer una lista de objetos con textos) va el doble de rápido
- [x] Runtime ligero para la web (`herramientas/runtime-web.sh`: 96 KB en vez de 226 KB, mismo resultado), módulos fusionados con el runtime en mixden.net
- [x] Enteros a texto sin pasar por `fmt` (`soporte::escribir_entero`)
- [x] Puente de Falcon: tablas por nombre, convertidores preparados y lo ya compilado reutilizado al volver a jugar (shooter con 300 drones de 0,56 a 0,25 ms por fotograma; volver a jugar sin cambios, de 50–80 ms a 2–6 ms)
- [x] Estudiado y descartado: mimalloc como reserva de memoria del ejecutable (`criba` un 18 % más rápida, pero cada programa tarda 1 ms más en arrancar y añade una dependencia en C)

## 🟡 Fase 7 — Lanzamiento 1.0

- [x] Borrador de la especificación ([`docs/ESPECIFICACION.md`](docs/ESPECIFICACION.md)): gramática, tipos, semántica y errores según la implementación
- [x] Borrador de especificación estable (§10: qué queda congelado para la 1.0, qué es experimental y la política de versiones) y prueba que comprueba que cada integrada y cada palabra reservada están documentadas
- [ ] Especificación 1.0 definitiva: cerrar los puntos de §10.4 y pasar de error a aviso las funciones propias con nombre de integrada (§10.3)
- [x] Flujo de release para binarios de Windows, macOS y Linux (`.github/workflows/release.yml`; se activa al subir una etiqueta `v*`)
- [ ] Vídeo de presentación del proceso

## ✅ Fase 8 — Juegos: Ara en Falcon Engine

Ara sustituye a Águila, el lenguaje de Falcon Engine, para que los juegos (también los exportados) estén programados del todo en Ara y vayan mucho más rápido. Falcon es una aplicación de Electron que dibuja con three.js, así que Ara llega a él compilado a WebAssembly.

- [x] **Parte 1 — Ara compila a WebAssembly** ([`docs/WASM.md`](docs/WASM.md)): `ara wasm`, crate `ara_wasm`, el runtime compartido con el JIT (`ara_runtime`, también compilado a `wasm32`) y el cargador `ara.mjs`. Cada programa de las pruebas se ejecuta con el JIT y con WebAssembly y debe dar la misma salida, el mismo error en la misma posición y ninguna fuga. En Node, `fib(25)` tarda 3 ms frente a 249 ms con el intérprete de Águila (unas 75 veces más rápido)
- [x] **Parte 2 — Ara para juegos** ([`docs/JUEGOS.md`](docs/JUEGOS.md)): declaraciones `externa` (tipos con subtipos, funciones y métodos con varias aridades, propiedades y eventos que da el anfitrión), clases `clase Jugador extiende Personaje2D:` con campos (tipo inferido), `exportar`, `cuando` (con filtro: `cuando se_pulsa("saltar"):`) y nombres sin prefijo, y `esperar` dentro de eventos sin parar el juego con JSPI. El módulo describe sus clases en la sección `ara.juego`; probado con un motor de juguete en Node
- [x] **Parte 3 — Conectado a Falcon** ([`docs/JUEGOS.md`](docs/JUEGOS.md#4-ara-dentro-de-falcon-engine)): el compilador entero compilado a WebAssembly (`ara_web`, 1,6 MB) va dentro del editor; `motor.ara` declara toda la API de Falcon (24 tipos de nodo, sus propiedades y métodos, las funciones del motor y los 10 eventos) y una prueba comprueba que no falte nada. El mundo del juego ejecuta los `.ara` junto a los de Águila y los Blueprints (errores con archivo y línea, recarga en caliente que conserva los campos, `nodo.llamar` y las señales llaman a funciones de Ara). El editor abre los `.ara` con resaltado, autocompletado, errores en vivo del proyecto entero y «Ordenar código»; los scripts nuevos son de Ara. Al exportar, los scripts se compilan una vez (si alguno tiene errores, la exportación se para) y el juego no lleva el compilador
- [x] **Parte 4 — Todo en Ara** ([`docs/JUEGOS.md`](docs/JUEGOS.md#4-ara-dentro-de-falcon-engine)): cada Blueprint se compila a una clase de Ara con tipos (conversiones automáticas y errores en el bloque), y las plantillas (plataformas, top-down, puzle, mazmorra, luz, shooters), la Academia (67 laboratorios), el CQB y el curso del editor están escritos en Ara. Las pruebas de Falcon juegan con ellos de verdad: el combate y la IA del CQB y del shooter, las puertas y el puzle de cajas hasta ganar. Además: `pasar` en una clase vacía, campos y funciones de otro nodo por su nombre, y la misma regla de métodos para Águila y Ara
- [x] **Parte 5 — Conversor y velocidad real** ([`docs/JUEGOS.md`](docs/JUEGOS.md#5-de-águila-a-ara)): al abrir un proyecto con scripts de Águila, Falcon explica la conversión y, si se acepta, guarda una copia, convierte cada `.agl` en un `.ara` con tipos y cambia las escenas; lo que no sabe convertir se queda en Águila con el motivo en `CONVERSION_ARA.md`. Los 17 scripts de Águila de Falcon 1.2 se convierten y compilan, y el shooter convertido juega exactamente igual que el original. Medido con juegos de verdad: con scripts que sobre todo llaman al motor (el shooter), Ara va 1,2–1,4 veces más rápido; con lógica propia (una bandada), entre 36 y 54 veces

