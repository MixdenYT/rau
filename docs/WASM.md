# Rau en WebAssembly

`rau wasm programa.rau` compila un programa a WebAssembly. Así Rau puede ejecutarse en el navegador, en Node y dentro de [Falcon Engine](https://mixden.net/falcon-engine/) (una aplicación de Electron), que es para lo que se hizo (fase 8 del [roadmap](../ROADMAP.md)).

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

## Qué hace igual que el JIT

Todo el lenguaje, con las mismas garantías:

- **Comprobaciones:** desbordamiento de enteros, división entre cero, índices fuera de rango, variables sin valor, el límite de recursión y la conversión de decimal a entero.
- **Errores:** los mismos mensajes y la misma posición en el código.
- **Valores:** los mismos textos, listas, diccionarios, estructuras y enumeraciones (también con datos), y la misma forma de imprimirlos.
- **Memoria:** el mismo conteo de referencias y el mismo recolector de ciclos (que solo recorre los datos que pueden apuntarse en círculo), así que no hay fugas ni un recolector de basura general que pare el programa.

Las pruebas lo comprueban: cada programa de `crates/rau_interprete/tests/programas.rs` se ejecuta con el JIT y, compilado a WebAssembly, con Node. Las dos ejecuciones deben dar exactamente la misma salida, el mismo error en la misma posición y ninguna fuga. Hacen falta Node y `RAU_SIN_WASM` sin definir; sin Node, esa parte se salta.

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

Con **el runtime de consola** (`crates/rau_wasm/runtime/rau_runtime_sistema.wasm`, que también compila `herramientas/runtime-wasm.sh`) sí hay archivos y entrada: `leer_archivo`, `escribir_archivo`, `agregar_archivo`, `leer_bytes`, `escribir_bytes`, `existe_archivo` y `leer` se los piden al anfitrión (`anfitrion.__rau_sistema`), y el cargador se los da con la opción `sistema`. En Node ya viene hecho: `node rau.mjs programa.wasm rau_runtime_sistema.wasm` usa los archivos del disco y la entrada estándar. Exporta lo mismo que el runtime normal, así que sirve para cualquier programa compilado; es como se ejecuta el compilador de Rau compilado por sí mismo ([`compilador/`](../compilador/README.md)). El runtime normal no cambia: no le pide nada de esto al anfitrión.

`ahora()` sí funciona: la da el anfitrión. `aleatorio` también, y con `semilla` la secuencia es la misma que en el JIT.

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
- Guarda solo lo que no es cero. Con el runtime escrito en Rau tampoco lleva la memoria ya liberada (la del ejemplo ocupa 21 MiB); con el de Rust sí (33 MiB). No va comprimida: al guardarla en disco se puede comprimir.

## Cómo está hecho

- **El runtime** que va con cada programa (`rau_runtime.wasm`) es el escrito en Rau (`runtime/`, ver su README), compilado con `herramientas/runtime-rau.sh`. El de Rust (`rau_runtime`: `soporte.rs` y `biblioteca.rs`, el mismo del JIT, compilado para `wasm32` con `herramientas/runtime-wasm.sh`) queda en `crates/rau_wasm/runtime/rust/` como referencia: las pruebas comprueban que los dos hacen lo mismo.
  - crear el contexto;
  - los literales de texto;
  - los descriptores de estructuras y enumeraciones;
  - la salida, que va al anfitrión con `anfitrion.escribir`;
  - los mensajes de error.
- **`rau_wasm`** traduce la HIR a un módulo de WebAssembly siguiendo al JIT paso a paso, con los mismos valores, el mismo conteo de referencias y las mismas comprobaciones. El módulo importa la memoria y las funciones `rau_*` del runtime. Las firmas las lee del propio `rau_runtime.wasm`, así que no hay que mantener una tabla a mano. Exporta `iniciar(ctx)`, que crea los literales y los descriptores, y `principal(ctx)`.
- **`js/rau.mjs`** instancia los dos módulos, comprueba que la disposición de memoria del runtime coincide con la que da por supuesta el compilador y ejecuta el programa.
- **`rau_web`** es el compilador entero (lexer, comprobador y `rau_wasm`) compilado a WebAssembly con `herramientas/compilador-wasm.sh`, con el runtime dentro. `js/compilador.mjs` lo envuelve: `crearCompilador(bytes)` da `compilar([[archivo, texto], ...])` (el módulo, o los errores con archivo, línea y columna) y `formatear(texto)`. Es lo que usa el editor de Falcon Engine ([`JUEGOS.md`](JUEGOS.md#4-rau-dentro-de-falcon-engine)).
- **`compilador/web.rau`** es lo mismo sin Rust: el compilador escrito en Rau, compilado a WebAssembly por sí mismo (`herramientas/compilador-rau.sh` deja `target/rau_compilador.wasm`, 1,5 MB, con sus dos runtimes dentro). `crearCompilador` acepta cualquiera de los dos y los usa igual: este es un programa de Rau que atiende un pedido cada vez que se ejecuta, y los archivos que lee y escribe son los que le da la envoltura (los del proyecto y el resultado). `node herramientas/probar-compilador-web.mjs` lo prueba (proyectos de varios archivos, errores situados, formato, ejecutar lo compilado y compilar muchas veces sobre la misma memoria) y, si está `target/rau_web.wasm`, comprueba que los dos dan los mismos módulos byte a byte y los mismos errores; `herramientas/probar-navegador.mjs` lo usa dentro de una página.

Para compilar el runtime hace falta el objetivo `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`). Donde no se pueda instalar, basta con las fuentes de la biblioteca estándar (`rust-src`) y `RAU_BUILD_STD=1 herramientas/runtime-wasm.sh`.

### Listas compactas de booleanos

Los elementos de una lista ocupan una ranura de 8 bytes (un entero, los bits de un decimal o la dirección de un texto, una lista, un diccionario o un objeto), salvo los de una `lista[booleano]`, que ocupan **un byte** (0 o 1): el tipo de los elementos se sabe al compilar, así que el código generado (`i64.load8_u` e `i64.store8` y la dirección `datos + i`, sin desplazar) no comprueba nada al ejecutarse. La capacidad cuenta elementos. Lo hacen igual los dos generadores (`generar.rau` y `rau_wasm`), los dos runtimes (el de Rust según `Lista::compacta` y el de Rau según `tam_elemento`), el JIT y el código máquina propio. Una criba de 5 millones pasa de 40 MB a 5 MB.

### Cuentas de referencias sin llamar al runtime

El código generado no llama al runtime para contar referencias: `rc += 1` y `rc -= 1` van en línea (la cuenta es el primer campo de textos, listas, diccionarios y objetos, `soporte::OFF_RC`), y solo se llama a `rau_*_soltar` cuando la cuenta llega a cero, para liberar. Además, leer `objeto.campo` (también `a.b.c`) para indexarlo, medirlo, agregar o compararlo no cuenta ninguna referencia si nada de lo que se evalúa mientras se usa puede cambiar ese campo (`Expr::sin_efectos`: sin llamadas, externas ni funciones de la biblioteca). El JIT hace lo mismo. En una bandada (campos que son listas recorridos en un bucle) va unas 4 veces más rápido.

### Runtime para la web (más pequeño)

Para una página web lo que pesa es la descarga, así que hay una versión del runtime hecha para eso: `herramientas/runtime-web.sh` lo compila con el perfil `web` (`opt-level = "z"`, LTO), sin el código de los pánicos (`panic=immediate-abort`) y con la característica **`ligero`**: las mayúsculas y minúsculas de Unicode y el paso entre decimales y textos (`texto(1.5)`, `decimal("2e3")`) los hace el anfitrión en JavaScript, que ya los trae, en vez de llevar dentro las tablas de Unicode y de los decimales de Rust. El resultado es idéntico (mismos textos, mismos errores) y el runtime pasa de unos 220 KB a unos 95 KB.

Con `ligero`, el runtime importa además `anfitrion.__rau_convertir` y `anfitrion.__rau_a_decimal`; `js/rau.mjs` ya los da. Además, la web de mixden.net **fusiona** cada página con el runtime (`wasm-merge`), quita lo que la página no usa y lo optimiza con binaryen: cada página es un solo `.wasm` de 18 a 40 KB comprimido. `js/rau.mjs` reconoce un módulo fusionado (no importa nada de `rau`) y lo carga sin `runtime`.

## Velocidad

Comparado con el intérprete de Águila, el lenguaje actual de Falcon Engine, en Node 22 (los tiempos de Rau incluyen cargar los dos módulos):

| Programa | Águila (intérprete) | Rau en WebAssembly | Rau con el JIT |
|---|---|---|---|
| `fib(25)`, recursión | 249 ms | 3,2 ms | 1,9 ms |
| primos hasta 30 000, bucles y `%` | 291 ms | 5,0 ms | 2,3 ms |

Rau en WebAssembly va entre 58 y 78 veces más rápido que Águila. El JIT sigue siendo el doble de rápido que WebAssembly, pero no puede ejecutarse dentro de Electron sin un módulo nativo por plataforma.
