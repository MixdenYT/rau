<div align="center">

# 🦜 Rau

**Un lenguaje de programación en español, con la sencillez de Python y la velocidad de un lenguaje compilado.**

[![CI](https://github.com/MixdenYT/rau/actions/workflows/ci.yml/badge.svg)](https://github.com/MixdenYT/rau/actions/workflows/ci.yml)
![Versión](https://img.shields.io/badge/versión-0.1.0-blue)
![Licencia](https://img.shields.io/badge/licencia-MIT-green)
![Autoalojado](https://img.shields.io/badge/compilador-escrito%20en%20Ara-orange)

</div>

```python
func fibonacci(n: entero) -> entero:
    si n < 2:
        devolver n
    devolver fibonacci(n - 1) + fibonacci(n - 2)

para i en rango(10):
    imprimir("fib(" + texto(i) + ") =", fibonacci(i))
```

*Rau* viene de *Ara ararauna*, el nombre científico de la guacamaya azul y amarilla: un pájaro colorido, latinoamericano… y rápido. (Hasta la versión 0.4 el lenguaje se llamaba Ara; los archivos `.ara` y `ara.toml` antiguos se siguen leyendo, con un aviso.)

Rau está escrito entero en Rau: se compila a sí mismo, genera su propio código máquina sin LLVM ni enlazador y es el lenguaje de [Falcon Engine](https://github.com/MixdenYT/Falcon-engine), un motor de videojuegos 2D y 3D.

<p align="center"><img src="docs/img/ventana_cubo.png" alt="Cubo girando con OpenGL 4.6, dibujado por un ejecutable hecho solo con Rau" width="520"></p>
<p align="center"><sub>Un <code>.exe</code> hecho solo con Rau: ventana de Windows, <code>WndProc</code> escrito en Rau, OpenGL 4.6 con shaders y la matriz calculada con <code>sen</code> y <code>cos</code> (<a href="ejemplos/ventana_cubo.rau">ejemplos/ventana_cubo.rau</a>).</sub></p>

---

## ¿Por qué Rau?

Python es el lenguaje más querido para aprender y para escribir rápido, pero tiene dos problemas para quien habla español: **está en inglés** y **es lento**. Rau resuelve los dos sin sacrificar lo que hace bueno a Python.

| | Python | Rau |
|---|---|---|
| Palabras clave | En inglés | **En español** (`si`, `mientras`, `para`, `devolver`…) |
| Sintaxis | Sangría, sin llaves | **Igual**: sangría, sin llaves, sin punto y coma |
| Tipos | Se comprueban al ejecutar | **Se comprueban al compilar**, antes de que el programa falle |
| Anotar tipos | Opcional (y se ignoran) | Solo en parámetros; el resto **se infiere** |
| Errores | En inglés, a veces crípticos | **En español**, señalando el código y con una sugerencia |
| `1 + "a"` | Falla al ejecutar esa línea | Error de compilación, con la solución |
| Desbordamiento de enteros | Enteros ilimitados (lentos) | Enteros de 64 bits **con detección de desbordamiento** |
| Hilos | GIL (un hilo a la vez) | Un solo hilo por ahora (el recuento de referencias no es atómico); `paralelo para` y `tcp_esperar` para servidores |
| Ejecución | Intérprete de bytecode | **Ejecutables nativos propios** (x86-64; ARM64 en pruebas) y **WebAssembly** |

## En qué destaca

**🚀 Los tipos se resuelven una sola vez, no en cada operación.** CPython guarda cada número en una "caja" con su tipo y, cada vez que suma, pregunta: *¿qué eres?, ¿entero?, ¿texto?* Rau lo decide al compilar. En ejecución, `a + b` entre enteros es una suma de `i64`, sin cajas ni preguntas.

**🪞 Se compila a sí mismo.** El compilador de [`compilador/`](compilador/README.md) (unas 23.000 líneas) está escrito en Rau y llega a punto fijo: compilado por sí mismo, vuelve a salir igual byte a byte. También lo están el runtime ([`runtime/`](runtime/)), la orden `rau`, el servidor de lenguaje, las pruebas y el generador de la web: en el repositorio no queda nada de Rust (Rau empezó escrito en Rust; aquel compilador se retiró cuando el de Rau dio lo mismo byte a byte).

**⚙️ Código máquina propio.** [`compilador/nativo.rau`](compilador/nativo.rau) traduce a x86-64 y escribe el ejecutable directamente (PE en Windows, ELF en Linux), sin LLVM ni enlazador. Asigna registros, empareja sumas de decimales en instrucciones SIMD, desenrolla bucles cortos y saca del bucle lo que no cambia. [`compilador/arm64.rau`](compilador/arm64.rau) hace lo mismo para ARM64 (Windows).

**🔌 Habla con el sistema.** Un ejecutable de Rau puede llamar a cualquier DLL de Windows, pasar búferes de bytes, recibir punteros a función y darle sus propias funciones a una DLL. Con eso abre ventanas y dibuja con OpenGL sin nada más ([`docs/NATIVO.md`](docs/NATIVO.md)).

**🧠 Escribes como en Python.** No hay que declarar el tipo de cada variable: `edad = 25` ya es un `entero` y Rau lo recuerda. Solo los parámetros de las funciones llevan tipo, que además sirven como documentación.

**🩺 Errores que te enseñan.** Rau muestra *todos* los errores a la vez, en español, apuntando al lugar exacto:

```
error: no se puede usar `+` entre texto y entero
  --> ejemplos/errores.rau:6:10
  |
6 | imprimir("Edad: " + edad)
  |          ^^^^^^^^^^^^^^^ tipos incompatibles
  = ayuda: inserta el valor dentro del texto, por ejemplo: `"edad: {edad}"`
```

Y cuando el fallo es una errata o una costumbre de otro lenguaje, te dice qué escribir:

```
error: la función `imprimr` no existe
  = ayuda: ¿quisiste decir `imprimir`?

error: se esperaba `:` antes del bloque, pero se encontró `=`
  = ayuda: para comparar dos valores se usa `==`; un solo `=` sirve para guardar un valor

error: se esperaba el final de la línea, pero se encontró `x`
  = ayuda: en Rau, `while` se escribe `mientras`
```

También avisa, sin dejar de compilar, de las líneas que casi seguro no hacen lo que querías ([todos los avisos](docs/GUIA.md#avisos)):

```
aviso: este valor se calcula y no se usa
  |
2 | x == 4
  | ^^^^^^ no se guarda ni se imprime
  = ayuda: `==` compara; para guardar un valor se usa un solo `=`: `x = ...`

aviso: este `rango` está vacío
  = ayuda: el bucle no da ninguna vuelta; para contar hacia atrás se pone el paso: `rango(5, 1, -1)`
```

**🔒 Seguro por defecto.** Ni conversiones mágicas a verdadero/falso (`si x:` exige un booleano), ni variables que cambian de tipo, ni desbordamientos silenciosos. La aritmética decimal y la trigonometría dan el mismo resultado, bit a bit, en WebAssembly y en código máquina.

**🌎 Pensado en español de verdad.** Los identificadores aceptan tildes y `ñ` (`año`, `número`), y la semántica de la aritmética coincide con la de Python (`-7 // 2 == -4`).

## Rendimiento

### Frente a Python

Esta tabla es histórica: se midió con el JIT que tenía la primera implementación (en Rust, con [Cranelift](https://cranelift.dev)), que ya no existe. Hoy `rau programa.rau` compila el programa entero a código máquina con el backend propio y lo ejecuta; no se ha vuelto a medir contra Python con él. Resultados de entonces, con el mejor de 5 intentos, contando el arranque del proceso, frente a CPython 3.12 y frente al mismo algoritmo en C (`gcc -O2`):

| Benchmark | CPython 3.12 | **Rau** | C (`gcc -O2`) | Rau frente a Python |
|---|---|---|---|---|
| `fibonacci(32)` recursivo | 0,182 s | **0,025 s** | 0,004 s | **≈7× más rápido** |
| Contar primos < 200 000 | 0,251 s | **0,017 s** | 0,020 s | **≈15× más rápido** |
| Serie de π (5 millones de términos) | 0,260 s | **0,009 s** | — | **≈29× más rápido** |
| Criba de primos con lista de 5 millones | 1,334 s | **0,086 s** | — | **≈15× más rápido** |
| Textos y conversiones | 0,090 s | **0,022 s** | — | **≈4× más rápido** |
| Bandada: una estructura con listas, como en un juego¹ | 0,764 s | **0,043 s** | — | **≈18× más rápido** |

¹ `bench/bandada.rau`, medido más tarde en otra máquina, así que no se compara con las filas de arriba.

Todas las salidas coinciden con las de Python hasta el último decimal.

### Frente a Rust

[`bench/contra-rust.sh`](bench/README.md#contra-rust) compara los ejecutables del backend propio con los mismos programas escritos en Rust idiomático (`rustc -C opt-level=3`). En Linux x86-64 (8 dic 2026, el mejor de 15, 17 programas), de media geométrica Rau tarda **0,82× lo que Rust**: un 18 % más rápido, comprobando además cada suma, cada producto y cada índice. Frente a Rust con comprobación de desbordamiento (`-C overflow-checks=on`), que es lo que Rau hace siempre, tarda 0,76× (un 24 % más rápido); en instrucciones ejecuta 1,15× las de Rust. Con textos, diccionarios y objetos que se crean y se sueltan va igual o mejor que Rust; donde más se aleja es donde Rust guarda estructuras por valor o desenrolla y vectoriza bucles. Detalle por programa en [`bench/README.md`](bench/README.md).

Cómo se eligió el motor: [`docs/INVESTIGACION.md`](docs/INVESTIGACION.md).

## Rau habla con el sistema

En un ejecutable de Windows x64, una `externa` con el nombre de una DLL es una llamada nativa con la convención de Windows:

```python
externa "user32.dll" func MessageBoxW(ventana: entero, texto: entero, titulo: entero, tipo: entero) -> i32
externa "opengl32.dll" func glVertex2f(x: f32, y: f32)
externa "rau:indirecta" func llamar(f: entero, a: entero) -> entero   # llamar a una dirección
```

- Los tipos `f32`, `i32` y `u32` solo existen en la frontera: dentro de Rau son `decimal` y `entero`.
- `retrollamada(f)` da la dirección de una función de Rau para que una DLL la llame, por ejemplo un `WndProc` o el comparador de `qsort`.
- Los búferes de bytes están en [`ejemplos/nativo/bufer.rau`](ejemplos/nativo/bufer.rau), con lectura y escritura de u8, i32, f32 y textos, y límites comprobados.
- Con `externa func f(...):` **con cuerpo**, un programa implementa en Rau las externas que declara. Así, el mismo código de un juego corre en WebAssembly, donde el anfitrión es JavaScript, y en un ejecutable nativo, donde el anfitrión está escrito en Rau.

Ejemplos: [`ventana_triangulo.rau`](ejemplos/ventana_triangulo.rau) (ventana Win32 y OpenGL 1.1) y [`ventana_cubo.rau`](ejemplos/ventana_cubo.rau) (OpenGL 4.6 con shaders). Límites y decisiones de diseño: [`docs/NATIVO.md`](docs/NATIVO.md). Por ahora la FFI solo existe en Windows x64.

## Instalación

En Linux (x86-64), una línea y sin instalar nada más: descarga la orden `rau` escrita en Rau (un ejecutable de unos 3 MB, sin dependencias) de la última publicación y la deja en `~/.local/bin`.

```bash
curl -fsSL https://raw.githubusercontent.com/MixdenYT/rau/main/instalar.sh | sh
```

Para Windows (x86-64), el paquete de cada [publicación](https://github.com/MixdenYT/rau/releases). Para macOS no hay binarios por ahora (los daba la implementación en Rust, ya retirada).

### Desde las fuentes

Todo el lenguaje está escrito en Rau, así que para construirlo solo hace falta una `rau` ya compilada. En Linux x86-64 va una en el repositorio ([`semilla/rau-linux-x86_64`](semilla/), unos 3 MB):

```bash
git clone https://github.com/MixdenYT/rau.git
cd rau
sh herramientas/construir.sh       # deja target/rau-propio/rau, en unos 7 segundos
```

[`herramientas/construir.sh`](herramientas/construir.sh) parte de la semilla (o de la `rau` que dejó la vez anterior), rehace el runtime (`runtime/wasm/`), lo incrusta en la orden y compila la orden ([`compilador/orden.rau`](compilador/README.md#construir-rau)) tres veces: la segunda y la tercera tienen que salir iguales byte a byte (el punto fijo). En otro sistema se le pasa la `rau` de una publicación: `sh herramientas/construir.sh ruta/a/rau`. `sh herramientas/todo.sh` rehace además el código de sistema de Linux y el compilador para JavaScript, y `sh herramientas/probar-ejemplos.sh` prueba el resultado (los ejemplos y los programas de `bench/` contra sus salidas guardadas, también en WebAssembly, y el punto fijo).

La `rau` de Windows se compila desde Linux: `rau compilar compilador/orden.rau -o rau.exe`. En Windows todavía no ejecuta un `.rau` directamente (hay que compilarlo y ejecutar el `.exe`) ni tiene `rau lsp`.

Lo único del repositorio que no es Rau, y por qué:

- `runtime/js/rau.mjs` y `compilador.mjs`: un navegador solo puede cargar WebAssembly desde JavaScript.
- `editores/`: la extensión de VS Code y la gramática tree-sitter, que los editores piden en JavaScript.
- `herramientas/probar-navegador.mjs`, `probar-compilador-web.mjs` y `probar-juegos.mjs` (prueban lo anterior en Node y Chromium), `sistema-windows.mjs` y `sistema-arm64.mjs` (ensamblan con las herramientas de Microsoft) y el ensamblador `sistema_*.s` / `.asm`.
- `bench/rust/*.rs`: los mismos benchmarks en Rust. No son parte del lenguaje: solo sirven para medir Rau contra Rust (`rustc` solo hace falta para `bench/contra-rust.sh`).

### Binarios y editor

Cada etiqueta de versión del repositorio (`X.Y.Z` o `vX.Y.Z`) publica `rau` para Linux y Windows x86-64 (`.github/workflows/release.yml`): los ejecutables sueltos (`rau-linux-x86_64`, que es lo que descarga [`instalar.sh`](instalar.sh), y `rau-windows-x86_64.exe`), los paquetes `.tar.gz` y `.zip`, el compilador para JavaScript (`rau_compilador.wasm`) y las sumas de comprobación (`SHA256SUMS.txt`). Para Visual Studio Code hay una extensión con resaltado, errores en vivo, autocompletado y formato en [`editores/vscode`](editores/README.md). Su gramática TextMate sirve también para otros editores, y hay una gramática [tree-sitter](editores/tree-sitter-rau/README.md) para Neovim, Helix o Zed. La web está en [`web/`](web/README.md). Las páginas de la wiki salen de `docs/` con `rau herramientas/wiki.rau` (quedan en `target/wiki`); `sh herramientas/publicar-wiki.sh` las genera y las sube a la wiki. En `wiki/` va una copia ya generada, para publicarla desde Windows con `herramientas/publicar-wiki.ps1`.

## Uso

```bash
rau ejemplos/hola.rau              # compilar a código máquina y ejecutar (en Linux)
rau comprobar ejemplos/primos.rau  # solo comprobar sintaxis y tipos
rau probar ejemplos/pruebas.rau    # ejecuta sus pruebas (las funciones `prueba_...`)
rau compilar ejemplos/hola.rau     # genera ./hola, que no necesita `rau` instalado
rau wasm ejemplos/hola.rau         # compila a WebAssembly (node hola/rau.mjs hola/programa.wasm)
rau formato programa.rau           # da formato al código (--comprobar solo avisa, --stdout lo muestra)
rau instalar                       # descarga las dependencias por git de rau.toml
rau lsp                            # servidor de lenguaje para editores
rau ayuda compilar                 # explica una orden: su uso, qué hace y un ejemplo
```

Los ejecutables salen del backend propio; con `-o programa.exe` sale un ejecutable de Windows desde cualquier sistema:

```bash
rau compilar programa.rau                  # ./programa (Linux)
rau compilar programa.rau -o programa.exe  # para Windows
```

Detalles en [`compilador/README.md`](compilador/README.md).

## El lenguaje en 1 minuto

```python
# Variables: el tipo se infiere del primer valor
edad = 25                 # entero
precio = 9.99             # decimal
nombre = "Rau"            # texto
listo = verdadero         # booleano
saldo: decimal = 100      # anotación opcional

# Condiciones
si edad >= 18 y listo:
    imprimir("Adelante,", nombre)
sino si edad > 12:
    imprimir("Casi")
sino:
    imprimir("Todavía no")

# Bucles
para i en rango(1, 6):
    si i == 3:
        continuar
    imprimir(i)

n = 0
mientras n < 10:
    n += 1

# Funciones (se pueden llamar antes de definirlas)
func area(base: decimal, altura: decimal) -> decimal:
    devolver base * altura / 2

imprimir("Área:", area(3, 4))       # los enteros se convierten a decimal solos
imprimir(sen(PI / 6), atan2(1, 1))  # trigonometría en radianes

# Textos y listas
para letra en "año":          # "a", "ñ", "o"
    imprimir(letra)
imprimir(subtexto("informe.txt", 0, 7), termina_con("informe.txt", ".txt"))

cola = ["Ana", "Luis"]
insertar(cola, 0, "Zoe")              # ["Zoe", "Ana", "Luis"]
primero = sacar(cola, 0)              # "Zoe"; quedan Ana y Luis
imprimir(primero, cola, suma([1, 2, 3]), maximo([4, 9, 2]))
```

También hay listas, diccionarios, estructuras con métodos, enumeraciones con datos y `segun`, módulos, constantes, globales, archivos, fechas, TCP y HTTP. Hasta una web: [`ejemplos/servidor/`](ejemplos/servidor/) es un servidor HTTP escrito en Rau.

Para ir paso a paso desde cero, [`docs/EMPEZAR.md`](docs/EMPEZAR.md), y después un programa completo en [`docs/TUTORIAL.md`](docs/TUTORIAL.md); cómo leer los errores, en [`docs/ERRORES.md`](docs/ERRORES.md); las dudas habituales, en [`docs/FAQ.md`](docs/FAQ.md). Si ya programas en otro lenguaje, [`docs/DESDE_OTROS.md`](docs/DESDE_OTROS.md) tiene las equivalencias en tablas. La referencia completa está en [`docs/GUIA.md`](docs/GUIA.md), la especificación (borrador) en [`docs/ESPECIFICACION.md`](docs/ESPECIFICACION.md) y hay más programas en [`ejemplos/`](ejemplos/).

## Rau para juegos

Rau es el lenguaje de [Falcon Engine](https://github.com/MixdenYT/Falcon-engine): sus scripts, sus Blueprints visuales, su compilador de Blueprints y el núcleo del motor (física 2D, rayos y búsqueda de caminos 3D) están en Rau.
- Las clases de script (`clase Jugador extiende Personaje2D:` con `cuando`, `exportar` y `esperar`) se compilan a WebAssembly.
- Con el anfitrión escrito en Rau, también se compilan a un ejecutable nativo que corre un nivel de Falcon sin Electron, con el mismo resultado bit a bit.

Todo en [`docs/JUEGOS.md`](docs/JUEGOS.md).

## Cómo funciona por dentro

```mermaid
flowchart LR
    A[código .rau] --> B[Lexer<br/>sangría → bloques]
    B --> C[Parser<br/>AST]
    C --> D[Comprobador de tipos<br/>inferencia + errores]
    D --> E[HIR tipada]
    E --> W[WebAssembly]
    W --> N[nativo.rau / arm64.rau<br/>PE y ELF sin enlazador]
```

Todo está en Rau ([`compilador/`](compilador/README.md)):

- el lexer, el parser, el comprobador y el optimizador;
- el generador de WebAssembly ([`docs/WASM.md`](docs/WASM.md)) y los backends `nativo.rau` (x86-64) y `arm64.rau`;
- la orden `rau` (`orden.rau`), el formateador, el gestor de paquetes y el servidor de lenguaje (`lsp.rau`);
- el compilador para JavaScript (`web.rau`), que es el que usa el editor de Falcon Engine;
- el runtime ([`runtime/`](runtime/)): textos, listas, diccionarios y objetos con conteo de referencias, y la biblioteca estándar.

La primera implementación estaba en Rust (un JIT con Cranelift y un motor de closures de referencia). El compilador en Rau se comprobó contra ella byte a byte hasta sustituirla, y entonces se retiró.

La clave del diseño es la **HIR**: es la frontera entre "entender el programa" y "ejecutarlo". Por qué estas decisiones: [`docs/INVESTIGACION.md`](docs/INVESTIGACION.md).

## Estado y roadmap

Rau está en **versión 0.4**: el núcleo funciona de punta a punta, pero aún no está listo para producción.

- [x] **Fase 1 — Núcleo:** lexer, parser, errores en español
- [x] **Fase 2 — Lenguaje básico:** funciones, condiciones, bucles, tipos estáticos con inferencia
- [x] **Fase 3 — Compilación nativa:** ejecutables independientes (al principio, con un JIT en Rust ya retirado)
- [x] **Fase 4 — Lenguaje real:** listas, estructuras, enumeraciones, módulos, diccionarios, biblioteca estándar y red
- [x] **Fase 5 — Velocidad máxima:** LLVM estudiado y descartado; backend propio a x86-64 y ARM64
- [x] **Fase 6 — Ecosistema:** LSP para VS Code, resaltado, formateador y gestor de paquetes
- [ ] **Fase 7 — Lanzamiento 1.0:** especificación estable
- [x] **Fase 8 — Juegos:** Rau sustituye a Águila en Falcon Engine ([`docs/JUEGOS.md`](docs/JUEGOS.md))
- [x] **Autoalojado:** compilador, runtime, orden `rau` y pruebas escritos en Rau, con punto fijo; sin nada de Rust
- [x] **Sistema:** FFI con DLL de Windows, búferes, llamadas indirectas, retrollamadas y anfitrión en Rau ([`docs/NATIVO.md`](docs/NATIVO.md))

**Lo que aún no tiene:**
- estructuras por valor, closures, genéricos ni hilos;
- FFI en Linux y en ARM64;
- binarios para macOS, y ARM64 probado.
- Los ciclos de referencias no se liberan.

Detalles en [`ROADMAP.md`](ROADMAP.md).

## Contribuir

```bash
sh herramientas/todo.sh           # construye todo desde la semilla
sh herramientas/probar-todo.sh    # pasa todas las pruebas y dice al final cuáles fallan
```

Las pruebas están escritas en Rau y las ejecuta la propia `rau`:

- `herramientas/probar-ejemplos.sh`: los ejemplos y los benchmarks contra sus salidas guardadas, en código máquina y en WebAssembly, el formato y el punto fijo (93 comprobaciones);
- `pruebas/probar.rau`: 497 casos del lenguaje (`pruebas/casos.txt`) y 650 diagnósticos exactos (`pruebas/diagnosticos.txt`);
- `pruebas/red.rau` (TCP y HTTP), `pruebas/orden.rau` (la orden `rau` desde fuera), `pruebas/lsp.rau` (368 respuestas del servidor de lenguaje) y `pruebas/documentacion.rau` (las 97 funciones integradas están documentadas);
- `web/construir.rau`, que falla si la web tiene un enlace interno roto;
- con Node: `herramientas/probar-navegador.mjs` (31 programas en Chromium, con Playwright) , `probar-compilador-web.mjs` (el compilador para JavaScript) y `probar-juegos.mjs` (las clases de juego, con un motor de juguete).

Las ideas, los errores y los programas de ejemplo son bienvenidos: abre un *issue* o un *pull request*.

## Licencia

[MIT](LICENSE) © Mixden
