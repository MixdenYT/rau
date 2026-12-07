# Benchmarks

Programas equivalentes en Rau y Python: recursión (`fib`), bucles con llamadas (`primos`), aritmética decimal (`pi`), textos (`textos`), listas (`criba`), una estructura con listas como las de un juego (`bandada`), una lista de objetos con textos (`objetos`), un bucle de juego con métodos pequeños (`juego`) y llamadas a funciones pequeñas que el optimizador sustituye por su cuerpo (`inline.rau`, solo en Rau).

```bash
cargo build --release
python3 bench/correr.py '[["python3",["python3"]],["rau",["./target/release/rau"]]]'
```

El script se queda con el mejor de 5 intentos (variable `INTENTOS`) y comprueba que las salidas coinciden.

## Memoria

`bench/memoria/` mide lo que más pesa en un juego: objetos y textos que viven un instante, listas cortas, oleadas de objetos y diccionarios. `bench/memoria/medir.sh` ejecuta cada programa con el JIT y en WebAssembly (hace falta Node) y se queda con el mejor de 3.

## Contra Rust

`bench/rust/` tiene cada benchmark escrito en Rust como lo escribiría alguien de Rust (estructuras por valor, `&str` prestados, `Vec`, `HashMap` de la biblioteca estándar; `paralelo` en un solo hilo, como el ejecutable de Rau hoy). `bench/contra-rust.sh` traduce los de Rau a código máquina (`compilador/nativo.rau`), compila los de Rust con `rustc -C opt-level=3` tal cual y con `-C overflow-checks=on` (Rau comprueba cada suma y cada producto), comprueba que los tres escriben lo mismo y da el mejor de 7 (con `--instrucciones`, también las instrucciones con callgrind).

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

### En tiempo (7 dic 2026)

Medido el 7 dic 2026 en Linux x86-64 (Xeon, rustc 1.100, el mejor de 15, en ms), con el arranque incluido (un ejecutable de Rau arranca en unos 0,5 ms; uno de Rust, en 1,6):

| | Rau | Rust | Rust con comprobaciones | Rau / Rust | Rau / Rust con comprobaciones |
|---|---:|---:|---:|---:|---:|
| `bandada` | 16,4 | 13,8 | 11,6 | 1,19× | 1,41× |
| `criba` | 41,0 | 28,1 | 30,1 | 1,46× | 1,36× |
| `fib` | 11,7 | 8,2 | 13,2 | 1,44× | 0,89× |
| `inline` | 72,8 | 47,4 | 77,7 | 1,54× | 0,94× |
| `juego` | 8,2 | 4,2 | 6,5 | 1,95× | 1,26× |
| `objetos` | 4,0 | 4,5 | 4,5 | 0,89× | 0,89× |
| `pi` | 7,3 | 8,2 | 8,1 | 0,89× | 0,90× |
| `primos` | 15,3 | 15,8 | 15,8 | 0,97× | 0,97× |
| `textos` | 24,1 | 23,8 | 23,5 | 1,01× | 1,03× |
| `memoria/campos` | 9,5 | 7,0 | 10,8 | 1,36× | 0,88× |
| `memoria/dic` | 82,1 | 77,4 | 75,6 | 1,06× | 1,09× |
| `memoria/listas_cortas` | 2,4 | 4,6 | 5,1 | 0,53× | 0,47× |
| `memoria/locales` | 15,6 | 16,8 | 16,6 | 0,93× | 0,94× |
| `memoria/marcador` | 82,0 | 67,0 | 70,0 | 1,22× | 1,17× |
| `memoria/oleadas` | 37,0 | 55,4 | 54,0 | 0,67× | 0,69× |
| `memoria/paralelo` | 218,6 | 203,4 | 219,7 | 1,07× | 0,99× |
| `memoria/vectores` | 4,6 | 5,1 | 5,1 | 0,90× | 0,90× |

Media geométrica del tiempo: **0,96× frente a Rust con las mismas comprobaciones** que hace Rau (desbordamiento de cada suma y cada producto): Rau va un 4 % más rápido. Frente a Rust tal cual, que deja que las cuentas den la vuelta sin avisar, 1,07× (un 7 % más lento); a mediados de noviembre eran 1,20×. En instrucciones, 1,29×.

Lo que lo movió desde 1,20×:

- **Los errores salen del camino.** El código de cada error (desbordamiento, índice fuera, sin valor) se escribe al final de la función, no en medio: el camino normal va seguido.
- **Saltos alineados.** En los Intel con el arreglo del «JCC erratum», un salto que cruza una frontera de 32 bytes va casi el doble de lento: se rellenan con `nop` (`inline` pasó de 137 ms a 73).
- **Los errores acaban el programa desde donde están.** Como no se pueden capturar, una función del programa salta del error al final del programa; tras llamar a una función ya no se mira si dejó un error.
- **La salida temprana va antes de montar el marco.** `si n < 2: devolver n` compara y vuelve sin guardar registros ni reservar pila (`fib`: de 17 ms a 12).

Donde Rust sigue por delante: guarda las estructuras por valor (`juego`), desenrolla y vectoriza bucles (`inline`, `criba`) y convierte la segunda llamada recursiva en un bucle (`fib`).

### En Windows

`bench/contra-rust.sh` también va en Git Bash, con ejecutables `.exe` (`RAU` es el `rau` que se usa y
`RUST_TARGET`, el objetivo de rustc):

    RAU=target/x86_64-pc-windows-msvc/release/rau.exe RUST_TARGET=x86_64-pc-windows-msvc sh bench/contra-rust.sh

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

## Sin ruido

Los tiempos de reloj bailan en una máquina compartida (otros procesos, frecuencia, caché fría) y en los programas
de pocos milisegundos pesa más el arranque que el trabajo. `herramientas/medir-sin-ruido.py` compara Rau con Rust
de dos formas:

- `--ciclos`: callgrind con la caché simulada; ciclos estimados = instrucciones + 10 × fallos de L1 + 100 × fallos
  de la última caché. **Determinista** (dos ejecuciones dan lo mismo al ciclo) y, a diferencia de contar solo
  instrucciones, ve la memoria (`criba`).
- por defecto, tiempo de CPU: contador `task-clock` de Linux (al nanosegundo; si no se puede abrir, `wait4`), un
  núcleo fijo, 2 de calentamiento y `VECES` (21) medidas; se da el mínimo (el ruido solo suma), la mediana y su
  dispersión, y se resta el arranque de un programa vacío de cada lenguaje. Reduce el ruido pero no lo quita: por
  debajo de ~5 ms (`juego`, `listas_cortas`) aún varía entre ejecuciones.

    python3 herramientas/medir-sin-ruido.py --ciclos          # todos, deterministas
    python3 herramientas/medir-sin-ruido.py --ciclos fib criba
    VECES=41 python3 herramientas/medir-sin-ruido.py          # tiempo de CPU

Ciclos estimados Rau/Rust (la última medida): bandada 1,19× (antes 1,67×), criba 1,97×, fib 2,27×, inline 1,83×, juego 1,92×,
objetos 1,84×, pi 1,12× (antes 1,68×), primos 1,13×, textos 0,82×, campos 1,24×, dic 1,02×, listas_cortas 2,04×, locales 1,66×,
marcador 0,95×, oleadas 0,66×, paralelo 0,83×, vectores 0,89× (antes 6,55×). Media geométrica: 1,28×.

Ojo: los ciclos estimados no ven la latencia (lo que una instrucción espera a la anterior). En `vectores` el
tiempo de CPU ya era casi el de Rust (1,06×) con 6,55× en ciclos estimados.
