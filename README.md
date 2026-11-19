<div align="center">

# 🦜 Ara

**Un lenguaje de programación en español, con la sencillez de Python y la velocidad de un lenguaje compilado.**

[![CI](https://github.com/MixdenYT/ara/actions/workflows/ci.yml/badge.svg)](https://github.com/MixdenYT/ara/actions/workflows/ci.yml)
![Versión](https://img.shields.io/badge/versión-0.3.0-blue)
![Licencia](https://img.shields.io/badge/licencia-MIT-green)
![Hecho con Rust](https://img.shields.io/badge/hecho%20con-Rust-orange)

</div>

```python
func fibonacci(n: entero) -> entero:
    si n < 2:
        devolver n
    devolver fibonacci(n - 1) + fibonacci(n - 2)

para i en rango(10):
    imprimir("fib(" + texto(i) + ") =", fibonacci(i))
```

*Ara* es el nombre científico del guacamayo: un pájaro colorido, latinoamericano… y rápido.

---

## ¿Por qué Ara?

Python es el lenguaje más querido para aprender y para escribir rápido, pero tiene dos problemas para quien habla español: **está en inglés** y **es lento**. Ara resuelve los dos sin sacrificar lo que hace bueno a Python.

| | Python | Ara |
|---|---|---|
| Palabras clave | En inglés | **En español** (`si`, `mientras`, `para`, `devolver`…) |
| Sintaxis | Sangría, sin llaves | **Igual**: sangría, sin llaves, sin punto y coma |
| Tipos | Se comprueban al ejecutar | **Se comprueban al compilar**, antes de que el programa falle |
| Anotar tipos | Opcional (y se ignoran) | Solo en parámetros; el resto **se infiere** |
| Errores | En inglés, a veces crípticos | **En español**, señalando el código y con una sugerencia |
| `1 + "a"` | Falla al ejecutar esa línea | Error de compilación, con la solución |
| Desbordamiento de enteros | Enteros ilimitados (lentos) | Enteros de 64 bits **con detección de desbordamiento** |
| Hilos | GIL (un hilo a la vez) | Un solo hilo por ahora (el recuento de referencias no es atómico); un servidor atiende varias conexiones a la vez con `tcp_esperar` |
| Ejecución | Intérprete de bytecode | **Compilación JIT a código máquina** con Cranelift |

## En qué destaca

**🚀 Los tipos se resuelven una sola vez, no en cada operación.** CPython guarda cada número en una "caja" con su tipo y, cada vez que suma, pregunta: *¿qué eres?, ¿entero?, ¿texto?* Ara lo decide al compilar. En ejecución, `a + b` entre enteros es una suma de `i64`, sin cajas ni preguntas.

**🧠 Escribes como en Python.** No hay que declarar el tipo de cada variable: `edad = 25` ya es un `entero` y Ara lo recuerda. Solo los parámetros de las funciones llevan tipo, que además sirven como documentación.

**🩺 Errores que te enseñan.** Ara muestra *todos* los errores a la vez, en español, apuntando al lugar exacto:

```
Error: no se puede usar `+` entre texto y entero
   ╭─[ ejemplos/errores.ara:6:10 ]
   │
 6 │ imprimir("Edad: " + edad)
   │          ───────┬───────
   │                 ╰───────── tipos incompatibles
   │
   │ Help: inserta el valor dentro del texto, por ejemplo: `"edad: {edad}"`
───╯
```

**🔒 Seguro por defecto.** Ni conversiones mágicas a verdadero/falso (`si x:` exige un booleano), ni variables que cambian de tipo, ni desbordamientos silenciosos.

**🌎 Pensado en español de verdad.** Los identificadores aceptan tildes y `ñ` (`año`, `número`), y la semántica de la aritmética coincide con la de Python (`-7 // 2 == -4`).

## Rendimiento

Ara compila **el programa completo a código máquina nativo** justo antes de ejecutarlo (JIT, con [Cranelift](https://cranelift.dev)): funciones, código de nivel superior, textos, listas, estructuras, enumeraciones e `imprimir`.

Resultados con el mejor de 5 intentos, contando el arranque del proceso, frente a CPython 3.12 y frente al mismo algoritmo en C (`gcc -O2`):

| Benchmark | CPython 3.12 | **Ara** | C (`gcc -O2`) | Ara frente a Python |
|---|---|---|---|---|
| `fibonacci(32)` recursivo | 0,182 s | **0,025 s** | 0,004 s | **≈7× más rápido** |
| Contar primos < 200 000 | 0,251 s | **0,017 s** | 0,020 s | **≈15× más rápido** |
| Serie de π (5 millones de términos) | 0,260 s | **0,009 s** | — | **≈29× más rápido** |
| Criba de primos con lista de 5 millones | 1,334 s | **0,086 s** | — | **≈15× más rápido** |
| Textos y conversiones | 0,090 s | **0,022 s** | — | **≈4× más rápido** |
| Bandada: una estructura con listas, como en un juego¹ | 0,764 s | **0,043 s** | — | **≈18× más rápido** |

¹ `bench/bandada.ara`, medido más tarde en otra máquina (por eso no se compara con las filas de arriba): campos que son listas, recorridos dentro de un método. Antes de que el compilador leyera los campos sin contar referencias tardaba 0,185 s (≈4× más rápido que Python).

Todas las salidas coinciden con las de Python hasta el último decimal. En bucles con aritmética, Ara queda entre 0,9 y 1,4 veces lo que da C compilado con LLVM (`clang -O2`) con las mismas comprobaciones de desbordamiento, índices y división con redondeo de Python; el detalle, y por qué no hay backend LLVM, está en [`docs/LLVM.md`](docs/LLVM.md). Comprobar un programa y generar su código máquina tarda alrededor de 1 ms en estos benchmarks ([`docs/AOT.md`](docs/AOT.md)).

El motor se eligió comparando siete alternativas (recorrer el árbol, closures, máquina virtual de registros y JIT, con y sin superinstrucciones); el detalle está en [`docs/INVESTIGACION.md`](docs/INVESTIGACION.md). Para repetir la medición: `python3 bench/correr.py '[["python3",["python3"]],["ara",["./target/release/ara"]]]'`.

## Instalación

Necesitas [Rust](https://rustup.rs) 1.85 o superior.

```bash
git clone https://github.com/MixdenYT/ara.git
cd ara
cargo install --path crates/ara_cli
```

### Binarios y editor

Cada etiqueta `vX.Y.Z` del repositorio publica binarios de `ara` para Linux, macOS (Intel y Apple Silicon) y Windows (`.github/workflows/release.yml`), con sumas de comprobación. Para Visual Studio Code hay una extensión con resaltado, errores en vivo, autocompletado y formato en [`editores/vscode`](editores/README.md) (su gramática TextMate sirve también para otros editores), y una gramática [tree-sitter](editores/tree-sitter-ara/README.md) para Neovim, Helix o Zed. La web está en [`web/`](web/README.md).

## Uso

```bash
ara ejemplos/hola.ara              # ejecutar
ara comprobar ejemplos/primos.ara  # solo comprobar sintaxis y tipos
ara compilar ejemplos/hola.ara     # genera ./hola, un ejecutable que no necesita `ara`
ara wasm ejemplos/hola.ara         # compila a WebAssembly (carpeta hola/; se ejecuta con node hola/ara.mjs hola/programa.wasm)
ara formato programa.ara           # da formato al código (--comprobar solo avisa, --stdout lo muestra)
ara instalar                       # descarga las dependencias por git de ara.toml (ver la guía)
ara lsp                            # servidor de lenguaje para editores (errores en vivo y formato; ver editores/)
ara --tiempo bench/primos.ara      # ver cuánto tarda cada fase
```

## El lenguaje en 1 minuto

```python
# Variables: el tipo se infiere del primer valor
edad = 25                 # entero
precio = 9.99             # decimal
nombre = "Ara"            # texto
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

imprimir("Área:", area(3, 4))   # los enteros se convierten a decimal solos
```

Hasta una web: [`sitio_mixden/`](sitio_mixden/) es un servidor HTTP escrito en Ara que sirve una página personal (se compila a un ejecutable y trae un `Dockerfile`).

La referencia completa está en [`docs/GUIA.md`](docs/GUIA.md), la especificación formal (borrador) en [`docs/ESPECIFICACION.md`](docs/ESPECIFICACION.md) y hay más programas en [`ejemplos/`](ejemplos/).

## Cómo funciona por dentro

```mermaid
flowchart LR
    A[código .ara] --> B[Lexer<br/>sangría → bloques]
    B --> C[Parser<br/>AST]
    C --> D[Comprobador de tipos<br/>inferencia + errores]
    D --> E[HIR tipada<br/>operaciones especializadas]
    E --> G[JIT Cranelift<br/>todo el programa → código máquina]
    E --> W[WebAssembly<br/>navegador, Node y Falcon Engine]
    E -. pruebas .-> F[Closures tipadas<br/>motor de referencia]
```

| Crate | Qué hace |
|---|---|
| [`ara_sintaxis`](crates/ara_sintaxis) | Lexer con sangría significativa (el algoritmo de pila de Python) y parser de descenso recursivo escrito a mano |
| [`ara_semantica`](crates/ara_semantica) | Comprobación de tipos, inferencia de variables y bajada a la **HIR**: variables convertidas en ranuras numéricas y cada operación especializada por tipo |
| [`ara_interprete`](crates/ara_interprete) | Compila el programa a código máquina con Cranelift, con comprobación de desbordamiento, división entre cero y recursión, textos, listas y estructuras con conteo de referencias. Incluye un motor de referencia de closures (sin listas, estructuras ni enumeraciones) para verificar el JIT en las pruebas |
| [`ara_runtime`](crates/ara_runtime) | El runtime que comparten los dos backends: textos, listas, diccionarios y objetos con conteo de referencias, `imprimir` y la biblioteca estándar. Se compila también a WebAssembly |
| [`ara_wasm`](crates/ara_wasm) | Compila la HIR a WebAssembly (`ara wasm`) con las mismas comprobaciones que el JIT, y el cargador de JavaScript ([`docs/WASM.md`](docs/WASM.md)) |
| [`ara_web`](crates/ara_web) | El compilador entero compilado a WebAssembly, con una API de C para JavaScript: así el editor de Falcon Engine compila los scripts sin instalar nada ([`docs/JUEGOS.md`](docs/JUEGOS.md#4-ara-dentro-de-falcon-engine)) |
| [`ara_lsp`](crates/ara_lsp) | Servidor de lenguaje (LSP) mínimo sobre [lsp-server](https://crates.io/crates/lsp-server): publica los errores mientras se escribe y da formato al documento |
| [`ara_paquetes`](crates/ara_paquetes) | `ara.toml`: dependencias por ruta o por git y su descarga con `ara instalar` |
| [`ara_cli`](crates/ara_cli) | La orden `ara` y los informes de error con [ariadne](https://github.com/zesterer/ariadne) |

La clave del diseño es la **HIR**: es la frontera entre "entender el programa" y "ejecutarlo". El JIT y el motor de referencia leen exactamente la misma HIR. Las pruebas exigen que ambos den siempre el mismo resultado y que el JIT no deje ningún texto sin liberar.

¿Por qué estas decisiones? Lo explica [`docs/INVESTIGACION.md`](docs/INVESTIGACION.md).

## Estado y roadmap

Ara está en **versión 0.3**: el núcleo funciona de punta a punta, pero aún no está listo para producción.

- [x] **Fase 1 — Núcleo:** lexer, parser, errores en español
- [x] **Fase 2 — Lenguaje básico:** funciones, `si`/`sino si`/`sino`, `mientras`, `para … en rango`, tipos estáticos con inferencia
- [x] **Fase 3 — Compilación nativa:** todo el programa se compila a código máquina con Cranelift y `ara compilar` genera ejecutables independientes
- [x] **Fase 4 — Lenguaje real:** listas, interpolación, estructuras, enumeraciones, módulos, constantes, globales, diccionarios, biblioteca estándar y red
- [x] **Fase 5 — Velocidad máxima:** estudiado LLVM y descartado por ahora ([`docs/LLVM.md`](docs/LLVM.md)); sus trucos útiles ya están en Cranelift
- [x] **Fase 6 — Ecosistema:** LSP para VS Code, resaltado, formateador y gestor de paquetes
- [ ] **Fase 7 — Lanzamiento 1.0:** especificación estable y vídeo
- [x] **Fase 8 — Juegos:** Ara sustituye a Águila en [Falcon Engine](https://mixden.net/falcon-engine/), compilado a WebAssembly ([`docs/WASM.md`](docs/WASM.md)): el juego, el editor, los juegos exportados, los Blueprints, las plantillas y la Academia usan Ara, y los proyectos de Águila se convierten al abrirlos ([`docs/JUEGOS.md`](docs/JUEGOS.md))

Detalles en [`ROADMAP.md`](ROADMAP.md).

## Contribuir

```bash
cargo test     # 196 pruebas: lexer, tipos, semántica de Python, errores, textos, listas, estructuras, listas de listas, diccionarios, enumeraciones, módulos, constantes, globales, optimizador, formateador, JIT y fugas de memoria
```

Las ideas, los errores y los programas de ejemplo son bienvenidos: abre un *issue* o un *pull request*.

## Licencia

[MIT](LICENSE) © Mixden
