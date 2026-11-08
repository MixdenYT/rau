# Ara en WebAssembly

`ara wasm programa.ara` compila un programa a WebAssembly. Así Ara puede ejecutarse en el navegador, en Node y dentro de [Falcon Engine](https://mixden.net/falcon-engine/) (una aplicación de Electron), que es para lo que se hizo (fase 8 del [roadmap](../ROADMAP.md)).

```bash
ara wasm ejemplos/estructuras.ara            # deja estructuras/programa.wasm, ara_runtime.wasm y ara.mjs
node estructuras/ara.mjs estructuras/programa.wasm
```

Desde JavaScript:

```js
import { ejecutar } from './ara.mjs';
const runtime = await (await fetch('ara_runtime.wasm')).arrayBuffer();
const programa = await (await fetch('programa.wasm')).arrayBuffer();
const r = await ejecutar(programa, { runtime, escribir: (texto) => consola.textContent += texto });
if (r.error) console.error(r.error.mensaje, 'en los bytes', r.error.inicio, r.error.fin, 'del código');
```

## Qué hace igual que el JIT

Todo el lenguaje, con las mismas garantías:

- **Comprobaciones:** desbordamiento de enteros, división entre cero, índices fuera de rango, variables sin valor, el límite de recursión y la conversión de decimal a entero.
- **Errores:** los mismos mensajes y la misma posición en el código.
- **Valores:** los mismos textos, listas, diccionarios, estructuras y enumeraciones (también con datos), y la misma forma de imprimirlos.
- **Memoria:** el mismo conteo de referencias, así que no hay fugas ni recolector de basura que pare el programa.

Las pruebas lo comprueban: cada programa de `crates/ara_interprete/tests/programas.rs` se ejecuta con el JIT y, compilado a WebAssembly, con Node. Las dos ejecuciones deben dar exactamente la misma salida, el mismo error en la misma posición y ninguna fuga. Hacen falta Node y `ARA_SIN_WASM` sin definir; sin Node, esa parte se salta.

## Qué no hay en WebAssembly

Un módulo de WebAssembly no tiene sistema operativo, así que estas integradas compilan pero no pueden hacer su trabajo o dependen del anfitrión (`ara wasm` avisa si el programa las usa):

| Integradas | En WebAssembly |
|---|---|
| `leer_archivo`, `escribir_archivo`, `agregar_archivo`, `tamano_archivo`, `modificado_archivo` | error: «en WebAssembly no hay archivos ni red» |
| `existe_archivo` | `falso` |
| `tcp_*` | error |
| `http_obtener`, `http_pedir`, `entorno` | texto vacío |
| `esperar` | pausa sin bloquear si hay JSPI (Electron 44+, Chrome 137+, Node 25+); sin JSPI, error |
| `leer` | siempre llega al final de la entrada (texto vacío) |

`ahora()` sí funciona: la da el anfitrión. `aleatorio` también, y con `semilla` la secuencia es la misma que en el JIT.

La recursión tiene el mismo límite de 10 000 llamadas, pero la pila del navegador es más pequeña. Si se acaba antes, el cargador lo convierte en el error «demasiada recursión: se acabó la pila de WebAssembly». En Node se puede ampliar con `node --stack-size=7800`.

## Cómo está hecho

- **`ara_runtime`** es el runtime de siempre (`soporte.rs` y `biblioteca.rs`), sacado del JIT a su propio crate. Se compila para `wasm32` con `herramientas/runtime-wasm.sh` y el resultado se guarda en `crates/ara_wasm/runtime/ara_runtime.wasm` (unos 220 KB). Si sus fuentes cambian y no se recompila, la prueba `runtime_al_dia` falla. Lo exclusivo de WebAssembly está en `wasm.rs`:
  - crear el contexto;
  - los literales de texto;
  - los descriptores de estructuras y enumeraciones;
  - la salida, que va al anfitrión con `anfitrion.escribir`;
  - los mensajes de error.
- **`ara_wasm`** traduce la HIR a un módulo de WebAssembly siguiendo al JIT paso a paso, con los mismos valores, el mismo conteo de referencias y las mismas comprobaciones. El módulo importa la memoria y las funciones `ara_*` del runtime. Las firmas las lee del propio `ara_runtime.wasm`, así que no hay que mantener una tabla a mano. Exporta `iniciar(ctx)`, que crea los literales y los descriptores, y `principal(ctx)`.
- **`js/ara.mjs`** instancia los dos módulos, comprueba que la disposición de memoria del runtime coincide con la que da por supuesta el compilador y ejecuta el programa.
- **`ara_web`** es el compilador entero (lexer, comprobador y `ara_wasm`) compilado a WebAssembly con `herramientas/compilador-wasm.sh`, con el runtime dentro. `js/compilador.mjs` lo envuelve: `crearCompilador(bytes)` da `compilar([[archivo, texto], ...])` (el módulo, o los errores con archivo, línea y columna) y `formatear(texto)`. Es lo que usa el editor de Falcon Engine ([`JUEGOS.md`](JUEGOS.md#4-ara-dentro-de-falcon-engine)).

Para compilar el runtime hace falta el objetivo `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`). Donde no se pueda instalar, basta con las fuentes de la biblioteca estándar (`rust-src`) y `ARA_BUILD_STD=1 herramientas/runtime-wasm.sh`.

### Cuentas de referencias sin llamar al runtime

El código generado no llama al runtime para contar referencias: `rc += 1` y `rc -= 1` van en línea (la cuenta es el primer campo de textos, listas, diccionarios y objetos, `soporte::OFF_RC`), y solo se llama a `ara_*_soltar` cuando la cuenta llega a cero, para liberar. Además, leer `objeto.campo` (también `a.b.c`) para indexarlo, medirlo, agregar o compararlo no cuenta ninguna referencia si nada de lo que se evalúa mientras se usa puede cambiar ese campo (`Expr::sin_efectos`: sin llamadas, externas ni funciones de la biblioteca). El JIT hace lo mismo. En una bandada (campos que son listas recorridos en un bucle) va unas 4 veces más rápido.

### Runtime para la web (más pequeño)

Para una página web lo que pesa es la descarga, así que hay una versión del runtime hecha para eso: `herramientas/runtime-web.sh` lo compila con el perfil `web` (`opt-level = "z"`, LTO), sin el código de los pánicos (`panic=immediate-abort`) y con la característica **`ligero`**: las mayúsculas y minúsculas de Unicode y el paso entre decimales y textos (`texto(1.5)`, `decimal("2e3")`) los hace el anfitrión en JavaScript, que ya los trae, en vez de llevar dentro las tablas de Unicode y de los decimales de Rust. El resultado es idéntico (mismos textos, mismos errores) y el runtime pasa de unos 220 KB a unos 95 KB.

Con `ligero`, el runtime importa además `anfitrion.__ara_convertir` y `anfitrion.__ara_a_decimal`; `js/ara.mjs` ya los da. Además, la web de mixden.net **fusiona** cada página con el runtime (`wasm-merge`), quita lo que la página no usa y lo optimiza con binaryen: cada página es un solo `.wasm` de 18 a 40 KB comprimido. `js/ara.mjs` reconoce un módulo fusionado (no importa nada de `ara`) y lo carga sin `runtime`.

## Velocidad

Comparado con el intérprete de Águila, el lenguaje actual de Falcon Engine, en Node 22 (los tiempos de Ara incluyen cargar los dos módulos):

| Programa | Águila (intérprete) | Ara en WebAssembly | Ara con el JIT |
|---|---|---|---|
| `fib(25)`, recursión | 249 ms | 3,2 ms | 1,9 ms |
| primos hasta 30 000, bucles y `%` | 291 ms | 5,0 ms | 2,3 ms |

Ara en WebAssembly va entre 58 y 78 veces más rápido que Águila. El JIT sigue siendo el doble de rápido que WebAssembly, pero no puede ejecutarse dentro de Electron sin un módulo nativo por plataforma.
