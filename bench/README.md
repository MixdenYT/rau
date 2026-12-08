# Benchmarks

Programas de prueba en Rau: recursión (`fib`), bucles con llamadas (`primos`), aritmética decimal (`pi`), textos (`textos`), listas (`criba`), una estructura con listas como las de un juego (`bandada`), una lista de objetos con textos (`objetos`), un bucle de juego con métodos pequeños (`juego`) y llamadas a funciones pequeñas que el optimizador sustituye por su cuerpo (`inline`).

`rau programa.rau` compila el programa a código máquina y lo ejecuta. Los archivos `bench/rust/*.rs` no son parte del lenguaje: son los mismos programas en Rust, para comparar con [`contra-rust.sh`](#contra-rust).

## Memoria

`bench/memoria/` mide lo que más pesa en un juego: objetos y textos que viven un instante, listas cortas, oleadas de objetos y diccionarios. `bench/memoria/medir.sh` ejecuta cada programa en código máquina y en WebAssembly (hace falta Node) y se queda con el mejor de 3.

## Contra Rust

`bench/rust/` tiene cada benchmark escrito en Rust como lo escribiría alguien de Rust (estructuras por valor, `&str` prestados, `Vec`, `HashMap` de la biblioteca estándar; `paralelo` en un solo hilo, como el ejecutable de Rau hoy). `bench/contra-rust.sh` traduce los de Rau a código máquina (`compilador/nativo.rau`), compila los de Rust con `rustc -C opt-level=3` tal cual y con `-C overflow-checks=on` (Rau comprueba cada suma y cada producto), comprueba que los tres escriben lo mismo y da el mejor de 7 (con `--instrucciones`, también las instrucciones con callgrind). Usa la `rau` de `RAU` o `target/rau-propio/rau` (`sh herramientas/construir.sh`); `rustc` solo hace falta para esta comparación.

Medido el 17 nov 2026 (Linux x86-64, rustc 1.97, el mejor de 15). La máquina tiene mucho ruido: por debajo de ~20 ms pesa sobre todo el arranque y los tiempos bailan un 20 %; las instrucciones (callgrind) son la medida fiable.

| | Rau (ms) | Rust | Rust con comprobaciones | Rau / Rust | Instrucciones, Rau / Rust |
| --- | --- | --- | --- | --- | --- |
| `fib` | 18 | 8 | 11 | 2,2× | 2,3× |
| `primos` | 15 | 15 | 15 | 1,0× | 1,1× |
| `pi` | 6 | 7 | 7 | 0,9× | 1,1× |
| `textos` | 21 | 20 | 22 | 1,1× | 0,8× |
| `criba` | 70 | 28 | 27 | 2,5× | 1,8× |
| `bandada` | 17 | 13 | 11 | 1,3× | 1,2× |
| `objetos` | 3 | 4 | 4 | 0,8× | 2,6× |
| `juego` | 11 | 5 | 6 | 2,2× | 2,0× |
| `inline` | 56 | 46 | 63 | 1,2× | 1,8× |
| `memoria/dic` | 63 | 67 | 65 | 0,9× | 1,0× |
| `memoria/listas_cortas` | 2 | 4 | 5 | 0,5× | 2,3× |
| `memoria/locales` | 13 | 15 | 15 | 0,9× | 1,7× |
| `memoria/marcador` | 61 | 52 | 62 | 1,2× | 0,9× |
| `memoria/oleadas` | 35 | 43 | 36 | 0,8× | 0,7× |
| `memoria/paralelo` | 219 | 207 | 220 | 1,1× | 0,8× |
| `memoria/vectores` | 4 | 5 | 5 | 0,8× | 1,0× |
| `memoria/campos` | 9 | 6 | 7 | 1,5× | 1,4× |

Media geométrica de las instrucciones: Rau ejecuta 1,32× las de Rust (1,23× contra Rust con comprobaciones de desbordamiento); al hacer la primera comparación eran 3,0×. Con las variables prestadas de campos, `objetos` pasó de 6,6× a 2,6×; sacando de los bucles las cuentas de decimales que no cambian y desenrollando los bucles cortos de vueltas fijas, `vectores` de 7,5× a 1,0×: x e y van juntas en un registro y se suman con una instrucción (`addpd`, como Rust), y el bucle hace 16 vueltas en cada una (en tiempo ya iban parejos: la suma de decimales tarda 4 ciclos y cada vuelta espera a la anterior). Donde más se aleja es donde Rust no reserva memoria (estructuras por valor en `juego`, `vectores`), en las comprobaciones que Rau hace siempre (desbordamiento, profundidad de las llamadas y errores en `fib`) y en las listas con comprobación de índice (`criba`). Con textos, diccionarios, divisiones y objetos que se crean y se sueltan, Rau va igual o mejor.

### En tiempo (8 dic 2026)

Medido el 8 dic 2026 en Linux x86-64 (Xeon, rustc 1.100, el mejor de 15, en ms), con el arranque incluido (un ejecutable de Rau arranca en unos 0,5 ms; uno de Rust, en 1,6):

| | Rau | Rust | Rust con comprobaciones | Rau / Rust | Rau / Rust con comprobaciones |
|---|---:|---:|---:|---:|---:|
| `bandada` | 14,4 | 16,6 | 13,1 | 0,87× | 1,10× |
| `criba` | 34,9 | 34,7 | 38,5 | 1,01× | 0,91× |
| `fib` | 11,6 | 9,3 | 13,5 | 1,25× | 0,86× |
| `inline` | 58,3 | 55,2 | 91,1 | 1,06× | 0,64× |
| `juego` | 6,2 | 5,8 | 8,1 | 1,07× | 0,77× |
| `objetos` | 4,7 | 5,9 | 6,0 | 0,80× | 0,78× |
| `pi` | 8,1 | 9,1 | 8,6 | 0,89× | 0,94× |
| `primos` | 16,6 | 17,3 | 17,5 | 0,96× | 0,95× |
| `textos` | 19,7 | 24,0 | 24,1 | 0,82× | 0,82× |
| `memoria/campos` | 8,8 | 8,5 | 11,0 | 1,04× | 0,80× |
| `memoria/dic` | 92,2 | 123,4 | 125,4 | 0,75× | 0,74× |
| `memoria/listas_cortas` | 2,3 | 5,2 | 6,0 | 0,44× | 0,38× |
| `memoria/locales` | 16,2 | 17,4 | 17,2 | 0,93× | 0,94× |
| `memoria/marcador` | 36,9 | 72,6 | 69,3 | 0,51× | 0,53× |
| `memoria/oleadas` | 36,6 | 62,4 | 58,9 | 0,59× | 0,62× |
| `memoria/paralelo` | 238,7 | 220,6 | 236,6 | 1,08× | 1,01× |
| `memoria/vectores` | 5,1 | 6,5 | 6,3 | 0,78× | 0,81× |

Media geométrica del tiempo: **0,85× frente a Rust tal cual** (`rustc -C opt-level=3`, que deja que las cuentas den la vuelta sin avisar): Rau va un 15 % más rápido, y eso comprobando cada suma, cada producto y cada índice. Frente a Rust **con las mismas comprobaciones** de desbordamiento, 0,78× (un 22 % más rápido). A mediados de noviembre eran 1,20× frente a Rust tal cual, y el 7 de diciembre 0,95×. En instrucciones sigue ejecutando más, 1,15×: la ventaja sale del arranque, de la memoria (reservar y soltar objetos) y de que el camino normal de cada bucle va seguido. Las medidas bailan unos puntos de una tanda a otra (`juego` entre 5,3 y 6,2 ms, `criba` entre 35 y 48, `fib` entre 11,4 y 13,5).

Lo último (del 7 al 8 de diciembre, de 0,95× a 0,85×):

- **Los números van directos al texto.** `"Puntos: {n}"` ya no hace un texto para el número y otro para unirlo: las cifras se escriben detrás del texto que se está formando, los literales se añaden sin contar referencias, y `largo` de un texto ASCII mira 8 bytes cada vez (`memoria/marcador`: de 1053 a 554 millones de instrucciones, de 78 ms a 37; Rust, 72).
- **`si c: x += 1` no salta.** Contar los que cumplen algo es `cmp c, 1; sbb x, -1`: sin salto que adivinar (`criba`: de 1,12× a 1,0×).
- **La salida temprana se mira antes de llamar.** Quien llama a una función que empieza por `si n < 2: devolver n` comprueba la condición en el sitio y, si se cumple, no llama (`fib`: la mitad de las llamadas; de 1,44× a 1,25×, y 0,86× frente a Rust con comprobaciones).

Lo que lo movió desde 1,20×:

- **Las listas que crecen en un bucle llevan el largo, la capacidad y los datos en registros.** `lista.agregar(x)` dentro de un bucle escribe el elemento y suma uno sin pasar por memoria; solo se vuelve a leer tras una llamada.
- **Los bucles que miran si la vuelta es par se parten en dos.** `si i % 2 == 0` con `i` contando desde una constante par: una mitad del bucle para las pares y otra para las impares, sin la división ni el salto (`inline`: de 73 ms a 48).
- **`x < 0 o x > K` es una comparación sin signo, y la distancia `|a - b|`, dos `cmov` y una resta** con una sola comprobación de desbordamiento, sin salto impredecible (`juego`: de 8,2 ms a 5).
- **Codificaciones cortas**: constantes y desplazamientos de un byte, saltos atrás cortos, `lea` para sumar constantes, `test` para `% 2^k == 0`, y los campos se cargan directamente en el registro de destino de la suma.

- **Los errores salen del camino.** El código de cada error (desbordamiento, índice fuera, sin valor) se escribe al final de la función, no en medio: el camino normal va seguido.
- **Saltos alineados.** En los Intel con el arreglo del «JCC erratum», un salto que cruza una frontera de 32 bytes va casi el doble de lento: se rellenan con `nop` (`inline` pasó de 137 ms a 73).
- **Los errores acaban el programa desde donde están.** Como no se pueden capturar, una función del programa salta del error al final del programa; tras llamar a una función ya no se mira si dejó un error.
- **La salida temprana va antes de montar el marco.** `si n < 2: devolver n` compara y vuelve sin guardar registros ni reservar pila (`fib`: de 17 ms a 12).

Donde Rust sigue por delante: guarda las estructuras por valor (`juego`), desenrolla y vectoriza bucles (`inline`, `criba`) y convierte la segunda llamada recursiva en un bucle (`fib`); en todos ellos, con las comprobaciones de desbordamiento puestas (lo que Rau hace siempre), Rust queda por detrás.

### En Windows

`bench/contra-rust.sh` también va en Git Bash, con ejecutables `.exe` (`RAU` es el `rau` que se usa y
`RUST_TARGET`, el objetivo de rustc):

    RAU=ruta/a/rau.exe RUST_TARGET=x86_64-pc-windows-msvc sh bench/contra-rust.sh

Medido el 19 nov 2026 (hasta la vigésima tanda) en Windows 11 ARM64 (Snapdragon X Plus), los dos en x64 emulado (Prism), el mejor de 7, en ms.
Unos 70 ms de cada medida son el arranque de un proceso emulado, así que los programas cortos salen parejos:

| | Rau | Rust | Rust con comprobaciones | Rau / Rust |
| --- | --- | --- | --- | --- |
| `bandada` | 85 | 85 | 85 | 1,0× |
| `criba` | 140 | 98 | 100 | 1,4× |
| `fib` | 91 | 82 | 90 | 1,1× |
| `inline` | 177 | 108 | 151 | 1,6× |
| `juego` | 84 | 78 | 78 | 1,1× |
| `objetos` | 75 | 77 | 77 | 1,0× |
| `pi` | 77 | 83 | 80 | 0,9× |
| `primos` | 85 | 80 | 81 | 1,1× |
| `textos` | 92 | 151 | 149 | 0,6× |
| `memoria/campos` | 79 | 78 | 79 | 1,0× |
| `memoria/dic` | 150 | 244 | 241 | 0,6× |
| `memoria/listas_cortas` | 69 | 76 | 77 | 0,9× |
| `memoria/locales` | 85 | 87 | 87 | 1,0× |
| `memoria/marcador` | 148 | 212 | 213 | 0,7× |
| `memoria/oleadas` | 107 | 248 | 248 | 0,4× |
| `memoria/paralelo` | 282 | 210 | 221 | 1,3× |
| `memoria/vectores` | 74 | 76 | 77 | 1,0× |

### ARM64

Con `ORDEN=arm64` (y sin `RUST_TARGET`), Rau en ARM64 nativo (`compilador/arm64.rau`) contra Rust ARM64:

    RAU=target/x86_64-pc-windows-msvc/release/rau.exe ORDEN=arm64 sh bench/contra-rust.sh

La primera versión (19 nov 2026, sin optimizar todavía): `objetos`, `textos`, `listas_cortas`, `vectores` 0,9×; `pi`,
`oleadas` 1,0×; `locales` 1,1×; `primos`, `dic`, `marcador` 1,2×; `juego` 1,3×; `fib`, `campos` 1,5×; `bandada`,
`criba` 1,6×; `inline` 2,6×; `paralelo` 3,2×.

Con las optimizaciones de ARM64 (comprobaciones de desbordamiento con banderas, registros repartidos por intervalos de
vida, división y resto de Rau con `udiv`/número mágico/`and`, `ccmp`, bucles con la condición abajo, cuentas e
índices que no pueden salirse sin comprobar, la profundidad de las llamadas en un registro, los errores al final de
cada función, constantes sin escribir hasta que hacen falta, una tabla de constantes y el largo de una lista en un registro en los
bucles que la llenan), el mejor de 11 en ms (unos
60 ms son el arranque del proceso; en `paralelo`, Rust con comprobaciones de desbordamiento tarda 173):

| | Rau | Rust | Rau / Rust |
| --- | --- | --- | --- |
| `bandada` | 75 | 76 | 1,0× |
| `criba` | 86 | 84 | 1,0× |
| `fib` | 75 | 70 | 1,1× |
| `inline` | 136 | 122 | 1,1× |
| `juego` | 68 | 66 | 1,0× |
| `objetos` | 65 | 70 | 0,9× |
| `pi` | 65 | 67 | 1,0× |
| `primos` | 67 | 67 | 1,0× |
| `textos` | 76 | 93 | 0,8× |
| `memoria/campos` | 67 | 69 | 1,0× |
| `memoria/dic` | 135 | 133 | 1,0× |
| `memoria/listas_cortas` | 63 | 71 | 0,9× |
| `memoria/locales` | 76 | 77 | 1,0× |
| `memoria/marcador` | 122 | 119 | 1,0× |
| `memoria/oleadas` | 94 | 119 | 0,8× |
| `memoria/paralelo` | 145 | 148 | 1,0× |
| `memoria/vectores` | 65 | 67 | 1,0× |
