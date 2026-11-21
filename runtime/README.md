# El runtime de Ara, escrito en Ara

Lo que un programa de Ara compilado a WebAssembly necesita para ejecutarse: la memoria, los textos, las listas, los
diccionarios, los objetos, los decimales, `imprimir` y la biblioteca. Hasta ahora era un módulo escrito en Rust
(`crates/ara_runtime`, que se compila a `ara_runtime.wasm`); este hace lo mismo y está escrito en Ara.

Sustituye al de Rust tal cual: exporta las mismas funciones `ara_*` con las mismas firmas, así que sirven los
mismos programas compilados y el mismo cargador (`crates/ara_wasm/js/ara.mjs`). **Es el que va ya con los
programas**: `ara wasm` lo pone junto a cada programa y `herramientas/copiar-a-falcon.sh` se lo lleva a Falcon. El
de Rust queda en `crates/ara_wasm/runtime/rust/`, como referencia con la que se compara.

## En qué Ara

En el «núcleo»: el Ara de siempre reducido a enteros, decimales y booleanos, más unas funciones de bajo nivel
(leer y escribir en memoria, operaciones de bits, lo que da el anfitrión). Lo compila `compilador/nucleo.ara`, que
explica qué tiene de especial. No hay textos ni listas porque aquí es donde se hacen.

```
herramientas/runtime-ara.sh          # deja los dos runtimes en crates/ara_wasm/runtime/

# o a mano:
printf 'runtime crates/ara_wasm/runtime/rust/ara_runtime.wasm\nnucleo runtime/runtime.ara mi_runtime.wasm\n' | ara compilador/ara.ara
node crates/ara_wasm/js/ara.mjs programa.wasm mi_runtime.wasm
```

La orden `runtime` da el runtime de referencia (el de Rust): de él salen las firmas de las funciones. Si a
este le faltara alguna, quedaría como una función que para el programa, y `nucleo` diría cuál.

| Archivo | Qué hay |
| --- | --- |
| `runtime.ara` | El runtime del navegador y de los juegos (el que sustituye a `ara_runtime.wasm`) |
| `runtime_sistema.ara` | El de consola, con archivos y entrada (`ara_runtime_sistema.wasm`) |
| `todo.ara` | Lo común a los dos |
| `memoria.ara` | Reservar y liberar memoria |
| `textos.ara` | Los textos |
| `contexto.ara` | El contexto de una ejecución, los errores y la salida de `imprimir` |
| `listas.ara`, `objetos.ara`, `diccionarios.ara` | Las colecciones |
| `numeros.ara`, `decimales.ara`, `potencias.ara` | Cuentas con enteros; escribir y leer decimales; la potencia de decimales |
| `trigonometria.ara` | `sen`, `cos`, `tan`, `asen`, `acos`, `atan` y `atan2`: la de fdlibm (crate `libm`), igual bit a bit |
| `biblioteca.ara`, `archivos.ara`, `fechas.ara`, `red.ara` | La biblioteca de Ara |
| `unicode.ara`, `unicode_tablas.ara` | Letras, números, mayúsculas y minúsculas de Unicode (las tablas son generadas) |
| `sin_sistema.ara`, `con_sistema.ara` | De dónde salen los archivos y la entrada |
| `pruebas/` | Programas de Ara (normales) que ejercitan el runtime |

## Cómo se comprueba

`cargo test -p ara_interprete --test autoalojado el_runtime` (necesita Node):

- compila este runtime con el compilador escrito en Ara, y comprueba que es el que hay guardado para ir con los programas;
- ejecuta con él y con el de Rust los programas de `ejemplos/`, `bench/` y `pruebas/` (unos 100, con cientos de
  miles de decimales escritos y leídos, potencias, todos los caracteres de Unicode, fechas, diccionarios,
  ordenaciones y cada error) y comprueba
  que escriben lo mismo, acaban con el mismo error y dejan los mismos objetos vivos;
- ejecuta sobre él el compilador compilado por sí mismo, y comprueba que vuelve a compilarse igual a sí mismo y
  a este runtime.

A mano: `node --stack-size=7800 herramientas/comparar_runtimes.mjs referencia.wasm otro.wasm programa.wasm...`

Además de las funciones `ara_*`, exporta `rt_limpiar_libres`, que pone a cero la memoria ya liberada: el cargador
la llama antes de hacer una foto de la memoria (`docs/WASM.md`), para que no ocupe sitio en ella.

## Lo que falta

Nada del runtime de Rust: están sus 120 funciones. Lo que hace distinto, o peor:

- un texto que llega del anfitrión con bytes que no son UTF-8 válido se acepta tal cual (el de Rust los cambia por `�`);
- leer un decimal de más de 18 cifras, o uno diminuto o enorme, es exacto pero lento (se hace con enteros grandes);
- la memoria que se libera se reutiliza, pero no se devuelve al anfitrión ni se juntan los bloques libres.

Las tablas de Unicode (`unicode_tablas.ara`) salen de la biblioteca de Rust con `herramientas/tablas_unicode.rs`: hay
que volver a generarlas si el runtime de referencia se construye con otra versión de Rust.

## Tamaño y velocidad

Ocupa unos 57 KiB, casi la mitad en tablas de Unicode (el de Rust, 245 KiB). En los programas de `bench/` va entre igual y el doble de rápido que el de
Rust en lo que depende del runtime: diccionarios (×1,6 a ×1,9), listas cortas (×1,3: sus elementos van en el mismo
bloque que la lista) y escribir decimales (×1,5). Leer decimales de muchas cifras va más lento (×0,65).
