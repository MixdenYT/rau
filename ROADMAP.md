# Roadmap de Rau

Plan para llegar a la versión 1.0. Cada fase termina con un hito comprobable.

Las casillas de las primeras fases hablan del JIT (Cranelift), del «motor de referencia» y de comparaciones «con el de Rust»: son la historia de la primera implementación, escrita en Rust. Se retiró en la fase 9; hoy todo el lenguaje está escrito en Rau.

## ✅ Fase 0 — Diseño

- [x] Palabras clave en español y sintaxis por sangría, como Python
- [x] Tipos estáticos con inferencia de variables locales; anotaciones en parámetros
- [x] Gestión de memoria: valores simples sin cajas y textos con conteo de referencias. Revisar en la fase 4
- [x] Programas de ejemplo como especificación viva (`ejemplos/`)

## ✅ Fase 1 — Núcleo

- [x] Lexer con sangría significativa (pila de niveles, como CPython) y soporte de tildes y `ñ`
- [x] Parser de descenso recursivo con mensajes de error en español
- [x] Informes de error con contexto visual (ariadne)
- [x] Hito: `imprimir("¡Hola, mundo!")`

## ✅ Fase 2 — Lenguaje básico

- [x] Tipos `entero`, `decimal`, `texto`, `booleano`
- [x] Funciones con recursión, que pueden llamarse antes de definirse
- [x] `si` / `sino si` / `sino`, `mientras`, `para … en rango(…)`, `romper`, `continuar`, `pasar`
- [x] Operadores con la semántica de Python (`/` da decimal, `//` redondea hacia abajo)
- [x] Comprobación de que todas las rutas de una función devuelven valor
- [x] HIR tipada con operaciones especializadas
- [x] Closures tipadas para todo lo que no es numérico
- [x] Hito: Fibonacci y FizzBuzz funcionando

## ✅ Fase 3 — Compilación nativa

- [x] Comparación de 7 motores de ejecución; gana el JIT con Cranelift
- [x] JIT del programa completo, con comprobación de desbordamiento, división entre cero y recursión
- [x] Textos con conteo de referencias en el código nativo, concatenación en el sitio y pruebas sin fugas
- [x] Hito: benchmark publicado contra Python (de 4× a 29× más rápido) y contra C
- [x] `rau compilar archivo.rau` genera un ejecutable independiente (copia de `rau` con el programa incrustado; sigue usando el JIT al arrancar, alrededor de 1 ms en programas pequeños)
- [x] Ubicación (línea y columna) en los errores de ejecución, con el código subrayado como en los de compilación

## ✅ Fase 4 — Lenguaje real

Hecha, incluidos los detalles que quedaban (ver «Pendiente de la fase 4», ya cerrada, más abajo).

- [x] Listas tipadas: `lista[entero]`, indexado y `para x en lista` (comparación con `==` y concatenación con `+`; `+=` amplía en el sitio)
- [x] `estructura` con campos y métodos (anidadas, `lista[Estructura]`, `==` campo a campo y constructor propio `crear`)
- [x] Enumeraciones y `segun` (variantes simples y `segun` sobre enumeraciones, enteros, textos y booleanos; listas de enumeraciones y variantes con datos, con `segun` que las desarma)
- [x] Interpolación de texto: `"Hola {nombre}"`
- [x] Módulos e `importar` (`importar carpeta.archivo`; los nombres se pueden usar sin prefijo o como `modulo.nombre`)
- [x] Biblioteca estándar: consola (`leer`), matemáticas, textos (`mayusculas`, `dividir`, `reemplazar`...), archivos (`leer_archivo`, `escribir_archivo`...) y utilidades de listas (`ordenar`, `contiene`, `sacar`...)
- [x] Listas de listas (`lista[lista[entero]]`)
- [x] Diccionarios (`diccionario[texto, entero]`, `{}`, `claves`, `valores`, `tiene`, `quitar`)
- [x] Aleatorios (`aleatorio`, `aleatorio_entre`, `semilla`) y tiempo (`ahora`, `esperar`)
- [x] Red mínima (`tcp_*`, `entorno`) y una web servida por un programa en Rau (`ejemplos/servidor/`)
- [x] Cliente HTTP(S) (`http_obtener`, con TLS por rustls; el TLS real no se ha probado de extremo a extremo), archivos binarios (`tcp_enviar_archivo`), fechas con calendario (`crear_fecha`, `formatear_fecha`, en UTC)
- [x] Compresión gzip al enviar archivos (`tcp_enviar_archivo_gzip`)
- [x] Cliente HTTP con `POST`, `PUT`, `PATCH`, `DELETE` y cabeceras (`http_pedir`)
- [x] `http_obtener` y `http_pedir` en los ejecutables de Linux (con el `curl` del sistema; un TLS escrito en Rau queda para más adelante)
- [x] Fechas con desfase horario fijo (`formatear_fecha_en`, `%z`)
- [x] Varias conexiones a la vez en los servidores sin hilos (`tcp_esperar`: acepta, lee y envía sin bloquearse, con una cola de envío de hasta 4 MiB por conexión y cierre diferido; un cliente lento no frena a los demás). Los hilos se descartaron porque el recuento de referencias no es atómico y las tablas de la red son `thread_local`
- [x] Constantes globales (`const`)
- [x] Variables globales que cambian de valor (`global`; solo en el JIT, el motor de referencia no las soporta)

## ✅ Fase 5 — Velocidad máxima

- [x] Estudio del backend LLVM: no compensa por ahora; de él salió la división rápida de 32 bits en el JIT (`primos` ×3,7)
- [x] `agregar` en línea cuando la lista tiene sitio y `//`/`%` sin comprobaciones con divisor constante (`criba` de 107 a 86 ms, al nivel de C); `pi` y `fib` estudiados
- [x] Análisis de rangos estudiado y descartado: quitar **todas** las comprobaciones de desbordamiento e índice gana menos del 2 % salvo en `pi` (11 %, y ahí un análisis correcto no podría quitarlas)
- [x] Optimizaciones propias sobre la HIR: plegado de constantes y eliminación de código muerto (`rau_semantica/src/optimizar.rs`; no pliega lo que puede fallar)
- [x] *Inlining* de funciones pequeñas (un único `devolver` de una expresión corta, sin llamadas, y argumentos que sean variables o literales; `bench/inline.rau` va 1,7× más rápido)
- [x] Compilación incremental con `salsa`: **descartada por ahora**. Comprobar un programa tarda entre 0,04 y 0,15 ms (`rau --tiempo`, programas de `bench/`; generar el código máquina, que `salsa` no evitaría, entre 0,4 y 1,2 ms), así que no hay nada que ahorrar; `salsa` añadiría una dependencia y mucha complejidad. Se retomará si los programas llegan a miles de líneas o si el servidor de lenguaje (que ya re-analiza todo en cada edición, sin que se note) lo necesita

## ✅ Fase 6 — Ecosistema

Hecha; sin probar en real: el cliente de VS Code, la publicación de la web en GitHub Pages y la de la gramática tree-sitter.

- [x] Servidor de lenguaje mínimo (`rau lsp`, crate `rau_lsp` sobre `lsp-server`): errores en vivo y formato del documento
- [x] Servidor de lenguaje: autocompletado y cliente en la extensión de VS Code (el cliente no se ha probado en un VS Code real)
- [x] Servidor de lenguaje: «ir a la definición» (solo dentro del documento abierto)
- [x] Extensión de VS Code con resaltado de sintaxis (gramática TextMate en `editores/vscode`)
- [x] Gramática de tree-sitter (`editores/tree-sitter-rau`: escáner de sangría, resaltado y pruebas; falta publicarla)
- [x] Formateador `rau formato` (sangría, espacios, comas, comentarios y líneas en blanco; no reescribe operadores)
- [x] Gestor de paquetes mínimo: `rau.toml` con dependencias por ruta o git y `rau instalar` (crate `rau_paquetes`; sin registro central ni versiones); también en la orden escrita en Rau (`compilador/paquetes.rau`)
- [x] Web y documentación: sitio estático generado desde los documentos (`web/construir.rau`, tema claro/oscuro, enlaces comprobados) y flujo de GitHub Pages (`.github/workflows/web.yml`; sin ejecutar de verdad ni activar Pages)

## ✅ Pendiente de la fase 4

- [x] Concatenar listas (`a + b` crea una lista nueva; `a += b` amplía `a` en el sitio, como `extend` en Python)
- [x] Comparar estructuras con `==` y `!=` (campo a campo y a fondo, como las `dataclass`; también listas de estructuras)
- [x] Constructores propios en las estructuras (método `crear`, como `__init__`)
- [x] Listas de enumeraciones (`lista[Color]`, también como valores de diccionario y campos)
- [x] Enumeraciones con datos (`circulo(radio: decimal)`, `caso Forma.circulo(r):`, `==`, listas, campos y diccionarios)
- [x] Ejecutable nativo puro (AOT) con `cranelift-object`: **estudiado y descartado por ahora**. Ahorraría alrededor de 1 ms al arrancar un programa pequeño, a cambio de exigir un enlazador en el ordenador de cada usuario; si llegan programas de miles de líneas, antes se probará compilar cada función la primera vez que se llama. `rau --tiempo` separa ahora comprobar, generar código y ejecutar

## ✅ Fase 5b — Más velocidad para juegos

Medido con juegos de Falcon Engine (`docs/JUEGOS.md`, sección 6) y con `bench/bandada.rau` (nuevo: una estructura con listas, como en un juego).

- [x] Leer un campo sin contar referencias cuando nada puede cambiarlo mientras se usa (`Expr::sin_efectos`, en el JIT y en WebAssembly): la bandada va 4,3 veces más rápido con el JIT y 4,7 en WebAssembly
- [x] Cuentas de referencias en línea en el código generado (JIT y WebAssembly); solo se llama al runtime para liberar: `bench/objetos.rau` (nuevo: recorrer una lista de objetos con textos) va el doble de rápido
- [x] Runtime ligero para la web (96 KB en vez de 226 KB, mismo resultado; era del runtime de Rust y se retiró con él), módulos fusionados con el runtime en mixden.net
- [x] Enteros a texto sin pasar por `fmt` (`soporte::escribir_entero`)
- [x] Puente de Falcon: tablas por nombre, convertidores preparados y lo ya compilado reutilizado al volver a jugar (shooter con 300 drones de 0,56 a 0,25 ms por fotograma; volver a jugar sin cambios, de 50–80 ms a 2–6 ms)
- [x] Estudiado y descartado: mimalloc como reserva de memoria del ejecutable (`criba` un 18 % más rápida, pero cada programa tarda 1 ms más en arrancar y añade una dependencia en C)

## ✅ Fase 5c — Memoria y varios núcleos

- [x] Reservador propio: los bloques pequeños se reutilizan sin pasar por el sistema (`rau_runtime/src/reserva.rs`)
- [x] Diccionarios: quitar una clave ya no recorre todo el diccionario, y las claves de texto no se guardan dos veces
- [x] Los objetos que no salen de su función no reservan memoria: sus campos pasan a ser variables (`optimizar.rs`)
- [x] `paralelo para`: bucles que se reparten entre los núcleos, con el mismo resultado que en orden (comprobado al compilar; ver [la guía](docs/GUIA.md#bucles-paralelos)). En WebAssembly, en un solo hilo
- [ ] Listas compactas para booleanos y números pequeños, y estructuras por valor dentro de otras
- [ ] Hilos en WebAssembly (memoria compartida y workers), para que `paralelo para` reparta también en los juegos
- [x] Variables prestadas de un campo o de un elemento (`n = e.nombre`, `e = enemigos[i]` dentro de un bucle que no puede soltar lo que leen): sin contar ni soltar referencias en cada vuelta (como Lobster y Lean 4). `memoria/campos`, un 30 % menos de instrucciones. También en toda la función si lo de donde salen no cambia hasta el final (`objetos`, un 53 % menos)
- [x] Aviso al terminar de los objetos que quedan sin liberar (datos que se apuntan en círculo a través de listas), en el JIT, en Node y en el ejecutable (como el informe de ciclos de Lobster)
- [ ] Reutilizar en el sitio el bloque de un objeto que se suelta con la cuenta a 1 cuando justo después se crea otro del mismo tamaño (Perceus de Koka)
- [ ] Reserva por páginas, con las listas de libres de cada página (como mimalloc): mejor localidad y montones por hilo; base de los hilos de verdad
- [ ] Conteo sesgado para varios hilos (biased reference counting, como CPython sin GIL): el hilo dueño cuenta sin instrucciones atómicas
- [x] Los errores de ejecución de los ejecutables dicen dónde ocurrieron (archivo, línea, columna y el código), con una tabla de líneas dentro del ejecutable
- [x] Recolector de ciclos, solo para los datos que pueden formarlos (como ORC de Nim, con el algoritmo de CPython): un registro de las listas, diccionarios y objetos que guardan otros, y borrado de prueba cada cierto número de objetos nuevos, con `liberar_ciclos()` y al terminar. En el JIT, en WebAssembly y en los ejecutables
- [ ] Arenas por fotograma: objetos sin contador que se liberan juntos al acabar el fotograma

## 🟡 Fase 9 — Rau escrito en Rau

El compilador en el propio lenguaje ([`compilador/`](compilador/README.md)), comprobado contra el de Rust en cada paso hasta sustituirlo. Las casillas de abajo que comparan «con el de Rust» cuentan cómo se hizo; aquel compilador y sus herramientas de comparación ya no están en el repositorio.

- [x] Bytes, caracteres y archivos binarios en el lenguaje
- [x] Analizador léxico y sintáctico en Rau: mismos tokens, mismo árbol y mismos errores que el de Rust
- [x] Comprobador de tipos en Rau: misma HIR y mismos errores que el de Rust
  - [x] Números, textos, booleanos, listas, constantes, funciones, control de flujo y la biblioteca
  - [x] Estructuras, enumeraciones y `segun`, diccionarios, módulos y variables globales: el comprobador en Rau se comprueba a sí mismo
- [x] Generador de WebAssembly en Rau: el compilador se compila a sí mismo, y el módulo es idéntico byte a byte al del compilador en Rust
- [x] Optimizador en Rau: la misma HIR optimizada que el de Rust
- [x] El compilador compilado por sí mismo se ejecuta (Node, con el runtime de consola, que da archivos y entrada) y se vuelve a compilar igual, byte a byte
- [x] `paralelo para` en el compilador en Rau
- [x] Las clases de los juegos (`externa`, `clase`) en el compilador en Rau: mismos módulos que el de Rust
- [x] El compilador en Rau para JavaScript (`compilador/web.rau`): carga un proyecto de varios archivos sin programa principal y da los errores situados, con la misma interfaz que tenía `rau_web` (el de Rust compilado a WebAssembly) y los mismos módulos byte a byte; probado en Node y en Chromium
- [x] Pruebas diferenciales al azar: programas estropeados contra los dos compiladores y contra los dos runtimes, y programas generados que ejercitan la biblioteca con valores límite, también del JIT contra el código máquina propio (herramientas retiradas con el compilador en Rust)
- [ ] Cambiar Falcon al compilador en Rau (`herramientas/copiar-a-falcon.sh ruta`) y probarlo dentro del editor
- [x] El «núcleo»: Rau de bajo nivel (memoria, bits) para escribir el runtime, y su compilador (`compilador/nucleo.rau`)
- [x] Runtime en Rau (`runtime/`): memoria, textos, listas, objetos, diccionarios, decimales, `imprimir`, archivos y casi toda la biblioteca. Sustituye al de Rust sin cambiar los programas ni el cargador; mismo resultado en los programas del repositorio y en sus pruebas, y el compilador compilado por sí mismo corre sobre él
- [x] Todo lo que tenía el runtime de Rust: también la potencia de decimales, Unicode (letras, mayúsculas y minúsculas), fechas y red
- [x] El runtime en Rau es el que va con los programas (`rau wasm`, el cargador, lo que se copia a Falcon)
- [x] Probar el runtime en Rau en el navegador: `node herramientas/probar-navegador.mjs` ejecuta los programas del repositorio en Chromium (en un Worker) y compara lo que escriben
- [x] Retirar el compilador, el runtime y el JIT de Rust: se borraron `crates/` y `Cargo.toml`. Todo se construye con `sh herramientas/construir.sh` a partir de una `rau` ya compilada (la de `semilla/`), hasta el punto fijo
- [x] Las pruebas, en Rau: `pruebas/probar.rau` (497 casos y 650 diagnósticos), `pruebas/red.rau`, `pruebas/orden.rau`, `pruebas/lsp.rau` y `pruebas/documentacion.rau`; y el generador de la web (`web/construir.rau`)
- [x] Pruebas propias: `fallar(mensaje)` y `afirmar(condición, mensaje)` paran el programa con un error tuyo, y `rau probar archivo.rau` ejecuta cada `func prueba_…()` y dice cuáles pasan
- [x] `rango(n)` fuera de un `para` da la lista de sus enteros, y `rango(desde, hasta, paso)` va de paso en paso (también hacia abajo)
- [x] `para letra en texto:` recorre las letras de un texto
- [x] `texto[i]` lee la letra de una posición
- [x] `redondear(x, decimales)` da un decimal con esas cifras detrás del punto
- [x] `posicion(lista, valor)`: dónde está un valor en una lista
- [x] `unir` junta también listas de números y booleanos
- [x] `lista * veces` repite una lista: `[0] * 5`
- [x] `obtener(diccionario, clave, por_defecto)`
- [ ] Probar el runtime en Rau dentro de Falcon
- [x] Recuperadas las pruebas de las clases de juego con un motor de juguete (`herramientas/probar-juegos.mjs`, sobre el compilador para JavaScript)
- [x] Recuperadas las pruebas de las llamadas a DLL de Windows (`pruebas/windows/`, con `herramientas/probar-windows.sh`: la CI las ejecuta en Windows)
- [ ] Un generador en Rau de las tablas de Unicode (`runtime/unicode_tablas.rau` salió de la biblioteca de Rust)
- [x] Foto de la memoria en el cargador (`foto`, `rau.foto()`, `rau.restaurar()`): guardar y cargar el estado entero de un juego, y arrancar de un nivel ya construido
- [x] Fotos más pequeñas: sin los ceros y, con el runtime en Rau, sin la memoria libre
- [ ] Comprimir las fotos y elegir el modo de memoria de cada juego desde Falcon
- [ ] Código máquina propio (x86-64 y ARM64), sin Cranelift
  - [x] De WebAssembly a un ejecutable de Linux para x86-64 (`compilador/nativo.rau`), con el runtime en Rau dentro: los programas de prueba hacen lo mismo que en WebAssembly
  - [x] Archivos y entrada en el ejecutable: el compilador es un ejecutable que se traduce a sí mismo igual byte a byte
  - [x] Registros para los valores de la pila, banderas en los saltos, variables más usadas en registros propios, temporales sin memoria, comprobaciones de desbordamiento con la bandera y división entre constantes con multiplicaciones
  - [x] Decimales en registros de decimales (cuentas, temporales y variables con registro fijo), índices de lista y divisiones entre variables con menos instrucciones, comprobaciones de nulo que no se repiten
  - [x] Cuentas de referencias en una instrucción, `agregar` sin llamar al runtime, direcciones con `lea`, profundidad de llamadas en un registro y funciones pequeñas del runtime copiadas en el sitio
  - [x] Registros fijos compartidos entre variables con vidas distintas (y r10/r11 sin guardar donde no hay llamadas), división de 32 bits, `x += b` en el registro y listas que crecen sin copiar
  - [x] Medición continua (`herramientas/medir-nativo.sh`), bucles con la condición al final, índices que saltan directos tras el error, constantes decimales en tabla y comparar la memoria con constantes de 32 bits
  - [x] Los 4 primeros argumentos en registros
  - [x] Sacar de los bucles que no llaman ni escriben lo que no cambia (campos de objetos, largo y datos de listas)
  - [x] Copiar en el sitio las funciones pequeñas del programa (llamadas dentro de bucles) al traducir a código máquina
  - [x] Variables de cada vuelta de un bucle que comparten registros fijos, y «no es nulo» comprobado una vez en las variables que se escriben una sola vez
  - [x] `si` y `mientras` con `y`/`o` como saltos al generar el WebAssembly (en Rau y en Rust), sin guardar la condición
  - [x] Comparación con Rust (`bench/contra-rust.sh`); y, para acercarse: sacar de los bucles con escrituras en listas, copias que no cambian, el resto comparado con cero sin ajuste y listas literales sin `push`
  - [x] Segunda tanda contra Rust (de 3,0× a 2,2× sus instrucciones): variables de bucle y parámetros prestados, el contexto en r14, decimales en el registro de su variable, direcciones recordadas, divisiones de variables que nunca son negativas, cabecera de los bucles abajo y crear listas cortas en una sola función
  - [x] Tercera tanda (2,1× las instrucciones de Rust): variables que nunca bajan de 1, índices que nunca son negativos, el resultado en rax, `largo` de textos de 8 en 8 bytes, concatenar con sitio de más y `memory.copy` de 8 en 8
  - [x] Cuarta tanda (1,8× las instrucciones de Rust): listas literales que no salen de su función, en variables; errores directos al copiar funciones en el sitio
  - [x] Quinta tanda (1,7× las instrucciones de Rust): signos de productos y de enteros pasados a decimal, registros para lo que pasa de una vuelta a otra
  - [x] Sexta tanda: variables de paso fuera antes de traducir, el resultado de `devolver a + b` sin pasar por la pila. Descartado: estructuras de valor (`registro`) guardadas por columnas; probado a mano en `juego`, da más instrucciones que los objetos de ahora (184 M contra 100 M; con esta tanda, 150 M)
  - [x] Séptima tanda (1,7× las instrucciones de Rust, media geométrica 1,72): «no es nulo» tras los `block`, signos de sumas y productos de dos variables, `imul` y restos sin copiar la variable
  - [x] Octava tanda: resultados de bloque en rax, cuentas puras fuera de los bucles pequeños; arreglado `get x; const; set y` tomado por copia
  - [x] Novena tanda: lecturas de campos directas a su registro, sin variables de paso antes de otra escritura, sin comprobar el desbordamiento de lo que no puede desbordar (contadores con límite constante, restas de no negativos). Descartado: reutilizar campos ya leídos o escritos (más presión de registros: `juego` un 3 % peor) y las constantes decimales de los bucles en variables (siguen siendo constantes)
  - [x] Décima tanda: campos recién leídos sin volver a leerlos (de cerca), y `l_u` (leer un número LEB128, lo que más usa el compilador) con un camino corto para un byte: el compilador compilándose a sí mismo, un 2 % menos
  - [x] Undécima tanda (los más lentos contra Rust): `largo` de textos cortos sin llamar al runtime (`memoria/campos` de 3,0× a 1,4×), temporales que siguen dentro de un `block` (`juego` de 2,1× a 2,0×, `criba` de 1,9× a 1,8×). Lo que más queda en `criba`: las listas de booleanos ocupan 8 bytes por elemento (pendiente: listas compactas)
  - [x] Duodécima tanda (`vectores`, el más lejos de Rust en instrucciones): fuera de los bucles las multiplicaciones de decimales que no cambian; bucles cortos de vueltas fijas desenrollados de 4 en 4. De 7,5× a 2,3× las instrucciones de Rust (en tiempo ya iban parejos)
  - [x] Decimotercera tanda: parejas de decimales en un registro (`addpd` y compañía, como Rust) y bucles muy cortos de 8 en 8: `vectores` de 2,3× a 1,15×.
  - [x] Decimocuarta tanda: parejas con constantes (`V(0.125, 0.5)`, `p.y + 2.0`: en un registro apartado) y los bucles de una sentencia, de 16 en 16: `vectores` de 1,15× a 1,0× las instrucciones de Rust. Pendiente: parejas con campos de listas de objetos (un bucle sobre entidades)
  - [x] Decimoquinta tanda (`bandada` y `pi`): bucles pelados (las comprobaciones que no cambian, solo en la primera vuelta), constantes de las comparaciones en registros, el último parámetro constante en todas las llamadas como constante, y cotas de productos y sumas de dos variables. `bandada` de 1,7× a 1,3× las instrucciones de Rust; `pi` de 1,7× a 1,4×. Lo que más queda en `pi`: Rust desenrolla de 2 en 2 (el signo alterno se vuelve dos constantes) y lleva `2 * i + 1` como su propio contador; en `bandada`, las comprobaciones de `xs[j]` y `ys[j]` (j < n = largo(xs), pero no se sabe que el largo no cambió)
  - [x] Decimosexta tanda: decimales leídos directo al registro de su destino y `k * i + c` en un `lea`: `bandada` de 1,3× a 1,2× las instrucciones de Rust, `pi` de 1,4× a 1,3×. Lo que más queda en `bandada`: un valor que no cabe en los registros fijos dentro del bucle (el reparto es por función, no por bucle) y las comprobaciones de `xs[j]`
  - [x] Decimoséptima tanda: bucles de contador que lo usan, desenrollados de 2 en 2 (`pi` de 1,3× a 1,1× las instrucciones de Rust; `memoria/locales`, un 2,6 % menos)
  - [x] Decimoctava tanda: decimales que solo cambian de signo, constantes en cada cuerpo del bucle desenrollado (`pi`: de 16 a 14 instrucciones cada 2 vueltas, las mismas que Rust); bucles con índices de lista duplicados, uno sin comprobarlos si n no pasa de los largos (`bandada`: de 21 a 17 instrucciones por vuelta, 92 → 81 ms en Windows; Rust, 82). Contado sobre el código desensamblado: falta medir con callgrind en Linux y guardar la nueva base (`herramientas/medir-nativo.sh --guardar`)
  - [x] Decimonovena tanda: el resto de Rau entre una constante d vale de 0 a d - 1 (`inline`: el cuadrado de `i % 1000` ya no comprueba el desbordamiento; 186 → 171 ms en Windows), `mul` sin signo para dividir lo que no es negativo, `si n < K: (sale)` deja n ≥ K hasta el final de su bloque (`fib`: `n - 1` y `n - 2` sin comprobar) y `mov r, x; add r, k` sin comprobar en un `lea` (`fib`: de unas 31 a 27 instrucciones por llamada)
  - [x] Vigésima tanda: la condición abajo también en bucles cuya cabecera multiplica con comprobación (`mientras d * d <= n`) y la división de 32 bits sin salto detrás: el bucle de `memoria/paralelo`, de 18 a 16 instrucciones por vuelta, las mismas que Rust
  - [x] Vigesimoprimera tanda (8 dic): la salida temprana de una función recursiva (`si n < 2: devolver n`) se mira en el sitio de cada llamada, sin llamar, sin mirar el límite de recursión (el error salta igual, en la entrada del cuerpo) y sin salto (`fib`: de 1,44× a 1,3× las instrucciones de Rust); `si c: x += 1` sin salto; los textos con números (`"{n}"`) escriben las cifras directamente detrás (`memoria/marcador`: de 1053 a 555 millones de instrucciones, la mitad que Rust); bloques sin saltos, copias de paso y lecturas que se tiran, fuera del código copiado en el sitio (`juego`: de 35 a 32 instrucciones por vuelta). Descartado tras medirlo: rellenar la alineación con prefijos en vez de `nop` (un 40 % más lento)
  - [x] Vigesimosegunda tanda (8 dic): un bucle que recorre una lista a saltos (`mientras j <= limite: lista[j] = …; j += i`) se escribe dos veces, y si antes de entrar se ve que el índice y el paso no son negativos y que el tope cabe en la lista, va por la copia que no mira el índice ni el desbordamiento en cada vuelta (`criba`: de 243 a 192 millones de instrucciones, el bucle que marca queda en 5); `largo(s)` de un texto largo en una variable ya no cuenta una referencia para soltarla (`memoria/marcador`: de 551 a 534 millones), y las cifras de un número corriente (de 0 a 2^32 - 1) dentro de un texto se escriben con una función corta que no guarda registros (514); la copia del contador a la variable de un `para` que nadie lee antes de volver a escribirla, fuera (`criba`: 188). Arreglado: `x < 0 o x > 9223372036854775807 - a` paraba el compilador nativo. Descartado tras medirlo: convertir en bucle la segunda llamada de `fib` (no ahorra llamadas y cada una sale más cara)
  - [x] Mensajes de error (8 dic): una variable que solo se cambia (`i += 1`) sin haber recibido su primer valor lo dice así, también dentro de una función; un nombre que no existe en ningún sitio ya no habla de «variables del nivel superior»; `promedio`, `ultimo`, `vacia`, `mayor`… dan la forma de escribirlo en Rau; `tipo(x)` explica que el tipo es fijo; y un `segun` con el mismo número o texto en dos casos es un error (el segundo no se cumpliría nunca)
  - [x] Quedarse sin memoria lo dice («se acabó la memoria…») y acaba con el código 1, en vez de morir sin escribir nada; y `agregar(lista, ...)` suelto dentro de `para x en lista` avisa al compilar («esta lista crece mientras se recorre»)
  - [x] Una variable de una función a la que se da un valor que luego nadie lee se avisa («la variable `b` no se usa»): suele ser un resto de otra versión o un nombre mal escrito más abajo
  - [x] Un parámetro que la función no mira avisa («el parámetro `alto` no se usa»); encontró dos sobrantes en el propio compilador
  - [x] `para x en lista:` cuyo cuerpo acaba dando otro valor a `x` avisa («cambiar `x` no cambia `lista`») y enseña cómo cambiar el elemento por su posición
  - [x] Una integrada que solo calcula (`mayusculas(t)`, `reemplazar(...)`, `raiz(...)`…) llamada en su propia línea avisa («el resultado de `mayusculas` no se usa») y explica que no cambia la variable que recibe
  - [x] `largo(texto)` en el nativo: el camino lento se aparta detrás de la función y el texto se lee desde su registro (`memoria/campos`: de 85,5 a 79,5 millones de instrucciones; de 1,10× a 0,88× Rust)
  - [x] `probar-todo.sh` comprueba que la `rau` de partida entiende el compilador (lo que hace el CI al construir desde cero)
  - [x] Listas compactas: las de booleanos, un byte por elemento, en los dos generadores, los dos runtimes, el JIT y el código máquina (`criba`: de 40 MB a 5 MB, 140 → 116 ms en Windows; Rust, 106). Además, las tablas de Unicode del runtime en Rau, regeneradas con el Rust de ahora (las de su biblioteca estándar cambiaron)
  - [x] Windows x64: PE propio con `kernel32.dll`; pasa la misma batería que en Linux (los programas de prueba y el compilador que se traduce a sí mismo igual byte a byte, como `.exe`)
  - [x] ARM64 en Windows (`compilador/arm64.rau`): mismas pasadas sobre el WebAssembly que x86-64, la pila de WebAssembly en registros según la profundidad, las variables más usadas en registros que se conservan, comparaciones en las banderas, el anfitrión en ensamblador (`herramientas/sistema_windows_arm64.asm`) imitando las llamadas de Linux ARM64 y código que no depende de dónde se cargue. Pasa la batería: los programas de prueba y el compilador que se traduce a sí mismo igual byte a byte
  - [ ] Optimizar ARM64 (lo que ya hace x86-64: registros fijos de bucle, cabecera abajo, comprobaciones que no hacen falta, `lea`/`madd`…): hoy, de 0,9× a 3,2× Rust ARM64
  - [ ] Linux ARM64 (ELF, con `svc #0` en vez de la llamada al anfitrión) y x86 de 32 bits

## 🟡 Fase 7 — Lanzamiento 1.0

- [x] Borrador de la especificación ([`docs/ESPECIFICACION.md`](docs/ESPECIFICACION.md)): gramática, tipos, semántica y errores según la implementación
- [x] Borrador de especificación estable (§10: qué queda congelado para la 1.0, qué es experimental y la política de versiones) y prueba que comprueba que cada integrada y cada palabra reservada están documentadas
- [x] Especificación 1.0 definitiva: los puntos de §10.4 están cerrados y una función propia con nombre de integrada es un aviso, no un error (§10.3)
- [x] Flujo de release para binarios de Linux y Windows x86-64 (`.github/workflows/release.yml`; se activa al subir una etiqueta `v*`), construidos con Rau desde Linux
- [ ] Binarios para macOS (los daba la implementación en Rust; el backend propio aún no escribe ejecutables de macOS) y ARM64 probado
- [ ] Vídeo de presentación del proceso

## ✅ Fase 8 — Juegos: Rau en Falcon Engine

Rau sustituye a Águila, el lenguaje de Falcon Engine, para que los juegos (también los exportados) estén programados del todo en Rau y vayan mucho más rápido. Falcon es una aplicación de Electron que dibuja con three.js, así que Rau llega a él compilado a WebAssembly.

- [x] **Parte 1 — Rau compila a WebAssembly** ([`docs/WASM.md`](docs/WASM.md)): `rau wasm`, crate `rau_wasm`, el runtime compartido con el JIT (`rau_runtime`, también compilado a `wasm32`) y el cargador `rau.mjs`. Cada programa de las pruebas se ejecuta con el JIT y con WebAssembly y debe dar la misma salida, el mismo error en la misma posición y ninguna fuga. En Node, `fib(25)` tarda 3 ms frente a 249 ms con el intérprete de Águila (unas 75 veces más rápido)
- [x] **Parte 2 — Rau para juegos** ([`docs/JUEGOS.md`](docs/JUEGOS.md)): declaraciones `externa` (tipos con subtipos, funciones y métodos con varias aridades, propiedades y eventos que da el anfitrión), clases `clase Jugador extiende Personaje2D:` con campos (tipo inferido), `exportar`, `cuando` (con filtro: `cuando se_pulsa("saltar"):`) y nombres sin prefijo, y `esperar` dentro de eventos sin parar el juego con JSPI. El módulo describe sus clases en la sección `rau.juego`; probado con un motor de juguete en Node
- [x] **Parte 3 — Conectado a Falcon** ([`docs/JUEGOS.md`](docs/JUEGOS.md#4-rau-dentro-de-falcon-engine)): el compilador entero compilado a WebAssembly (`rau_web`, 1,6 MB) va dentro del editor; `motor.rau` declara toda la API de Falcon (24 tipos de nodo, sus propiedades y métodos, las funciones del motor y los 10 eventos) y una prueba comprueba que no falte nada. El mundo del juego ejecuta los `.rau` junto a los de Águila y los Blueprints (errores con archivo y línea, recarga en caliente que conserva los campos, `nodo.llamar` y las señales llaman a funciones de Rau). El editor abre los `.rau` con resaltado, autocompletado, errores en vivo del proyecto entero y «Ordenar código»; los scripts nuevos son de Rau. Al exportar, los scripts se compilan una vez (si alguno tiene errores, la exportación se para) y el juego no lleva el compilador
- [x] **Parte 4 — Todo en Rau** ([`docs/JUEGOS.md`](docs/JUEGOS.md#4-rau-dentro-de-falcon-engine)): cada Blueprint se compila a una clase de Rau con tipos (conversiones automáticas y errores en el bloque), y las plantillas (plataformas, top-down, puzle, mazmorra, luz, shooters), la Academia (67 laboratorios), el CQB y el curso del editor están escritos en Rau. Las pruebas de Falcon juegan con ellos de verdad: el combate y la IA del CQB y del shooter, las puertas y el puzle de cajas hasta ganar. Además: `pasar` en una clase vacía, campos y funciones de otro nodo por su nombre, y la misma regla de métodos para Águila y Rau
- [x] **Parte 5 — Conversor y velocidad real** ([`docs/JUEGOS.md`](docs/JUEGOS.md#5-de-águila-a-rau)): al abrir un proyecto con scripts de Águila, Falcon explica la conversión y, si se acepta, guarda una copia, convierte cada `.agl` en un `.rau` con tipos y cambia las escenas; lo que no sabe convertir se queda en Águila con el motivo en `CONVERSION_RAU.md`. Los 17 scripts de Águila de Falcon 1.2 se convierten y compilan, y el shooter convertido juega exactamente igual que el original. Medido con juegos de verdad: con scripts que sobre todo llaman al motor (el shooter), Rau va 1,2–1,4 veces más rápido; con lógica propia (una bandada), entre 36 y 54 veces

