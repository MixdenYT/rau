# ¿Un backend LLVM para Rau? Estudio de viabilidad

**Conclusión:** por ahora no. Con Cranelift, Rau ya está a entre 0,9 y 1,4 veces lo que da LLVM con `-O2` en los benchmarks. LLVM costaría unas 150 veces más tiempo de compilación, una dependencia de más de 100 MB y builds mucho más complicados. La mayor diferencia medida venía de un truco concreto de LLVM, y ya se ha llevado a Cranelift.

## Cómo se midió

Si la pregunta es «¿cuánto ganaría Rau con LLVM?», no sirve compararlo con C sin más. Hay que compararlo con un C que haga lo mismo que Rau. Por eso los programas de [`bench/`](../bench/README.md) se escribieron en C con la semántica de Rau:

- enteros de 64 bits con desbordamiento comprobado (`__builtin_*_overflow`);
- `//` y `%` como en Python, con división entre cero comprobada;
- listas que crecen y comprueban sus índices;
- el contador de profundidad de recursión.

Después se compilaron con clang 18 (que es LLVM), con `-O0` y con `-O2`. Ese `-O2` es, a grandes rasgos, lo que generaría un backend LLVM de Rau bien hecho.

Condiciones: Linux x86-64, Xeon a 2,1 GHz con 2 núcleos y el mejor tiempo de 5 ejecuciones. Los tiempos de Rau incluyen arrancar el ejecutable y compilar el programa. Las salidas de Rau y de C coinciden en todos los casos.

| Programa | Rau (Cranelift) | C `-O0` | C `-O2` (LLVM) | Rau / LLVM |
|---|---|---|---|---|
| `fib(35)`, recursión | 86 ms | 126 ms | 67 ms | 1,29× |
| `primos` hasta 2 000 000, división | 275 ms (antes, 1 022 ms) | 1 071 ms | 316 ms | 0,87× (antes, 3,28×) |
| `pi` con 50 000 000 términos, decimales | 72 ms | 179 ms | 51 ms | 1,42× |
| `criba` de 5 000 000, listas | 107 ms | 174 ms | 87 ms | 1,22× |

Compilar cuesta mucho más con LLVM. Rau comprueba cada uno de estos programas en 0,08 a 0,15 ms y genera su código máquina en **0,6 a 1,2 ms** (`rau --tiempo`; la primera versión de este estudio daba solo el tiempo de comprobar). Solo el backend de LLVM sobre el mismo código (`opt -O2` y `llc -O2`, sin contar clang) tarda **de 25 a 40 ms**. Aun con `llc -O0` tarda de 11 a 16 ms.

## Lo que se aprendió (y ya se aplicó)

En `primos`, LLVM era 3,3 veces más rápido, y la causa principal era un truco concreto. Cuando los dos operandos de una división caben en 32 bits, LLVM usa la instrucción de 32 bits, que en x86 es mucho más barata. Al compilar el C sin ese truco (`-Xclang -target-feature -Xclang -idivq-to-divl`), pasó de 298 a 506 ms.

Además, el JIT de Rau dividía dos veces: una para el cociente y otra para el resto. Ahora hace esto:

- Si los dos operandos caben en 32 bits sin signo, toma un camino rápido que usa una división de 32 bits y no ajusta signos.
- Si no, hace una sola división de 64 bits y calcula el resto como `x - q·y`.

Con eso, `primos` pasó de 1 022 a 275 ms y ahora va por delante del C con `-O2`. La prueba `division_y_resto_enteros_coinciden_con_python_en_los_dos_caminos` compara 379 casos con Python, a ambos lados de 2³² y en los extremos de 64 bits. Si se estropea el camino rápido, falla.

## Qué costaría LLVM

- **Dependencia:** el binario actual de `rau` ocupa unos 10 MB con Cranelift incluido. La biblioteca de LLVM 18 (`libLLVM.so`) ocupa 123 MB, y la instalación completa, 388 MB. `inkwell`/`llvm-sys` piden además los paquetes de desarrollo de una versión exacta de LLVM. En este entorno no están (`llvm-config: libLLVM-18.so is missing`), y esa es justo la fricción que tendría cualquiera que compilara Rau.
- **Builds de release:** cuando se hizo este estudio, el flujo de `.github/workflows/release.yml` compilaba en Linux, macOS y Windows solo con `cargo` (hoy ni eso: Rau se construye con Rau, desde Linux). Con LLVM, cada plataforma necesitaría su propio LLVM, a menudo enlazado de forma estática, y eso alarga los builds mucho.
- **Trabajo:** habría que escribir la generación de código de nuevo (`jit.rs` tiene unas 1 200 líneas), además de las llamadas al runtime (`soporte.rs`), los errores con posición y las comprobaciones. Y habría que mantener dos backends con pruebas diferenciales.
- **Ejecutables independientes:** `rau compilar` ya genera un ejecutable que lleva dentro el programa y lo compila con el JIT al arrancar, en alrededor de 1 ms. Si algún día hiciera falta código máquina ya compilado, `cranelift-object` lo permite con el mismo generador de código. No hace falta LLVM para eso; está estudiado en [`AOT.md`](AOT.md).

## Cuándo volver a planteárselo

Valdría la pena si aparecen programas reales en los que la diferencia siga siendo de 2 veces o más después de aplicar a Cranelift los trucos que falten. Por ejemplo, vectorizar bucles sobre listas o sacar de los bucles las comprobaciones de índice. Si se hace, debería ser opcional (`rau compilar --rapido`) y nunca el motor por defecto: el tiempo de compilación de LLVM no compensa cuando un programa se ejecuta una sola vez.

## Segunda ronda: lo que quedaba en `pi`, `fib` y `criba`

Se miró el código máquina de Rau (Cranelift) y el de clang (LLVM) para cada caso.

- **`criba`, a 1,22×:** las comprobaciones de índice no eran el problema, porque el C también las hace. La diferencia estaba en `agregar`, que llamaba al runtime en cada elemento. Ahora, si la lista tiene sitio (lo normal, porque la capacidad crece al doble), el JIT escribe el elemento en línea, y solo llama al runtime para ampliarla. Además, `//` y `%` con un divisor constante distinto de 0 y de -1 ya no comprueban nada en ejecución. Resultado: de 107 a unos 86 ms, al nivel del C (87 ms).
- **`pi`, a 1,42×:** clang quita las comprobaciones de desbordamiento porque, después de sustituir `pi(5000000)` por su cuerpo, sabe que `2 * i + 1` cabe. También desenrolla el bucle de dos en dos, y con eso `signo` pasa a ser una constante. Rau no puede saberlo, porque `pi` tiene un bucle y no se sustituye por su cuerpo. Se probó a cambiar `2 * x` por `x + x` y no hubo una mejora medible, así que se descartó. El bucle ya lo limita la división decimal: Rau da unas 3 vueltas por ciclo de reloj frente a 2 del C. En esta máquina, con mucho ruido, mide entre 60 y 72 ms frente a 51–64 ms.
- **`fib`, a 1,29×:** cada llamada tiene que mirar si hubo un error, porque Rau no desenrolla la pila (el C llama a `exit`). LLVM, además, sabe que `n - 1` no desborda cuando `n >= 2`, porque deduce rangos a partir de las condiciones. Cranelift no lo hace y marca el desbordamiento con `seto` + `test` + `jnz` en vez de con un solo `jo`. Arreglarlo exigiría un análisis de rangos en el optimizador de Rau. La medición de la tercera ronda muestra que no compensa.

## Tercera ronda: ¿merece la pena un análisis de rangos?

La idea era deducir rangos de los enteros para quitar las comprobaciones que nunca pueden fallar. Por ejemplo, `i` está en `[desde, hasta)` dentro de un `para`, y `n - 1` no desborda tras `si n < 2: devolver`. Antes de escribir ese análisis se midió cuánto podría ganar como máximo. Para ello se compiló una versión de Rau **sin ninguna** comprobación de desbordamiento (`+ - *`) ni de índice, que es más de lo que quitaría cualquier análisis correcto. Se midió el tiempo de CPU del proceso, alternando las dos versiones 21 veces y quedándose con el mejor tiempo de cada una.

| Programa | Con comprobaciones | Sin ninguna | Ganancia máxima |
|---|---|---|---|
| `fib(35)` | 98 ms | 101 ms | ninguna (dentro del ruido) |
| `primos` | 293 ms | 291 ms | 0,5 % |
| `pi` | 59 ms | 52 ms | 11,6 % |
| `criba` | 90 ms | 89 ms | 1,2 % |

Los saltos de las comprobaciones casi nunca se toman, así que el procesador los predice bien y salen casi gratis. Solo `pi` ganaría algo, y además ahí un análisis correcto no podría quitarlas. En `2 * i + 1`, `i` llega hasta el parámetro `n`, cuyo valor no se conoce al compilar `pi`. Para quitarlas haría falta duplicar el bucle con una comprobación previa del rango, y no compensa por, como mucho, un 11 % en un caso.

**Decisión:** no se hace el análisis de rangos. Supondría mucho código delicado en el que un fallo rompería la garantía de seguridad (§9 de la especificación), y la ganancia medida está por debajo del 5 % en tres de los cuatro casos. Si algún programa real lo justifica, aquí queda la medida para volver a planteárselo.
