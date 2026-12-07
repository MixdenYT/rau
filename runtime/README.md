# El runtime de Rau, escrito en Rau

Lo que un programa de Rau compilado a WebAssembly necesita para ejecutarse: la memoria, los textos, las listas, los
diccionarios, los objetos, los decimales, `imprimir` y la biblioteca. Está escrito en Rau y es el único runtime:
`rau wasm` lo pone junto a cada programa, `rau compilar` lo traduce a código máquina dentro de cada ejecutable y
`herramientas/copiar-a-falcon.sh` se lo lleva a Falcon. Lo carga `runtime/js/rau.mjs`.

Al principio el runtime era un módulo escrito en Rust. Este exporta las mismas funciones `rau_*` con las mismas
firmas, se comparó con aquel programa a programa hasta que hizo lo mismo, y entonces el de Rust se retiró.

## En qué Rau

En el «núcleo»: el Rau de siempre reducido a enteros, decimales y booleanos, más unas funciones de bajo nivel
(leer y escribir en memoria, operaciones de bits, lo que da el anfitrión). Lo compila `compilador/nucleo.rau`, que
explica qué tiene de especial. No hay textos ni listas porque aquí es donde se hacen.

```
herramientas/construir.sh             # deja los dos runtimes en runtime/wasm/ y rehace la orden rau

# o a mano:
printf 'firmas runtime/firmas.txt\nnucleo runtime/runtime.rau mi_runtime.wasm\n' | rau compilador/rau.rau
node runtime/js/rau.mjs programa.wasm mi_runtime.wasm
```

La orden `firmas` da las funciones que tiene que exportar el runtime, con sus tipos: están en
[`firmas.txt`](firmas.txt), una por línea (`rau_nombre(i64, i32) -> f64`; la orden `runtime` las saca de un runtime ya compilado). Para añadir una función al runtime se añade ahí su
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
| `trigonometria.rau` | `sen`, `cos`, `tan`, `asen`, `acos`, `atan` y `atan2`: la de fdlibm, cuenta por cuenta |
| `biblioteca.rau`, `archivos.rau`, `fechas.rau` | La biblioteca de Rau |
| `red.rau`, `red_linux.rau` | La red (`tcp_*`): donde no la hay, y la de verdad (servidores TCP con llamadas al sistema de Linux, y gzip), que va en el runtime de consola y funciona en los ejecutables de Linux |
| `unicode.rau`, `unicode_tablas.rau` | Letras, números, mayúsculas y minúsculas de Unicode (las tablas son generadas) |
| `http_linux.rau` | `http_obtener` y `http_pedir` en Linux: lanzan el `curl` del sistema con un archivo de opciones privado |
| `lugar.rau` | Dónde falló el programa: archivo, línea y columna, con la tabla que deja el compilador en el ejecutable |
| `ciclos.rau` | El recolector de ciclos: libera los datos que se apuntan en círculo |
| `sin_sistema.rau`, `con_sistema.rau` | De dónde salen los archivos y la entrada |
| `pruebas/` | Programas de Rau (normales) que ejercitan el runtime |

## Cómo se comprueba

- `herramientas/construir.sh` lo compila con el compilador escrito en Rau, y la CI comprueba que es el que hay
  guardado en `runtime/wasm/` y dentro de la orden (`compilador/runtime_incrustado.rau`);
- todas las pruebas del repositorio corren sobre él: los 463 casos de `pruebas/casos.txt` (decimales escritos y
  leídos, potencias, Unicode, fechas, diccionarios, ordenaciones y cada error), los programas de `ejemplos/`,
  `bench/` y `pruebas/` en código máquina y en WebAssembly (`herramientas/probar-ejemplos.sh`, y en Chromium con
  `herramientas/probar-navegador.mjs`, que además mira que no queden objetos vivos);
- el compilador, compilado por sí mismo, corre sobre él y vuelve a compilarse igual (el punto fijo).

Mientras existió el runtime de Rust se comparó con él: los mismos programas con los dos (la misma salida, el mismo
error y los mismos objetos vivos), y pruebas al azar con programas estropeados y con programas generados que
llamaban a la biblioteca con valores límite. Aquellas herramientas de comparación se retiraron con él.

Además de las funciones `rau_*`, exporta `rt_limpiar_libres`, que pone a cero la memoria ya liberada: el cargador
la llama antes de hacer una foto de la memoria (`docs/WASM.md`), para que no ocupe sitio en ella.

## Lo que falta

Están las 120 funciones. Lo que conviene saber:

- un texto que llega del anfitrión con bytes que no son UTF-8 válido se acepta tal cual;
- leer un decimal de más de 18 cifras, o uno diminuto o enorme, es exacto pero lento (se hace con enteros grandes);
- la memoria que se libera se reutiliza, pero no se devuelve al anfitrión ni se juntan los bloques libres (solo vuelve a lo que queda sin repartir un bloque grande que se libera siendo el último). Una lista que crece siendo lo último reservado crece ahí mismo, sin copiar, salvo que ya haya libre un bloque del tamaño que necesita: así un programa de larga vida que llena y suelta listas grandes (un servidor, el compilador dentro de un editor) no pide memoria nueva cada vez.

Las tablas de Unicode (`unicode_tablas.rau`) se generaron una vez a partir de las de la biblioteca de Rust, con una
herramienta que ya no está en el repositorio: para ponerlas al día con otra versión de Unicode habrá que escribir un
generador en Rau.

## Tamaño y velocidad

El del navegador ocupa unos 100 KiB y el de consola, unos 115 KiB (con las tablas de Unicode). Cuando se comparó con el de Rust
(que ocupaba 245 KiB), en los programas de `bench/` iba entre igual y el doble de rápido en lo que depende del runtime:
diccionarios (×1,6 a ×1,9), listas cortas (×1,3: sus elementos van en el mismo bloque que la lista) y escribir
decimales (×1,5); leer decimales de muchas cifras iba más lento (×0,65).
