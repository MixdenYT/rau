# El runtime de Rau, escrito en Rau

Lo que un programa de Rau compilado a WebAssembly necesita para ejecutarse: la memoria, los textos, las listas, los
diccionarios, los objetos, los decimales, `imprimir` y la biblioteca. Hasta ahora era un módulo escrito en Rust
(`crates/rau_runtime`, que se compila a `rau_runtime.wasm`); este hace lo mismo y está escrito en Rau.

Sustituye al de Rust tal cual: exporta las mismas funciones `rau_*` con las mismas firmas, así que sirven los
mismos programas compilados y el mismo cargador (`crates/rau_wasm/js/rau.mjs`). **Es el que va ya con los
programas**: `rau wasm` lo pone junto a cada programa y `herramientas/copiar-a-falcon.sh` se lo lleva a Falcon. El
de Rust queda en `crates/rau_wasm/runtime/rust/`, como referencia con la que se compara.

## En qué Rau

En el «núcleo»: el Rau de siempre reducido a enteros, decimales y booleanos, más unas funciones de bajo nivel
(leer y escribir en memoria, operaciones de bits, lo que da el anfitrión). Lo compila `compilador/nucleo.rau`, que
explica qué tiene de especial. No hay textos ni listas porque aquí es donde se hacen.

```
herramientas/runtime-rau.sh          # deja los dos runtimes en crates/rau_wasm/runtime/
herramientas/sin-rust.sh             # lo mismo sin Rust ni Node (con una rau escrita en Rau), y rehace la orden rau

# o a mano:
printf 'firmas runtime/firmas.txt\nnucleo runtime/runtime.rau mi_runtime.wasm\n' | rau compilador/rau.rau
node crates/rau_wasm/js/rau.mjs programa.wasm mi_runtime.wasm
```

La orden `firmas` da las funciones que tiene que exportar el runtime, con sus tipos: están en
[`firmas.txt`](firmas.txt), una por línea (`rau_nombre(i64, i32) -> f64`), y son las del runtime de referencia (el de
Rust; la orden `runtime` las saca de un runtime ya compilado). Para añadir una función al runtime se añade ahí su
línea. Si a este le faltara alguna, quedaría como una función que para el programa, y `nucleo` diría cuál.

| Archivo | Qué hay |
| --- | --- |
| `runtime.rau` | El runtime del navegador y de los juegos (el que sustituye a `rau_runtime.wasm`) |
| `runtime_sistema.rau` | El de consola, con archivos y entrada (`rau_runtime_sistema.wasm`) |
| `todo.rau` | Lo común a los dos |
| `memoria.rau` | Reservar y liberar memoria |
| `textos.rau` | Los textos |
| `contexto.rau` | El contexto de una ejecución, los errores y la salida de `imprimir` |
| `listas.rau`, `objetos.rau`, `diccionarios.rau` | Las colecciones |
| `numeros.rau`, `decimales.rau`, `potencias.rau` | Cuentas con enteros; escribir y leer decimales; la potencia de decimales |
| `trigonometria.rau` | `sen`, `cos`, `tan`, `asen`, `acos`, `atan` y `atan2`: la de fdlibm (crate `libm`), igual bit a bit |
| `biblioteca.rau`, `archivos.rau`, `fechas.rau` | La biblioteca de Rau |
| `red.rau`, `red_linux.rau` | La red (`tcp_*`): donde no la hay, y la de verdad (servidores TCP con llamadas al sistema de Linux, y gzip), que va en el runtime de consola y funciona en los ejecutables de Linux |
| `unicode.rau`, `unicode_tablas.rau` | Letras, números, mayúsculas y minúsculas de Unicode (las tablas son generadas) |
| `http_linux.rau` | `http_obtener` y `http_pedir` en Linux: lanzan el `curl` del sistema con un archivo de opciones privado |
| `lugar.rau` | Dónde falló el programa: archivo, línea y columna, con la tabla que deja el compilador en el ejecutable |
| `ciclos.rau` | El recolector de ciclos: libera los datos que se apuntan en círculo |
| `sin_sistema.rau`, `con_sistema.rau` | De dónde salen los archivos y la entrada |
| `pruebas/` | Programas de Rau (normales) que ejercitan el runtime |

## Cómo se comprueba

`cargo test -p rau_interprete --test autoalojado el_runtime` (necesita Node):

- compila este runtime con el compilador escrito en Rau, y comprueba que es el que hay guardado para ir con los programas;
- ejecuta con él y con el de Rust los programas de `ejemplos/`, `bench/` y `pruebas/` (unos 100, con cientos de
  miles de decimales escritos y leídos, potencias, todos los caracteres de Unicode, fechas, diccionarios,
  ordenaciones y cada error) y comprueba
  que escriben lo mismo, acaban con el mismo error y dejan los mismos objetos vivos;
- ejecuta sobre él el compilador compilado por sí mismo, y comprueba que vuelve a compilarse igual a sí mismo y
  a este runtime.

A mano: `node --stack-size=7800 herramientas/comparar_runtimes.mjs referencia.wasm otro.wasm programa.wasm...`

Y al azar: `node herramientas/comparar-ejecuciones.mjs [casos] [semilla]` estropea los programas de `ejemplos/` (un número por otro, una línea que falta, un índice movido…), se queda con los que aún compilan y los ejecuta con los dos runtimes: tienen que escribir lo mismo, acabar con el mismo error en el mismo sitio y dejar los mismos objetos vivos. Así se ejercitan los caminos de error, que los programas correctos no pisan. Y `node herramientas/comparar-biblioteca.mjs [casos] [semilla]` genera programas enteros al azar que llaman a las funciones integradas y a los operadores con valores difíciles (enteros al límite, decimales enormes, textos vacíos o con letras de varios bytes, índices fuera de rango, fechas que no existen…), con estructuras, enumeraciones, `segun` y funciones recursivas: dos de cada tres acaban en error, de unas cincuenta clases distintas. Con `--nativo` compara la orden de Rust (el JIT) con la escrita en Rau (código máquina propio): misma salida, mismo código de salida y mismo error en la misma línea y columna.

Además de las funciones `rau_*`, exporta `rt_limpiar_libres`, que pone a cero la memoria ya liberada: el cargador
la llama antes de hacer una foto de la memoria (`docs/WASM.md`), para que no ocupe sitio en ella.

## Lo que falta

Nada del runtime de Rust: están sus 120 funciones. Lo que hace distinto, o peor:

- un texto que llega del anfitrión con bytes que no son UTF-8 válido se acepta tal cual (el de Rust los cambia por `�`);
- leer un decimal de más de 18 cifras, o uno diminuto o enorme, es exacto pero lento (se hace con enteros grandes);
- la memoria que se libera se reutiliza, pero no se devuelve al anfitrión ni se juntan los bloques libres (solo vuelve a lo que queda sin repartir un bloque grande que se libera siendo el último). Una lista que crece siendo lo último reservado crece ahí mismo, sin copiar, salvo que ya haya libre un bloque del tamaño que necesita: así un programa de larga vida que llena y suelta listas grandes (un servidor, el compilador dentro de un editor) no pide memoria nueva cada vez.

Las tablas de Unicode (`unicode_tablas.rau`) salen de la biblioteca de Rust con `herramientas/tablas_unicode.rs`: hay
que volver a generarlas si el runtime de referencia se construye con otra versión de Rust.

## Tamaño y velocidad

Ocupa unos 57 KiB, casi la mitad en tablas de Unicode (el de Rust, 245 KiB). En los programas de `bench/` va entre igual y el doble de rápido que el de
Rust en lo que depende del runtime: diccionarios (×1,6 a ×1,9), listas cortas (×1,3: sus elementos van en el mismo
bloque que la lista) y escribir decimales (×1,5). Leer decimales de muchas cifras va más lento (×0,65).
