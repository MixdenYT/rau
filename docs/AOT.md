# ¿Ejecutables nativos ya compilados (AOT)? Estudio

> **Documento histórico.** Se escribió cuando Rau tenía un JIT en Rust (Cranelift) y `rau compilar` empaquetaba ese JIT con el programa. Aquella implementación se retiró: hoy todo está escrito en Rau y `rau compilar` genera el código máquina directamente ([`NATIVO.md`](NATIVO.md)), sin enlazador. Se conserva por las medidas y el razonamiento.

**Conclusión:** por ahora no. Un ejecutable AOT ahorraría entre 0,4 y 2,5 ms al arrancar en los programas de ejemplo. A cambio, compilar con `rau compilar` exigiría un enlazador (linker) en el ordenador de cada usuario y tres runtimes precompilados, uno por sistema operativo. Si aparecen programas de miles de líneas, el JIT puede compilar perezosamente antes de llegar a eso.

## Qué hace hoy `rau compilar`

Copia el propio ejecutable `rau` (unos 10 MB, con Cranelift dentro) y le añade al final el código fuente del programa y de sus módulos. Al arrancar, el ejecutable:

1. lee esa cola;
2. comprueba el programa;
3. genera el código máquina con el JIT;
4. lo ejecuta.

Un ejecutable AOT (con `cranelift-object`) se saltaría los pasos 1 a 3.

## Cuánto cuesta arrancar

Para separar las fases, `rau --tiempo` ahora muestra tres tiempos: comprobar, generar el código máquina y ejecutar. Mejor tiempo de 9 ejecuciones, en la misma máquina que [`LLVM.md`](LLVM.md) (Xeon a 2,1 GHz, con mucho ruido):

| Programa | Líneas | Comprobar | Código máquina |
|---|---|---|---|
| vacío (`pasar`) | 1 | 0,04 ms | 0,37 ms |
| `fib` | 6 | 0,08 ms | 0,66 ms |
| `pi` | 9 | 0,08 ms | 0,64 ms |
| `primos` | 15 | 0,10 ms | 0,92 ms |
| `criba` | 18 | 0,15 ms | 1,18 ms |
| `ejemplos/estructuras.rau` | 45 | 0,16 ms | 2,3 ms |
| 100 funciones generadas | 500 | 0,9 ms | 11 ms |
| 1 000 funciones generadas | 5 000 | 9,5 ms | 101 ms |

El coste crece de forma lineal, unos 20 µs por línea, más 0,37 ms fijos (preparar Cranelift y declarar el runtime). El perfil (`valgrind --tool=callgrind`) muestra que el 83 % del tiempo es de Cranelift y casi la mitad de eso, de la asignación de registros. El traductor de Rau se lleva menos del 10 %.

El arranque completo de un proceso se midió con la mediana de 300 ejecuciones:

| Ejecutable | Tiempo |
|---|---|
| `hola` en C (`gcc -O2`) | 0,9 ms |
| `hola` en Rust (`rustc -O`) | 1,2 ms |
| `hola` de `rau compilar` | 2,3 ms |
| `ejemplos/estructuras.rau` de `rau compilar` | 4,7 ms |

Un `hola` de Rau AOT se acercaría al de Rust, porque llevaría el mismo runtime en Rust. Así que lo que se ahorra en un programa pequeño es **alrededor de 1 ms**: 0,4 ms de compilar y el resto de cargar un ejecutable de 10 MB.

## Lo que se probó para abaratar el JIT

- **`opt_level = "none"`** en Cranelift: la generación de código baja un 28 % y los benchmarks van algo más lentos. No compensa tener un modo aparte.
- **`regalloc_algorithm = "single_pass"`** (asignación de registros de una pasada): la generación de código baja un 45 % (de 101 a 57 ms con 5 000 líneas), pero `pi` tarda **2,7 veces más** (de 7 a 20 ms) y `fib`, un 20 % más. Tampoco compensa como modo por defecto.

## Qué haría falta para un AOT de verdad

- **Generar un objeto** con `cranelift-object` en vez de `cranelift-jit`. El traductor de `jit.rs` podría ser casi el mismo, porque los dos usan `cranelift-module`.
- **Quitar las direcciones del proceso** que hoy se escriben como constantes en el código: descriptores de estructuras y enumeraciones, literales de texto y la ranura de las globales. En un objeto tendrían que ser datos con reubicaciones.
- **Un runtime enlazable:** `soporte.rs` y `biblioteca.rs` (con `ureq`, `rustls` y `flate2`) como biblioteca estática de Rust, compilada para cada sistema. `rau` tendría que llevarlas dentro o descargarlas.
- **Un enlazador en el ordenador del usuario:** `cc`/`ld` en Linux, las herramientas de Xcode en macOS y `link.exe` (Visual Studio) en Windows. Esta es la fricción mayor: hoy `rau compilar` funciona sin instalar nada más.
- **Pruebas diferenciales** entre el JIT y el AOT, como las que ya hay entre el JIT y las closures.

## Cuándo volver a planteárselo

- Si aparecen programas reales de varios miles de líneas, en los que arrancar pase de unos 50 ms. Antes de un AOT conviene probar algo más barato: **compilar cada función la primera vez que se llama** (JIT perezoso). Los programas grandes no suelen usar todas sus funciones en cada ejecución, y no hace falta enlazador.
- Si hiciera falta distribuir programas sin el código fuente dentro. Hoy `rau compilar` lleva el `.rau` tal cual al final del ejecutable.
