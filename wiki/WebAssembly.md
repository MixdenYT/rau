# Rau en WebAssembly

`rau wasm programa.rau` compila un programa a WebAssembly. Así Rau puede ejecutarse en el navegador, en Node y dentro de [Falcon Engine](https://mixden.net/falcon-engine/) (una aplicación de Electron), que es para lo que se hizo (fase 8 del [roadmap](https://github.com/MixdenYT/rau/blob/main/ROADMAP.md)).

```bash
rau wasm ejemplos/estructuras.rau            # deja estructuras/programa.wasm, rau_runtime.wasm y rau.mjs
node estructuras/rau.mjs estructuras/programa.wasm
```

Desde JavaScript:

```js
import { ejecutar } from './rau.mjs';
const runtime = await (await fetch('rau_runtime.wasm')).arrayBuffer();
const programa = await (await fetch('programa.wasm')).arrayBuffer();
const r = await ejecutar(programa, { runtime, escribir: (texto) => consola.textContent += texto });
if (r.error) console.error(r.error.mensaje, 'en los bytes', r.error.inicio, r.error.fin, 'del código');
```

## Qué hace igual que el código máquina

Todo el lenguaje, con las mismas garantías que un ejecutable de `rau compilar`:

- **Comprobaciones:** desbordamiento de enteros, división entre cero, índices fuera de rango, variables sin valor, el límite de recursión y la conversión de decimal a entero.
- **Errores:** los mismos mensajes y la misma posición en el código.
- **Valores:** los mismos textos, listas, diccionarios, estructuras y enumeraciones (también con datos), y la misma forma de imprimirlos.
- **Memoria:** el mismo conteo de referencias y el mismo recolector de ciclos (que solo recorre los datos que pueden apuntarse en círculo), así que no hay fugas ni un recolector de basura general que pare el programa.

Las pruebas lo comprueban: `herramientas/probar-ejemplos.sh` ejecuta cada programa de `ejemplos/`, `bench/` y `bench/memoria/` en código máquina y, compilado a WebAssembly, con Node (los que no necesitan el sistema), y los dos tienen que escribir lo que hay guardado en `pruebas/esperado/`; `herramientas/probar-navegador.mjs` hace lo mismo dentro de Chromium y mira que no queden objetos vivos. Sin Node, esa parte se salta.

## Probarlo en un navegador

`node herramientas/probar-navegador.mjs` compila a WebAssembly los programas de `ejemplos/` y `bench/` que no necesitan el sistema (con la orden `rau` escrita en Rau), los ejecuta en Chromium dentro de un Worker con el runtime normal y comprueba que escriben lo que dice `pruebas/esperado/` y que no dejan objetos vivos. Necesita [Playwright](https://playwright.dev) (`npm install playwright && npx playwright install chromium`).

## Qué no hay en WebAssembly

Un módulo de WebAssembly no tiene sistema operativo, así que estas integradas compilan pero no pueden hacer su trabajo o dependen del anfitrión (`rau wasm` avisa si el programa las usa):

| Integradas | En WebAssembly |
|---|---|
| `leer_archivo`, `escribir_archivo`, `agregar_archivo`, `tamano_archivo`, `modificado_archivo`, `leer_bytes`, `escribir_bytes` | error: «en WebAssembly no hay archivos ni red» |
| `existe_archivo` | `falso` |
| `tcp_*` | error |
| `http_obtener`, `http_pedir`, `entorno` | texto vacío |
| `esperar` | pausa sin bloquear si hay JSPI (Electron 44+, Chrome 137+, Node 25+); sin JSPI, error |
| `leer` | siempre llega al final de la entrada (texto vacío) |

Con **el runtime de consola** (`runtime/wasm/rau_runtime_sistema.wasm`) sí hay archivos y entrada: `leer_archivo`, `escribir_archivo`, `agregar_archivo`, `leer_bytes`, `escribir_bytes`, `existe_archivo` y `leer` se los piden al anfitrión (`anfitrion.__rau_sistema`), y el cargador se los da con la opción `sistema`. En Node ya viene hecho: `node rau.mjs programa.wasm rau_runtime_sistema.wasm` usa los archivos del disco y la entrada estándar. Exporta lo mismo que el runtime normal, así que sirve para cualquier programa compilado; es como se ejecuta el compilador de Rau compilado por sí mismo ([`compilador/`](https://github.com/MixdenYT/rau/blob/main/compilador/README.md)). El runtime normal no cambia: no le pide nada de esto al anfitrión.

`ahora()` sí funciona: la da el anfitrión. `aleatorio` también, y con `semilla` la secuencia es la misma que en un ejecutable.

La recursión tiene el mismo límite de 10 000 llamadas, pero la pila del navegador es más pequeña. Si se acaba antes, el cargador lo convierte en el error «demasiada recursión: se acabó la pila de WebAssembly». En Node se puede ampliar con `node --stack-size=7800`.

## La foto de la memoria

Todo el estado de un programa de Rau está en su memoria (un solo bloque) y en las variables globales de sus módulos. El cargador puede copiarlo entero y devolverlo después:

```js
const rau = await cargar(programa, { runtime, foto: true });   // el programa y el runtime, como bytes
const foto = rau.foto();          // un Uint8Array: se puede guardar en disco
rau.restaurar(foto);              // el programa queda como estaba al hacerla
const otro = await cargar(programa, { runtime, foto });        // un juego nuevo que arranca de la foto
```

Sirve para guardar y cargar la partida, y para «cocinar» un nivel: se construye una vez (al exportar el juego), se guarda la foto y el juego arranca de ella sin volver a construirlo. Con un mundo de 300 000 casillas y un diccionario de 300 000 nombres, construirlo tarda unos 110 ms y restaurarlo de la foto, entre 10 y 30.

- La foto solo vale para el mismo programa y el mismo runtime (lleva una huella de los dos; con otros, `restaurar` falla).
- Lo que guarda el anfitrión (sus nodos, sus texturas) no va en la foto: los objetos de Rau vuelven con los mismos manejadores, y es el anfitrión quien tiene que conservar o rehacer lo que señalan.
- Se hace entre dos llamadas al programa, nunca con un evento a medias en un `esperar`.
- Guarda solo lo que no es cero. Tampoco lleva la memoria ya liberada (la del ejemplo ocupa 21 MiB). No va comprimida: al guardarla en disco se puede comprimir.

## Cómo está hecho

- **El runtime** que va con cada programa (`rau_runtime.wasm`) está escrito en Rau (`runtime/`, ver su README) y lo compila `herramientas/construir.sh`, que lo deja en `runtime/wasm/`. (El primero estaba en Rust; se retiró cuando este hizo lo mismo.) Se encarga de:
  - crear el contexto;
  - los literales de texto;
  - los descriptores de estructuras y enumeraciones;
  - la salida, que va al anfitrión con `anfitrion.escribir`;
  - los mensajes de error.
- **`compilador/generar.rau`** traduce la HIR a un módulo de WebAssembly, con el conteo de referencias y las comprobaciones de arriba. El módulo importa la memoria y las funciones `rau_*` del runtime. Las firmas las lee del propio `rau_runtime.wasm`, así que no hay que mantener una tabla a mano. Exporta `iniciar(ctx)`, que crea los literales y los descriptores, y `principal(ctx)`.
- **`runtime/js/rau.mjs`** instancia los dos módulos, comprueba que la disposición de memoria del runtime coincide con la que da por supuesta el compilador y ejecuta el programa.
- **`compilador/web.rau`** es el compilador entero para usarlo desde JavaScript: el compilador escrito en Rau, compilado a WebAssembly por sí mismo (`herramientas/compilador-rau.sh` deja `target/rau_compilador.wasm`, 1,5 MB, con sus dos runtimes dentro). `runtime/js/compilador.mjs` lo envuelve: `crearCompilador(bytes)` da `compilar([[archivo, texto], ...])` (el módulo, o los errores con archivo, línea y columna) y `formatear(texto)`. Es un programa de Rau que atiende un pedido cada vez que se ejecuta, y los archivos que lee y escribe son los que le da la envoltura (los del proyecto y el resultado). Es lo que usa el editor de Falcon Engine ([`JUEGOS.md`](Juegos#4-rau-dentro-de-falcon-engine)). `node herramientas/probar-compilador-web.mjs` lo prueba (proyectos de varios archivos, errores situados, formato, ejecutar lo compilado y compilar muchas veces sobre la misma memoria) y `herramientas/probar-navegador.mjs` lo usa dentro de una página. (Antes había además un `rau_web.wasm`, el compilador en Rust compilado a WebAssembly; ya no existe.)

### Listas compactas de booleanos

Los elementos de una lista ocupan una ranura de 8 bytes (un entero, los bits de un decimal o la dirección de un texto, una lista, un diccionario o un objeto), salvo los de una `lista[booleano]`, que ocupan **un byte** (0 o 1): el tipo de los elementos se sabe al compilar, así que el código generado (`i64.load8_u` e `i64.store8` y la dirección `datos + i`, sin desplazar) no comprueba nada al ejecutarse. La capacidad cuenta elementos. Lo hacen igual el generador (`generar.rau`), el runtime (según `tam_elemento`) y el código máquina propio. Una criba de 5 millones pasa de 40 MB a 5 MB.

### Cuentas de referencias sin llamar al runtime

El código generado no llama al runtime para contar referencias: `rc += 1` y `rc -= 1` van en línea (la cuenta es el primer campo de textos, listas, diccionarios y objetos), y solo se llama a `rau_*_soltar` cuando la cuenta llega a cero, para liberar. Además, leer `objeto.campo` (también `a.b.c`) para indexarlo, medirlo, agregar o compararlo no cuenta ninguna referencia si nada de lo que se evalúa mientras se usa puede cambiar ese campo (sin llamadas, externas ni funciones de la biblioteca). En una bandada (campos que son listas recorridos en un bucle) va unas 4 veces más rápido.

### Runtime para la web (más pequeño)

El runtime en Rau ocupa unos 100 KB sin comprimir. El cargador (`runtime/js/rau.mjs`) sabe además cargar un runtime «ligero», que deja al anfitrión las mayúsculas y minúsculas de Unicode y el paso entre decimales y textos (`anfitrion.__rau_convertir` y `anfitrion.__rau_a_decimal`), y un módulo ya **fusionado** con su runtime (no importa nada de `rau`; se carga sin `runtime`). Así se hizo la web de mixden.net con el runtime de Rust (`wasm-merge` y binaryen: cada página, un solo `.wasm` de 18 a 40 KB comprimido). El script que hacía aquel runtime ligero se retiró con el de Rust; del runtime en Rau no hay todavía una versión ligera.

## Velocidad

Comparado con el intérprete de Águila, el lenguaje anterior de Falcon Engine, en Node 22 (los tiempos de Rau incluyen cargar los dos módulos; medido cuando existía el JIT de la implementación en Rust, ya retirada):

| Programa | Águila (intérprete) | Rau en WebAssembly | Rau con el JIT |
|---|---|---|---|
| `fib(25)`, recursión | 249 ms | 3,2 ms | 1,9 ms |
| primos hasta 30 000, bucles y `%` | 291 ms | 5,0 ms | 2,3 ms |

Rau en WebAssembly va entre 58 y 78 veces más rápido que Águila. El JIT era el doble de rápido que WebAssembly, pero no podía ejecutarse dentro de Electron sin un módulo nativo por plataforma.
