# El compilador de Rau, escrito en Rau

Rau empezó escrito en Rust (`crates/`), porque un lenguaje nuevo no puede compilarse a sí mismo la primera vez. Esta carpeta es el compilador escrito en el propio Rau, que irá sustituyendo al de Rust pieza a pieza:

| Etapa | Qué | Estado |
|---|---|---|
| 1 | Lo que le faltaba al lenguaje: bytes, caracteres y archivos binarios (`bytes`, `texto_de_bytes`, `leer_bytes`, `escribir_bytes`, `es_letra`, `es_alfanumerico`) | hecho |
| 2 | Analizador léxico (`lexico.rau`) y sintáctico (`sintaxis.rau`, `arbol.rau`) | hecho |
| 3a | Comprobador de tipos (`comprobar.rau`, `tipos.rau`, `hir.rau`, `paralelo.rau`, `juegos.rau`) y carga de módulos (`modulos.rau`) | hecho: comprueba el lenguaje entero (también `paralelo para` y las clases de los juegos) y se comprueba a sí mismo |
| 3b | Optimizador (`optimizar.rau`) y generador de WebAssembly (`generar.rau`, `wasm.rau`) | hecho: **el compilador se compila a sí mismo**, el módulo es idéntico byte a byte al que saca el de Rust y, ejecutado, se vuelve a compilar igual. Falta cargar un proyecto de juego entero (varios archivos sin programa principal), que es como compila Falcon |
| 4 | El runtime (textos, listas, diccionarios, memoria) en Rau: `nucleo.rau` compila el Rau de bajo nivel en el que está escrito, y el runtime está en [`runtime/`](../runtime/README.md) | hecho: sus 120 funciones. Hace lo mismo que el de Rust en todos los programas del repositorio y en sus pruebas, y **el compilador, compilado por sí mismo, corre sobre él y vuelve a compilarse igual**. Ya es el que va con los programas (`rau wasm`); falta probarlo dentro de Falcon y retirar el de Rust |
| 5 | Código máquina propio (x86-64 y ARM64), sin Cranelift: `nativo.rau` traduce el programa y el runtime (dos módulos de WebAssembly) a un ejecutable | en marcha: ejecutables de Linux y de Windows para x86-64 que hacen lo mismo que en WebAssembly en todos los programas de prueba. **El compilador, traducido a código máquina por sí mismo, se vuelve a traducir igual byte a byte** y compila más rápido que con el JIT de Cranelift (en Linux y en Windows). ARM64 en Windows: hecho (`arm64.rau`), sin optimizar aún. Faltan macOS y Linux ARM64 |
| 6 | La orden `rau` en Rau (`orden.rau`), con el runtime dentro (`runtime_incrustado.rau`): `herramientas/rau-propio.sh` la compila una vez con la semilla (este compilador bajo la orden de Rust) y desde ahí **se compila a sí misma sin Rust, igual byte a byte**. Sabe `comprobar` (errores con archivo, línea y el código subrayado), `compilar` (ejecutables de código máquina propio), `wasm`, `formato` (`formato.rau`, lo mismo que el de Rust) ejecutar un programa directamente (`rau programa.rau`; en Linux), `instalar` y `lsp` (`lsp.rau`: el servidor para editores) | en marcha: falta ejecutar directamente y `lsp` en Windows, y ARM64 |

## Rau sin Rust

```bash
sh herramientas/rau-propio.sh            # deja target/rau-propio/rau.exe (o rau en Linux)
target/rau-propio/rau.exe comprobar ejemplos/errores.rau
target/rau-propio/rau.exe compilar ejemplos/hola.rau -o hola.exe
```

Esa `rau` no necesita Rust ni nada más para hacer casi todo lo que hace la de Rust:

| | |
|---|---|
| `rau programa.rau [argumentos]`, `rau ejecutar …` | lo compila a un ejecutable temporal, lo lanza y sale con su código (en Linux). Si falla al ejecutarse, dice en qué archivo, línea y columna, y enseña el código (`runtime/lugar.rau`), igual que cualquier ejecutable de `rau compilar` |
| `rau comprobar`, `rau compilar [-o]`, `rau wasm [-o]` | errores y avisos con su línea (por la salida de errores), ejecutables de código máquina propio y WebAssembly con su runtime y su cargador |
| `rau formato [--comprobar \| --stdout]` | el mismo formato que el de Rust (`formato.rau`) |
| `rau instalar` | descarga con `git` las dependencias de `rau.toml` (`paquetes.rau`); los módulos de las dependencias se cargan igual que con la orden de Rust |

| `rau lsp` | el servidor de lenguaje para editores (`lsp.rau`): errores mientras se escribe, formato, completar e ir a la definición; contesta lo mismo que el de Rust. En Linux (en Windows al código del sistema le falta leer la entrada por bytes) |

**Dentro de JavaScript.** `web.rau` es este compilador para un editor que corre en un navegador o en Electron (lo que hace `crates/rau_web` con el de Rust): compila los scripts de un proyecto, todos módulos sin código suelto (`cargar_varios` en `modulos.rau`), y da el módulo o los errores con su archivo, línea y columna; también da formato. `sh herramientas/compilador-rau.sh` lo compila a WebAssembly con la propia `rau` (`target/rau_compilador.wasm`) y `crates/rau_wasm/js/compilador.mjs` lo envuelve con la misma interfaz que al de Rust. Los módulos salen iguales byte a byte (`node herramientas/probar-compilador-web.mjs`). Con los dos compiladores en WebAssembly, `node herramientas/comparar-compiladores.mjs [casos] [semilla]` hace una prueba diferencial al azar: estropea programas de `ejemplos/`, `bench/` y de este compilador (una línea que falta, un nombre cambiado, un sangrado roto…) y comprueba que los dos contestan lo mismo, los mismos errores en el mismo sitio o el mismo módulo byte a byte. También les pide el formato de cada programa: tiene que ser el mismo, no cambiar al darlo dos veces y dejar un programa que sigue compilando.

Las publicaciones del repositorio llevan esta orden ya compilada para Linux y Windows x64 (`rau-propio`), y con ella se rehace a sí misma: `rau-propio compilar compilador/orden.rau -o rau`.

Sin Rust: `sh herramientas/sin-rust.sh [rau de partida]` hace lo mismo con una `rau` escrita en Rau ya compilada en vez de con la semilla: compila este compilador, con él el runtime (`runtime/`, con las firmas de `runtime/firmas.txt`), lo incrusta (`herramientas/incrustar_runtime.rau`) y rehace la orden hasta el punto fijo. Da el mismo ejecutable que partiendo de Rust. Y `sh herramientas/probar-sin-rust.sh` la prueba sin Rust: cada programa de `ejemplos/` y `bench/` tiene que escribir lo que hay en `pruebas/esperado/` (también compilado a WebAssembly), los ejemplos tienen que estar formateados y la orden tiene que compilarse a sí misma igual byte a byte.

La semilla (este compilador ejecutado una vez con la orden de Rust) hace la primera `rau`; esa se compila a sí misma, y la siguiente vez sale el mismo ejecutable byte a byte (`crates/rau_cli/tests/orden_en_rau.rs`). Para leer lo que se escribe detrás de la orden, Rau tiene `argumentos_del_programa()`.

## Qué hay

- `lexico.rau`: texto → tokens. Trabaja sobre los bytes del archivo y guarda los tokens en listas paralelas, sin un objeto por token.
- `arbol.rau`: el árbol de sintaxis, también en listas paralelas: un nodo es un número.
- `sintaxis.rau`: tokens → árbol, por descenso recursivo, con los mismos mensajes de error que el de Rust.
- `modulos.rau`: carga los módulos que se importan y los junta en un solo programa, cada archivo con su tramo de posiciones.
- `paquetes.rau`: las dependencias de `rau.toml` (por ruta o por git) y `rau instalar`.
- `tipos.rau`: los tipos, cada uno un número; las listas, los diccionarios, las estructuras y las enumeraciones se añaden a la tabla según aparecen.
- `hir.rau`: el programa ya comprobado (la HIR), en listas paralelas como el árbol: los nombres son ranuras y cada operación está especializada por tipo. Es lo que recibirán los generadores de código.
- `comprobar.rau`: árbol → HIR. Comprueba los tipos e informa de todos los errores, con los mismos mensajes que el de Rust. 
- `paralelo.rau`: lo que se le exige al cuerpo de un `paralelo para` para poder repartir sus vueltas entre hilos.
- `juegos.rau`: lo de los juegos: las declaraciones `externa` (lo que da el anfitrión) y las clases de script con sus `cuando`.
- `optimizar.rau`: las optimizaciones sobre la HIR (plegado de constantes, código muerto, llamadas a funciones pequeñas y objetos que no salen de su función), con el mismo resultado que las de Rust.
- `wasm.rau`: el formato binario de WebAssembly: escribe números, instrucciones y secciones, y lee del runtime (`rau_runtime.wasm`) qué funciones exporta y con qué firma.
- `generar.rau`: HIR → módulo de WebAssembly, con los mismos valores, el mismo conteo de referencias y las mismas comprobaciones que `crates/rau_wasm`.
- `volcar.rau` y `rau.rau`: el programa principal. Lee órdenes por la entrada: vuelca los tokens, el árbol o la HIR, o compila a WebAssembly:

```bash
echo "tokens ejemplos/hola.rau" | rau compilador/rau.rau
echo "arbol ejemplos/hola.rau" | rau compilador/rau.rau
echo "hir ejemplos/hola.rau" | rau compilador/rau.rau
echo "hiro ejemplos/hola.rau" | rau compilador/rau.rau      # la HIR ya optimizada
printf 'runtime crates/rau_wasm/runtime/rau_runtime.wasm\nwasm ejemplos/hola.rau hola.wasm\n' | rau compilador/rau.rau
```

El compilador compilándose a sí mismo (sus 8.500 líneas dan un módulo de 1 MB en menos de 0,1 s, más unos 0,4 s de arranque):

```bash
printf 'runtime crates/rau_wasm/runtime/rau_runtime.wasm\nwasm compilador/rau.rau rau.wasm\n' | rau compilador/rau.rau
```

- `medir.rau`: cuánto tarda en analizar un archivo (`echo compilador/sintaxis.rau | rau compilador/medir.rau`). Para comparar con el de Rust: `cargo run --release -p rau_sintaxis --example medir compilador/sintaxis.rau`.

## Cómo se comprueba

`crates/rau_interprete/tests/autoalojado.rs` ejecuta este compilador sobre todos los programas del repositorio (también sobre sí mismo) y sobre más de 170 casos pensados para cada rincón de la sintaxis y cada error. Los tokens, el árbol y los errores (mensaje, posición, etiqueta y nota) tienen que salir idénticos a los del compilador en Rust.

El comprobador se prueba igual: su HIR (antes de optimizar) y todos sus errores, en orden, tienen que ser los del comprobador en Rust, en unos 430 casos (uno por cada error y por cada conversión, y programas de varios archivos) y en todos los programas del repositorio, y entre ellos está este compilador entero. Es decir: **el comprobador escrito en Rau se comprueba a sí mismo y saca la misma HIR que el de Rust**. Comprobar y volcar las 4.700 líneas del compilador le cuesta unos 12 ms.

La prueba final es el punto fijo: el compilador (ejecutado con el JIT) se compila a sí mismo a WebAssembly; ese módulo, ejecutado con Node y el runtime de consola, vuelve a compilar el compilador, y sale **el mismo módulo, byte a byte**. Además contesta lo mismo que con el JIT a los tokens, árboles y HIR de los ejemplos. A mano:

```bash
R=crates/rau_wasm/runtime
printf "runtime $R/rau_runtime.wasm\nwasm compilador/rau.rau primero.wasm\n" | rau compilador/rau.rau
printf "runtime $R/rau_runtime.wasm\nwasm compilador/rau.rau segundo.wasm\n" | node --stack-size=7800 crates/rau_wasm/js/rau.mjs primero.wasm $R/rau_runtime_sistema.wasm
cmp primero.wasm segundo.wasm
```

El optimizador y el generador se prueban igual de estrictos: la HIR optimizada tiene que ser la de `rau_semantica::comprobar`, y el módulo, idéntico byte a byte al de `rau_wasm::compilar`, en 126 programas: todos los del repositorio (los archivos de este compilador entre ellos), guiones de juego con clases y externas, los casos correctos del comprobador y del optimizador y programas de varios archivos.

Diferencias conocidas: el filtro de un `cuando` con un decimal enorme o diminuto (`cuando cuenta(1e21):`) se escribe distinto en la descripción del juego; y si al plegar constantes sale un «no es un número» (`inf - inf` con literales enormes), su bit de signo puede no coincidir con el de Rust.

Al portar el comprobador salieron fallos del de Rust, ya corregidos en los dos:

- `entero(lista)` devolvía la dirección de la lista y `decimal(estructura)` tiraba el compilador. Ahora son errores de compilación.
- Un método sin `este` (`func crear():`) tiraba el compilador, y uno cuyo primer parámetro no era el objeto lo recibía igual, fuera del tipo que fuera. Ahora es un error: «el método debe recibir el objeto como primer parámetro».
- En un `segun`, `caso modulo.Color.rojo:` no contaba como variante cubierta, y el `segun` daba «no cubre todas las variantes» aunque las cubriera.
- `lista[i] = []` y `diccionario[clave] = []` no sabían el tipo de la lista vacía; ahora toman el del contenedor, como ya pasaba con los campos.

Diferencia conocida: en el mensaje «se esperaba …, pero se encontró `1e+30`», un decimal con exponente se escribe distinto que en Rust (que pone todas sus cifras).

## Código máquina propio

`nativo.rau` convierte un programa ya compilado a WebAssembly, junto con el runtime, en un ejecutable para x86-64 que no necesita nada más: de Windows si la ruta acaba en `.exe`, si no de Linux.

```
R=crates/rau_wasm/runtime/rau_runtime.wasm
printf "runtime $R\nwasm ejemplos/hola.rau hola.wasm\nnativo hola.wasm $R hola\n" | rau compilador/rau.rau
chmod +x hola && ./hola
# En Windows (Git Bash; las rutas de las órdenes, en la forma de Windows):
printf "runtime $R\nwasm ejemplos/hola.rau hola.wasm\nnativo hola.wasm $R hola.exe\n" | rau compilador/rau.rau
./hola.exe
```

El de Windows es un PE escrito sin enlazador, con tres secciones: las importaciones de `kernel32.dll`, los datos y el código (aparte y sin escribir en él: en Windows ARM el x64 se traduce al vuelo, y escribir junto al código obliga a traducirlo otra vez; `inline` iba 7 veces más lento). Se carga en direcciones fijas, así que el código es el mismo que en Linux salvo las llamadas al sistema: donde allí hay `syscall`, aquí se llama a una función que hace lo mismo con `kernel32.dll` (`herramientas/sistema_windows_x64.asm`; se ensambla y se copia en `nativo.rau` con `node herramientas/sistema-windows.mjs`). A la consola escribe y lee en UTF-16 (los acentos salen bien sin cambiar la página de códigos) y de la entrada quita los `\r`.

Con el runtime de consola (`rau_runtime_sistema.wasm`) el ejecutable lee y escribe archivos y la entrada: así el propio compilador es un ejecutable, que se traduce a sí mismo igual byte a byte (`cargo test -p rau_interprete --test autoalojado el_compilador_en_codigo`).

Qué hace para ir rápido (cada cosa, comprobada programa a programa contra Node con `el_codigo_maquina`):

- los valores van en registros; las comparaciones que acaban en un salto se quedan en las banderas del procesador (también `leer de la memoria y comparar con una constante`, en una instrucción);
- las variables más usadas (sobre todo dentro de bucles) viven en un registro propio toda la función, y `x += k` se hace en ese registro; las temporales (todo lo que se hace con ellas ocurre en un tramo de código seguido) no pasan por la memoria, y si son copia de una variable con registro propio son esa variable mientras no cambie; las que siempre valen lo mismo o son copia de otra, no existen;
- los decimales van en registros de decimales (xmm): las cuentas, las temporales y las variables decimales más usadas, que tienen uno fijo (xmm10 a xmm15; se guardan alrededor de las llamadas);
- reconoce cómo escribe `generar.rau` las comprobaciones de desbordamiento y las cambia por la bandera de desbordamiento; la división y el resto de Rau entre una constante, por multiplicaciones y desplazamientos, y entre una variable, por `idiv` y un ajuste con saltos; `mínimo // -1`, por dos comparaciones; el índice de una lista, mirando primero si ya está entre 0 y su largo; `si error: salir`, por un salto condicional; y el contador de llamadas anidadas, por una instrucción;
- un parámetro que la función no cambia y que ya se comprobó que no es nulo (en un punto por el que se pasa siempre antes) no se vuelve a comprobar;
- contar y soltar referencias son una instrucción sobre la memoria (`add`/`cmp`/`sub dword [objeto], 1`); añadir al final de una lista (`rau_lista_push`) no llama al runtime si cabe; las direcciones (`a + b` o `datos + i × 8`, recortadas a 32 bits) son un `lea`; y las condiciones constantes desaparecen;
- la profundidad de las llamadas anidadas vive en un registro (r9) y no en la memoria: así una llamada no espera a que la anterior termine de escribirla (en `bench/fib`, un 35 % menos de tiempo);
- un mismo registro fijo sirve a varias variables si sus vidas no se pisan, y r10 y r11 también son registros fijos (sin guardarlos) de las variables que viven donde no hay llamadas; `x += b` comprobado se suma en el registro de x; y la división entre variables usa `div` de 32 bits si los dos números caben (mucho más rápida);
- los bucles `para … en rango` comparan al final de la vuelta y saltan directos al cuerpo (un salto menos por vuelta); el camino rápido de un índice de lista salta directo tras el error; las constantes decimales van en una tabla detrás del código (`addsd x, [constante]`) y quitar o cambiar el signo es una máscara (`andpd`/`xorpd`);
- en un bucle que no llama a nada ni escribe en la memoria (salvo en sus caminos de error), el campo de un objeto, el largo y los datos de una lista que no cambian se leen una vez antes de entrar (se reescribe el WebAssembly de la función antes de traducirla: `sacar_de_bucles`); en `bench/bandada`, un 13 % menos de instrucciones;
- dentro de un bucle, una llamada a una función pequeña del programa (hasta 200 instrucciones sin contar sus caminos de error, sin `return` ni recursión) se cambia por su cuerpo: los argumentos van a variables nuevas, el contexto es el mismo y sin la cuenta de profundidad (`copiar_en_linea`, antes de `sacar_de_bucles`); las variables que se escriben antes de leerlas en cada vuelta de un bucle no ocupan su registro fijo en todo el bucle, y una variable que se escribe una sola vez se comprueba que no es nula una sola vez; en `bench/juego`, un 12 % menos de instrucciones (`objetos`, un 3,8 %; `primos`, un 2,1 %); a cambio, traducir el compilador cuesta un 4 % más;
- del runtime solo van en el ejecutable las funciones a las que llega el programa (`funciones_vivas`: las que llama su código, las del arranque y las que llaman ellas): «hola» ocupa 44 KiB en vez de 151, y compilarlo y lanzarlo con `rau hola.rau` cuesta 7 ms en vez de 34;
- los 4 primeros argumentos de una llamada van en registros (rsi, rdi, rdx y rcx), colocados como un movimiento en paralelo; solo las funciones que llaman el arranque y el código del sistema siguen recibiéndolos por la pila (en `bench/fib`, un 11 % menos de tiempo);
- en los bucles que no llaman a nada, lo que no cambia sale fuera aunque el bucle escriba elementos de listas o campos (escrituras de 64 bits: no tocan la cabecera de ninguna lista; entonces solo no salen los campos), y las copias de algo que no cambia (`local.get X; local.set T`) cuentan como X en lo que viene detrás dentro de su bloque: en `bench/bandada`, un 21 % menos de instrucciones; en `criba`, un 12,6 %;
- el resto de Rau que solo se compara con cero (`n % d == 0`) no se ajusta al signo del divisor (da cero justo cuando lo da el resto hacia cero): `primos` y `memoria/paralelo`, un 17 % menos;
- el contexto (el parámetro 0 de todas las funciones del programa, siempre el mismo) vive en r14: una llamada entre funciones del programa no lo pasa, y la que recibe no lo guarda ni gasta en él un registro fijo; en las funciones que no llaman a otras del programa r14 es un registro fijo más (`CONTEXTO`); `bench/fib`, un 13 % menos de instrucciones;
- las cuentas con decimales cuyo resultado va a una variable con registro fijo se hacen en ese registro (`decimal_en_sitio`), y `a == 0.0` mira los bits; la variable de un `para i en rango(…)` es el contador mismo mientras no cambie (`copias_de_paso`); el producto comprobado se queda en su registro (`se_lee_en_el_tramo`): `pi`, un 43 % menos; `memoria/vectores`, un 31 %; `memoria/locales`, un 24 %;
- la mitad baja de una variable que se usa de dirección (`local.get x; i32.wrap_i64`) se recuerda en un registro mientras dure (`envolver`); los bucles sin llamadas llevan la cabecera abajo aunque no sean de contador (`cabecera_abajo`); lo que solo se usa en caminos de error pesa menos al repartir los registros fijos;
- dividir (o el resto de) una variable que nunca es negativa (los contadores de los bucles: `no_negativa`) por una constante no necesita los ajustes de signo, y `x % 2^k == 0` es un `test`: `bench/inline`, con lo anterior, un 38 % menos;
- soltar una referencia y apuntar un error no impiden sacar de un bucle el largo y los datos de una lista (`sueltan`); un contador global (`g += k`) es una sola instrucción sobre la memoria;
- las variables que nunca valen menos de 1 (`positiva`: constantes de 1 o más, ellas mismas u otras así más una constante que no es negativa, también si esa constante está en una variable) no comprueban dividir entre cero ni el mínimo entre -1; el índice de lista que nunca es negativo es la variable tal cual, con una sola comparación: `primos` y `memoria/paralelo`, un 21 % menos de instrucciones; `bandada`, un 11 %;
- en las funciones pequeñas del programa el resultado va en rax desde cada `devolver` (`resultado_en_rax`): ni se pone a cero al entrar, ni se guarda, ni se vuelve a leer: `fib`, un 10 % menos;
- `memory.copy` copia de 8 en 8 bytes (antes, de uno en uno con `rep movsb`);
- al copiar en el sitio una función que puede fallar, sus salidas por error van directas a donde iría la comprobación de error de detrás de la llamada, que sobra (`salidas_de_error`), y su resultado ya no se pone a cero: `bench/juego`, un 9 % menos;
- el análisis de signos también sigue los productos por constantes, `otra + k` con k >= 1 (no vale menos de 1 si la otra no es negativa) y los enteros que pasan a decimal: dividir entre `2 * i + 1` (como decimal) no comprueba el cero: `bench/pi`, un 19 % menos; las variables de cada vuelta cuentan la mitad al repartir los registros fijos (`criba`, un 2 % menos); y en `add`, `or`, `and` y `xor` la cuenta se hace en el registro del operando que ya está en uno;
- los caminos de error no rompen el código de alrededor: se entra en ellos con todo como estaba y no se vuelve.
- las multiplicaciones y divisiones de decimales que valen siempre lo mismo también salen de los bucles (`vel * dt`), y los `para … en rango(K)` con K constante múltiplo de 4, cuerpo corto sin llamadas ni salidas y sin usar el contador hacen cuatro cuerpos por vuelta, 8 o 16 si es muy corto (`desenrollar`); y las parejas de decimales que cambian juntas en un bucle (`x = x + dx; y = y + dy`, con dx y dy que no cambian, variables o constantes) van en un solo registro, una en cada mitad, y cada par de sentencias es una instrucción (`addpd`, `subpd`, `mulpd`, `divpd`; `buscar_parejas`): `memoria/vectores`, un 87 % menos de instrucciones (lo mismo que Rust);
- los bucles con comprobaciones que no cambian en ellos (`xs[i]` en un bucle de j: el índice y el largo son de fuera) se pelan: la primera vuelta va delante, entera, y en el bucle quedan las demás sin esas comprobaciones (`pelar`; las variables de una vuelta de la copia son otras, para que cada una se siga escribiendo una sola vez); las constantes decimales con las que se compara en un bucle se cargan en un registro al entrar (`constantes_de_bucles`): `bench/bandada`, un 22 % menos de instrucciones;
- el último parámetro de una función que en todas las llamadas recibe la misma constante es esa constante (`parametros_constantes`; no en programas muy grandes, donde mirar todo cuesta más), y las cotas también siguen productos y sumas de dos variables con cota o constantes: en `pi(5000000)` el bucle tiene límite y `2 * i + 1` no comprueba el desbordamiento: `bench/pi`, un 17 % menos;
- un decimal leído de la memoria que va a una temporal y, más abajo, a `x = t op b` (x con registro fijo, sin usarse entre medias ni saltos salvo `si` fríos) se lee directo al registro de x (`leer_decimal_a`): `dx = xs[j] - xi` sin `movapd`; y `k * i + c` sin comprobar (k de 2, 3, 4, 5, 8 o 9) es un `lea` (`sumar_al_producto`): `bench/bandada`, un 8 % menos; `bench/pi`, un 10 %;
- los `para i en rango(K)` con K constante y par (o el último parámetro, si siempre vale lo mismo) y un cuerpo corto que usa i hacen dos cuerpos por vuelta, el segundo con i + 1, y el contador sube de 2 en 2 (`desenrollar_contador`; las cotas aceptan pasos de más de 1 si del principio al límite hay pasos enteros); `x = y + k` entre registros fijos es un `lea`: `bench/pi`, un 11 % menos.
- `largo(texto)` no llama al runtime si el texto es corto (hasta 4 bytes, sin bytes de más de 127): el largo es el de sus bytes, y soltarlo es restar 1 a su cuenta (`llamada_largo_texto`; si no, la llamada de siempre): `memoria/campos`, un 53 % menos; y al entrar en un `block` sigue el mismo tramo de código para las temporales (todo sigue donde estaba; se corta en su final): `juego`, un 6 % menos; `criba`, un 2 %;
- un campo que se acaba de leer no se vuelve a leer de la memoria poco después en el mismo tramo (`releer_cerca`, a 24 instrucciones como mucho: más lejos, el valor ocupa un registro demasiado tiempo), si entre medias nada escribe en la memoria, el objeto ni el valor: `si b.x < 0 o b.x > 1000` lee b.x una vez (`juego`, un 2 % menos);
- las sumas, restas y productos que no pueden desbordar no se comprueban (`no_desborda`): restar dos que no son negativos nunca desborda, y de las que no son negativas se sabe lo más que valen si son el contador de un `para … en rango(K)` con K constante, una copia suya o eso más una constante (`cotas`, que se calcula solo si hace falta): `memoria/listas_cortas`, un 18 % menos;
- `i64.load; local.set x` con x en un registro fijo lee directo a su registro, y `set T; get T; set x` (T de paso) es `set x`: `bench/objetos`, otro 15 % menos; `juego`, un 4 %; el compilador compilándose a sí mismo, un 0,9 %;
- antes de traducir cada función se quitan las variables de paso (`quitar_escrituras_muertas`): `set T; get T` justo antes de un salto (el salto va con la comparación, sin `setcc`), `CONST; set T; …; get T` (la lectura pasa a ser la constante) y las escrituras que nada lee (las copias de argumentos que `propagar_copias` deja sin lecturas); `devolver a + b` deja la suma en rax sin pasar por la pila: `fib`, un 4 % menos; el compilador compilándose a sí mismo, un 2 % menos.
- lo comprobado «no es nulo» dentro de un `block` al que aún no salta nada vale también detrás de él (lo de una función copiada en el sitio vale para el resto de la vuelta): `juego`, un 4 % menos; la suma y el producto de dos variables que no son negativas tampoco lo son (`j = i * i; j += i`: índices sin ajuste de signo): `criba`, un 4 % menos; `x * k` con x en un registro es `imul r, x, k` sin copiarla antes (`pi`, un 8 % menos), y el resto por una constante de una variable que no es negativa la lee de su registro (`inline`, un 4 % menos).
- el resultado de una función con varios `devolver` copiada en el sitio va en rax hasta donde se lee (`resultados_de_bloque`, como `resultado_en_rax` pero para un bloque): `juego`, un 2 % menos; en los bucles pequeños sin llamadas, una variable que se escribe una vez con una cuenta pura de cosas que no cambian (el índice de `xs[i]` dentro de un bucle de j, y con él su dirección y lo que se lee ahí) sale fuera (`sacar_puras`): `bandada`, un 3 % menos. A cambio, el compilador tarda un 2 % más en compilarse a sí mismo. Y un error de antes: `local.get x; i64.const k; local.set y` se tomaba por una copia de x.

`sh herramientas/medir-nativo.sh` cuenta las instrucciones de cada benchmark de `bench/` traducido a código máquina y falla si alguno empeora más de un 2 % respecto a `bench/nativo-base.txt` (con `--guardar`, las de ahora pasan a ser la base).

En el optimizador (en Rau y en Rust), una lista literal que no sale de su función (`l = [a, b, c]`, siempre del mismo largo, y solo `l[k]` con k constante dentro de la lista) pasa a ser una variable por elemento, como ya los objetos: `memoria/listas_cortas`, de 274 a 22 millones de instrucciones (más rápido que Rust).

Y antes, al generar el WebAssembly (en Rau y en Rust): una variable que solo se escribe con `v.campo…` o `lista[i]` y solo se usa dentro de un bucle también es prestada si mientras dura el bucle nada puede soltar lo que lee (ni el cuerpo ni las funciones a las que llama quitan o cambian elementos o campos contados, y de donde sale no se escribe en el bucle; `prestadas_de_campos`): `e = enemigos[i]; n = e.nombre` no cuentan ni sueltan nada (`memoria/campos`, de 357 a 251 millones de instrucciones; el compilador compilándose a sí mismo, un 0,6 % menos). Si se usa también fuera de todo bucle, vale para la función entera cuando ni ella ni las funciones a las que llama quitan ni cambian nada contado y de donde sale no cambia hasta el final (un parámetro que no se escribe, una variable escrita una vez fuera de todo bucle, la variable de un `para x en lista` cuya lista es de esas o se guarda una sola vez, o un texto literal): `n = ""; para p en ps: n = p.nombre` (`bench/objetos`, un 53 % menos).

Y antes, al generar el WebAssembly: la variable de un `para x en lista` es prestada (no cuenta una referencia ni suelta la anterior en cada vuelta) si ni el cuerpo ni las funciones a las que llama pueden quitar elementos de una lista o de un diccionario, y un parámetro contado que la función no cambia también (quien llama no cuenta la referencia y la función no lo suelta): `bench/objetos`, un 33 % menos de instrucciones, y `bench/juego`, un 19 % (con lo demás de esa tanda, de 204 a 112 y de 200 a 109 millones); una lista literal (`[a, b, c]`) se crea con sitio para todos y cada elemento va directo a su ranura, con el largo al final (`memoria/listas_cortas`, un 8,5 % menos); un `si` o un `mientras` cuya condición lleva `y` u `o` salta con cada lado por su cuenta, en vez de guardar la condición en una variable (en `bench/juego`, un 18 % menos de instrucciones; el compilador se traduce a sí mismo con un 11 % menos); una variable de tipo simple que es operando de una operación se usa tal cual, sin copiarla; y las funciones pequeñas se copian en el sitio de la llamada también cuando la llamada va dentro de una operación (`total += cuadrado(i % 1000)`). En el runtime (`nucleo.rau`), las condiciones con `y` y `o` son saltos, las constantes de una dirección van en el desplazamiento de la instrucción, y las funciones pequeñas (hasta 32 nodos, con su `devolver` al final) se copian en el sitio de cada llamada (el runtime pasa de 58 a 79 KiB); `largo` de un texto cuenta los caracteres de 8 en 8 bytes, y el texto que sale de concatenar tiene sitio para lo que casi siempre se le añade detrás (`"Puntos: {p} vidas: {v}"` crece en el sitio): `memoria/marcador`, un 20 % menos; crear una lista corta es una sola función, con el camino rápido de reservar dentro, y el bucle que suelta sus elementos va aparte (las funciones `…_aparte` no se copian en el sitio): `memoria/listas_cortas`, de 386 a 274 millones de instrucciones; los números se escriben de dos en dos cifras con una tabla; y una lista cuyos datos son el último bloque repartido crece ahí mismo, sin copiarlos (en `bench/criba`, de 140 a 85 ms).

El archivo explica cómo es el código que genera y qué le falta.

Tiempos (ms, el mejor de 7, en una máquina con bastante ruido; el JIT y Node incluyen compilar y arrancar):

| | Ejecutable propio | JIT de Cranelift | Node (WebAssembly) |
| --- | --- | --- | --- |
| El compilador compilándose a sí mismo (a WebAssembly, el runtime de consola y a código máquina) | 566 | 1423 | |
| `bench/juego` | 19 | 28 | 66 |
| `bench/fib` | 21 | 28 | 73 |
| `bench/primos` | 18 | 20 | 81 |
| `bench/criba` | 88 | 122 | 219 |
| `bench/inline` | 103 | 155 | 708 |
| `bench/bandada` (decimales) | 40 | 41 | 84 |
| `bench/memoria/dic` | 80 | 114 | 99 |
| `bench/memoria/listas_cortas` | 29 | 46 | 79 |
| `bench/memoria/oleadas` | 43 | 34 | 89 |
| `bench/objetos` | 21 | 22 | 61 |
| `bench/textos` | 18 | 18 | 50 |

Como el ruido es mucho, la medida fiable son las instrucciones que ejecuta cada uno (millones, con `valgrind --tool=callgrind`). Dividir de 32 bits añade alguna instrucción (en `primos`) pero tarda mucho menos.

| | Al empezar | Primera tanda | Segunda | Ahora |
| --- | --- | --- | --- | --- |
| `bench/inline` | 3600 | 2000 | 2000 | 1150 |
| `bench/bandada` | 1028 | 718 | 640 | 303 |
| `bench/primos` | 345 | 194 | 193 | 132 |
| `bench/criba` | 650 | 594 | 536 | 269 |
| `bench/textos` | 436 | 384 | 330 | 303 |
| `bench/memoria/oleadas` | 781 | 707 | 609 | 500 |
| `bench/memoria/dic` | 1315 | 1262 | 1085 | 1010 |
| `bench/memoria/listas_cortas` | 616 | 586 | 428 | 274 |
| `bench/juego` | 304 | | | 109 |
| `bench/objetos` | 288 | 276 | 212 | 212 |
| `bench/fib` | 236 | 225 | 225 | 225 |

El compilador compilándose a sí mismo ejecuta ahora 4931 millones de instrucciones (5597 en la tanda anterior, con más trabajo: el runtime es más grande).

Ahora el ejecutable propio va más rápido que el JIT, o igual, en todo salvo `oleadas` (crear y soltar muchos objetos: allí manda el runtime, y el del JIT está escrito en Rust).
