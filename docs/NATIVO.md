# Ara nativo: bibliotecas del sistema

Un programa de Ara traducido a un ejecutable de Windows x64 (`nativo programa.wasm runtime.wasm programa.exe`, ver
[`compilador/README.md`](../compilador/README.md)) puede llamar a funciones de las DLL del sistema: `kernel32.dll`,
`user32.dll`, `gdi32.dll`, `opengl32.dll`…

## Sintaxis

Es una declaración `externa func` (las de [`JUEGOS.md`](JUEGOS.md) §1) con el nombre de la biblioteca delante:

```python
externa "kernel32.dll" func GetTickCount64() -> entero
externa "kernel32.dll" func MulDiv(a: entero, b: entero, c: entero) -> entero
externa "msvcrt.dll" func pow(x: decimal, y: decimal) -> decimal
externa "user32.dll" func MessageBoxW(ventana: entero, texto: entero, titulo: entero, tipo: entero) -> entero

imprimir(MulDiv(10, 6, 4), pow(2.0, 10.0))
```

Por qué así:

- `externa` ya significa «lo da otro». En WebAssembly es el anfitrión; aquí, una DLL. La biblioteca es lo único que
  cambia, así que es lo único que se añade.
- El texto va entre `externa` y `func`, como un calificador. No hace falta ninguna palabra reservada nueva, y el
  nombre de la función queda tal cual lo exporta la DLL. Así no choca con `Tipo.metodo`.
- Va en cada declaración, sin un bloque ni un «desde aquí». Cada línea se entiende sola, y juntar módulos no cambia
  de qué biblioteca sale cada función.

Reglas (las comprueba el compilador):

- Solo con `func`, y no en métodos: `externa "a.dll" tipo X` y `externa "a.dll" func T.m(este)` son errores.
- Solo `entero`, `decimal` y `booleano`, en los parámetros y en el resultado: es lo que cabe en un registro.
  - Las direcciones, los manejadores (`HWND`, `HDC`…) y los punteros son `entero`.
  - Los textos, las listas y los objetos no cruzan: viven en la memoria de WebAssembly, que la DLL no ve.
- Una función de una biblioteca no se puede declarar dos veces con distinto número de parámetros. Lo dice `nativo`
  al traducir.
- `externa "" func f()` es como `externa func f()`: es del anfitrión.

En WebAssembly la función se importa del módulo con el nombre de la biblioteca (`"user32.dll"`, `"MessageBoxW"`), en
vez de `anfitrion`. Un anfitrión de JavaScript puede darla con ese nombre.

## Cómo se llama (Windows x64)

`nativo.ara` (`funciones_de_bibliotecas`) pone una función pequeña por cada una. Recibe los argumentos como las del
anfitrión: en la pila, el último encima. Después llama a la de la DLL como pide Windows x64:

- argumentos 1 a 4: en `rcx`, `rdx`, `r8` y `r9`, o en `xmm0` a `xmm3` si son `decimal` (se mira la posición, no
  cuántos van de cada tipo);
- del 5.º en adelante: en la pila, detrás de los 32 bytes de sombra;
- la pila, alineada a 16 en la llamada;
- el resultado: de `rax`, o de `xmm0` si es `decimal`. Un `booleano` se queda con los 32 bits bajos (`mov eax, eax`).

Guarda los registros que Windows deja cambiar (`rcx`, `rdx`, `r8` a `r11`), así que para el resto del código es una
función más. Las direcciones de las funciones las pone Windows al cargar, en la tabla de importaciones (IAT) del
ejecutable. Va una tabla por biblioteca, detrás de la de kernel32.dll que usa el runtime. Esa tabla de kernel32.dll no
cambia, así que los programas sin bibliotecas salen idénticos byte a byte.

## Cuidado

- **Enteros de 32 bits.** Windows devuelve los `int`, `UINT` y `DWORD` en `eax`, y la mitad alta de `rax` no está
  definida. Hay dos salidas:
  - si es un `BOOL`, declara el resultado `booleano`;
  - si no, quédate con los 32 bits bajos: `MulDiv(a, b, c) % 4294967296` (o resta 2³² si el número puede ser
    negativo).

  Al pasar argumentos no pasa nada: la DLL solo lee los 32 bits bajos.
- **`float` (32 bits).** No hay tipo de Ara para ellos: un `decimal` va como `double`. De OpenGL, usa las funciones
  `…d` (`glVertex2d`, `glColor3d`).
- **Funciones con un número variable de argumentos** (`printf`, `wsprintfW`): no se pueden llamar. Windows pide los
  decimales en dos sitios a la vez.
- **Lo que no comprueba nada.** Ni el nombre ni la firma se comprueban contra la DLL. Si el nombre no existe, Windows
  no carga el ejecutable. Si la firma no es la de la DLL, el error sale al ejecutar.

## Qué no cubre

- **Linux (ELF) y Windows ARM64** (`arm64`): un programa con bibliotecas no se traduce. Sale el error «las funciones
  de bibliotecas … solo están en los ejecutables de Windows x64».
- **Funciones de Ara llamadas desde una DLL** (callbacks, como un `WNDPROC` propio): no se pueden escribir en Ara.
- **Punteros a la memoria de Ara.** Para pasar estructuras (`WNDCLASSEXW`, `MSG`…) hace falta un búfer de bytes en la
  memoria de la máquina. Es el paso siguiente (A2 de la fase 3 de Falcon).
- **El intérprete y el JIT** (`ara programa.ara`) no ejecutan programas con `externa`.

## Pruebas

- `el_codigo_maquina_llama_a_bibliotecas_de_windows` (`crates/ara_interprete/tests/autoalojado.rs`) traduce y
  ejecuta un programa que llama a kernel32.dll y a msvcrt.dll:
  - con enteros, decimales y booleanos;
  - con cinco argumentos (el quinto, en la pila);
  - con resultados de 32 y 64 bits.

  Comprueba también que `arm64` lo rechaza.
- Los casos de `CASOS_SINTACTICOS`, `CASOS_SEMANTICOS` y `CASOS_SEMANTICOS_CON_ERROR` comparan el árbol, la HIR, los
  errores y el WebAssembly con el compilador en Rust.
