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
  - Y los tipos de la frontera, que solo valen aquí (ver abajo): `f32`, `i32` y `u32`.
- Una función de una biblioteca no se puede declarar dos veces con distinto número de parámetros. Lo dice `nativo`
  al traducir.
- `externa "" func f()` es como `externa func f()`: es del anfitrión.

En WebAssembly la función se importa del módulo con el nombre de la biblioteca (`"user32.dll"`, `"MessageBoxW"`), en
vez de `anfitrion`. Un anfitrión de JavaScript puede darla con ese nombre.

## Tipos de la frontera: `f32`, `i32` y `u32`

Windows y OpenGL usan números de 32 bits que Ara no tiene: `float`, `int`, `UINT`, `DWORD`. En una `externa func`
(de una biblioteca o del anfitrión), un parámetro o el resultado se pueden declarar con uno de estos tipos:

| Tipo | En Ara es | Cruza como | Al volver |
|---|---|---|---|
| `f32` | `decimal` | `float` (en `xmm`, 32 bits) | el `float`, pasado a `decimal` (exacto) |
| `i32` | `entero` | los 32 bits bajos | con su signo: `-1` es `-1` |
| `u32` | `entero` | los 32 bits bajos | sin signo: `0xFFFFFFFF` es `4294967295` |

```python
externa "opengl32.dll" func glColor3f(r: f32, g: f32, b: f32)
externa "kernel32.dll" func MulDiv(a: i32, b: i32, c: i32) -> i32
externa "msvcrt.dll" func _rotl(v: u32, n: i32) -> u32

glColor3f(1, 0.5, 0)               # 0.5 va como float
imprimir(MulDiv(-10, 6, 4))        # -15
imprimir(_rotl(1, 31))             # 2147483648
```

Por qué así:

- Solo hay tipo nuevo donde hace falta: en la frontera. Dentro del programa, el valor es un `decimal` o un `entero`
  como cualquier otro, y no hay que convertir nada a mano.
- Son anotaciones, no tipos del lenguaje: `x: f32` fuera de una `externa` es «tipo desconocido». Así el lenguaje sigue
  con un solo tipo de número entero y uno decimal.
- Los nombres son los de WebAssembly y los del búfer (`poner_f32`, `leer_i32`). `u32` existe porque la mitad alta
  de un resultado de 32 bits hay que rellenarla con el signo o con ceros, y eso solo lo sabe quien declara la
  función.

En WebAssembly la importación lleva el tipo de verdad (`f32` o `i32`). El programa convierte al llamar
(`f32.demote_f64`, `i32.wrap_i64`) y al volver (`f64.promote_f32`, `i64.extend_i32_s` o `_u`). `nativo` pasa el
`float` en `xmm` con `movss` y lo recoge con `movd`.

## Cómo se llama (Windows x64)

`nativo.ara` (`funciones_de_bibliotecas`) pone una función pequeña por cada una. Recibe los argumentos como las del
anfitrión: en la pila, el último encima. Después llama a la de la DLL como pide Windows x64:

- argumentos 1 a 4: en `rcx`, `rdx`, `r8` y `r9`, o en `xmm0` a `xmm3` si son `decimal` o `f32` (se mira la
  posición, no cuántos van de cada tipo);
- del 5.º en adelante: en la pila, detrás de los 32 bytes de sombra;
- la pila, alineada a 16 en la llamada;
- el resultado: de `rax`, o de `xmm0` si es `decimal` o `f32`. Un `booleano`, un `i32` o un `u32` se queda con los
  32 bits bajos (`mov eax, eax`); el programa les pone después el signo o los ceros.

Guarda los registros que Windows deja cambiar (`rcx`, `rdx`, `r8` a `r11`), así que para el resto del código es una
función más. Las direcciones de las funciones las pone Windows al cargar, en la tabla de importaciones (IAT) del
ejecutable. Va una tabla por biblioteca, detrás de la de kernel32.dll que usa el runtime. Esa tabla de kernel32.dll no
cambia, así que los programas sin bibliotecas salen idénticos byte a byte.

## Llamadas indirectas: `ara:indirecta`

Muchas funciones no se importan por su nombre: su dirección se pide en tiempo de ejecución (`GetProcAddress`,
`wglGetProcAddress` para OpenGL moderno, las tablas de métodos de COM). Para llamarlas se declara su firma con la
«biblioteca» `ara:indirecta`, con un parámetro más delante: la dirección.

```python
externa "kernel32.dll" func GetProcAddress(modulo: entero, nombre: entero) -> entero
externa "ara:indirecta" func llamar_muldiv(f: entero, a: i32, b: i32, c: i32) -> i32

f = GetProcAddress(kernel32, direccion(b, 0))   # «MulDiv», en un búfer
imprimir(llamar_muldiv(f, -10, 6, 4))           # -15, como MulDiv(-10, 6, 4)
```

- El nombre (`llamar_muldiv`) es del programa: no se busca en ninguna DLL. Puede haber tantas como firmas distintas
  haga falta, y una sirve para todas las funciones con esa firma.
- La dirección va en el primer parámetro, que tiene que ser `entero`. Lo comprueba `nativo`.
- Lo demás es igual que una función de una DLL: los mismos tipos (también `f32`, `i32` y `u32`), los mismos
  registros y la misma pila. Solo cambia `call qword [IAT]` por `call rax`, con la dirección en `rax`.
- Un método de COM es lo mismo: la dirección se lee de la tabla del objeto (`cargar_i64`) y el objeto va como primer
  argumento de la función.
- Una dirección mala cierra el programa, como en C.

Por qué así: una llamada indirecta es una externa a la que le falta la dirección. Con `externa` ya se declaran las
firmas, los tipos de la frontera y la convención, así que basta con decir de dónde sale la dirección. `ara:` marca lo
que da el propio ejecutable, como `ara:memoria`. Un tipo de función en el lenguaje (`func(i32) -> i32` como valor)
sería más general, pero haría falta en el comprobador, en los dos generadores y en el intérprete, y no lo pide nada
más.

## Funciones de Ara para una DLL: `retrollamada(f)`

Algunas funciones de Windows piden una función propia a la que llamar: la función de ventana (`WNDPROC`),
`EnumWindows`, `qsort`. `retrollamada(f)` da la dirección de la función `f` del programa, lista para que la llame
una DLL con la convención de Windows x64:

```python
externa "msvcrt.dll" func qsort(base: entero, n: entero, ancho: entero, comparar: entero)

func comparar(a: entero, b: entero) -> entero:
    devolver leer_i32(Bufer(a, 4), 0) - leer_i32(Bufer(b, 4), 0)

qsort(direccion(b, 0), 10, 4, retrollamada(comparar))
```

Reglas (las comprueba el compilador):

- `f` es el nombre de una función del programa (no un método ni una expresión).
- Solo recibe y devuelve `entero`, `decimal` y `booleano`. Un `decimal` llega en `xmm` como `double`.
- Una misma función da siempre la misma dirección.
- `retrollamada` es una función integrada: su nombre queda reservado.

Por qué así: lo que se le da a la DLL es una dirección, y en Ara las direcciones son `entero`. No hace falta un tipo de
función en el lenguaje: la firma ya la tiene `f`. Es una función integrada (como `largo`) y no una declaración,
porque se usa donde hace falta la dirección, igual que `&f` en C.

### Cómo funciona

- El comprobador la convierte en una externa sin argumentos de `ara:retrollamada`, que se importa con el nombre de la
  función. El generador exporta además una envoltura de `f` con los tipos de la frontera (como las de las clases de
  los juegos), con el nombre `ara:retrollamada.f`. Un anfitrión de JavaScript podría usarla igual.
- `nativo` no traduce la envoltura: mira sus tipos y a qué función llama. En su lugar pone dos trozos de código:
  - la externa, que devuelve la dirección del segundo (`lea rax, [rip + 1]; ret`);
  - lo que llama la DLL. Guarda lo que Windows pide conservar (`rbx`, `rbp`, `rsi`, `rdi`, `r12` a `r15` y `xmm6` a
    `xmm15`), deja la pila alineada a 16 y pasa los argumentos (de `rcx`, `rdx`, `r8`, `r9`, `xmm0` a `xmm3` y la
    pila, detrás de la sombra) a donde los espera una función de Ara. Al volver pone el resultado en `rax` o en
    `xmm0`.
- Una función de Ara necesita tres registros fijos: la memoria (`r15`), el contexto (`r14`) y la profundidad de las
  llamadas (`r9`), y la DLL puede haberlos cambiado. Si el programa usa `retrollamada`, el ejecutable reserva 24 bytes
  en sus datos: el arranque guarda ahí `r14` y `r15`, y cada llamada a una DLL guarda `r9`. El código que llama la
  DLL los recupera de ahí. Los programas sin `retrollamada` no cambian.

### Cuidado

- **Enteros de 32 bits.** Windows pasa los `UINT` y los `int` con la mitad alta sin definir. Si `f` recibe uno
  (como el `msg` de un `WNDPROC`), quédate con los 32 bits bajos: `msg % 4294967296`. Un `booleano` sí llega bien.
- **Un solo hilo.** La DLL tiene que llamar a `f` desde el hilo del programa y mientras el programa está dentro de una
  llamada a una DLL (como hace `DispatchMessageW` con la función de ventana). Si la llama otro hilo, o más tarde, los
  registros fijos guardados no valen. Las fibras de Windows (`CreateFiber` con `retrollamada(f)` y `SwitchToFiber`)
  sí valen: corren en el mismo hilo y `f` empieza dentro de `SwitchToFiber`, y cada llamada a una DLL guarda y
  recupera su `r9` en su propia pila (ver el anfitrión de abajo).
- **Un error en `f`** (un índice fuera de una lista, por ejemplo) acaba el programa al volver de `f`, con su mensaje y
  la salida 1, como un error en el programa principal. La DLL no sigue: con un resultado sin sentido no podría, y si
  la llamó una fibra, al volver se cerraría el hilo sin decir nada.

## Un anfitrión escrito en Ara

Las declaraciones `externa` de [`JUEGOS.md`](JUEGOS.md) son lo que da el anfitrión, y en WebAssembly el anfitrión es
JavaScript (Falcon Engine). En un ejecutable no hay JavaScript: el anfitrión puede ser el propio programa, escrito en
Ara. Hacen falta tres cosas, y sirven a cualquier programa, no solo a Falcon:

**1. Implementar una externa: `externa func ...:` con cuerpo.** Si el programa declara una externa del anfitrión sin
cuerpo (por ejemplo en el archivo de la API, el `motor.ara` de Falcon) y otra vez con cuerpo, el cuerpo la implementa.
Las llamadas van a esa función, y la externa no se importa:

```python
externa tipo Nodo
externa propiedad Nodo.y: decimal
externa func Nodo.mover(este, vx: decimal)
externa func Nodo.mover(este, vx: decimal, vy: decimal)    # otra aridad: puede quedarse sin implementar

global ys: lista[decimal] = [0.0, 3.0]

externa func Nodo.mover(este, vx: decimal):    # la de 1 dato
    imprimir("mover", entero(este), vx)
externa func Nodo.y(este) -> decimal:          # lee la propiedad `y`
    devolver ys[entero(este)]
externa func Nodo.y(este, v: decimal):         # la cambia (`yo.y = 2.0`, `yo.y += 1.0`)
    ys[entero(este)] = v
externa func esperar(segundos: decimal):       # también `esperar` (ver 3)
    ...
```

- El cuerpo tiene el mismo número de parámetros y los mismos tipos que la declaración; si no, es un error («el
  cuerpo de `Nodo.mover` no tiene los tipos de su declaración»). Una externa con dos cuerpos, un cuerpo sin
  declaración o el de una función de una biblioteca (`externa "x.dll" func`) también son errores.
- Una propiedad `Tipo.p` se implementa con dos: `Tipo.p(este) -> T` la lee y `Tipo.p(este, valor: T)` la cambia.
- La función se llama como lo que se importaría (`Nodo.mover#2`, `Nodo.y=`); así sale en la HIR.
- Lo que no se implementa sigue siendo una importación. En WebAssembly la da el anfitrión de JavaScript; un ejecutable
  que la llame no se traduce: «el programa pide `Nodo.mover#3` al anfitrión, y un ejecutable no tiene anfitrión:
  impleméntala en Ara con `externa func ...:` y su cuerpo».
- **Manejadores.** Un objeto del anfitrión es un número: `entero(nodo)` lo da y `Nodo(n)` (cualquier tipo externo)
  hace el objeto con ese número. No cuestan nada: dentro del programa ya es un entero.

**2. Crear y avisar a las clases de script.** El anfitrión de JavaScript usa `Clase.crear` y `Clase.cuando.evento#n`.
En Ara:

- `Jugador(yo)` crea el objeto de la clase de script `Jugador` unido a `yo` (un objeto de su tipo base), con sus
  campos a su valor inicial.
- `avisar(objeto, "evento", datos...)` ejecuta en orden los `cuando evento` de la clase del objeto, con sus filtros
  (`cuando se_pulsa("saltar")`). Si la clase no tiene ninguno, no hace nada. El evento va escrito tal cual y los datos
  son los de su `externa evento`.
- Los dos se usan en funciones y en el código del programa; no en un `cuando` ni en el valor inicial de un campo o de
  una global, que se comprueban antes que las clases.
- `avisar` va a una función que se crea la primera vez (`Jugador.avisar.toca`). Los programas que no lo usan salen
  iguales.

**3. `esperar`** (`cuando toca(otro): ... esperar(0.4) ...`). En WebAssembly el evento se suspende con JSPI. Un
anfitrión en Ara la implementa con `externa func esperar(segundos: decimal):` y puede hacer lo mismo con fibras de
Windows: cada evento corre en una fibra (`CreateFiber(0, retrollamada(f), 0)` y `SwitchToFiber`); `esperar` apunta la
fibra y su hora y vuelve a la principal, y el anfitrión la reanuda cuando pasa ese tiempo. Las variables del evento
siguen vivas en la pila de la fibra. Así lo hace Falcon Engine (`src/motor/ara/anfitrion2d.ara`).

Por qué así:

- **Lo que falta es un anfitrión, no otro lenguaje.** Las clases de script ya se compilan a funciones normales
  (`Clase.crear`, `Clase.cuando.evento#n`). Faltaba poder dar las externas desde Ara y llamar a las clases desde
  Ara. Con esto, el mismo código de juego compila a WebAssembly (anfitrión de JavaScript, sin cambios: mismo módulo,
  mismas importaciones y exportaciones si no hay cuerpos) y a un ejecutable (anfitrión en Ara).
- **Alternativas que se descartaron:**
  - *Un paso que convierta las clases en código normal con una tabla de eventos, solo para `nativo`.* Las clases ya
    son código normal: la tabla es lo único que falta, y `avisar` la da sin un modo aparte del compilador. Además
    seguirían faltando las externas.
  - *Enlazar en `nativo` el programa con un segundo módulo de WebAssembly que exporte las externas.* Los dos módulos
    tendrían que compartir memoria, datos y runtime, y el anfitrión no podría declarar exportaciones con esos nombres
    (`Nodo.mover#2`) ni importar las de las clases; haría falta otra sintaxis y otro enlazador.
  - *Un archivo de la API distinto para nativo, con `estructura Nodo` en vez de `externa tipo Nodo`.* Las clases solo
    extienden tipos externos, y la API son 24 tipos con herencia que una estructura no tiene.
- **`externa` con cuerpo, y no `func Nodo.mover(...)`.** Reutiliza lo de las declaraciones: nombres con punto, `este`
  sin tipo, varias aridades y los tipos. Y se lee como lo que es: la externa, dada aquí.

## Cuidado

- **Enteros de 32 bits.** Windows devuelve los `int`, `UINT` y `DWORD` en `eax`, y la mitad alta de `rax` no está
  definida. Declara el resultado `i32` (`int`, `LONG`), `u32` (`UINT`, `DWORD`) o `booleano` (`BOOL`). Con `entero`
  la mitad alta llega tal cual.
- **`float`.** Declara el parámetro o el resultado `f32`. Con `decimal` va un `double`.
- **Funciones con un número variable de argumentos** (`printf`, `wsprintfW`): no se pueden llamar. Windows pide los
  decimales en dos sitios a la vez.
- **Lo que no comprueba nada.** Ni el nombre ni la firma se comprueban contra la DLL. Si el nombre no existe, Windows
  no carga el ejecutable. Si la firma no es la de la DLL, el error sale al ejecutar.

## Qué no cubre

- **Linux (ELF) y Windows ARM64** (`arm64`): un programa con bibliotecas no se traduce. Sale el error «las funciones
  de bibliotecas … solo están en los ejecutables de Windows x64».
- **Funciones de Ara con `f32`, `i32` o `u32`, o con textos, listas u objetos,** no se pueden dar a una DLL.
- **Punteros a la memoria de Ara.** Una DLL no puede leer un texto, una lista ni un objeto de Ara. Lo que necesite
  leer o escribir va en un búfer (ver abajo).
- **El intérprete y el JIT** (`ara programa.ara`) no ejecutan programas con `externa`.

## Búfer de bytes

Las estructuras de Windows (`WNDCLASSEXW`, `MSG`, `PIXELFORMATDESCRIPTOR`…), los textos UTF-16 y los resultados que
una función escribe en una dirección van en un búfer de bytes. Está en la memoria de la máquina, no en la de Ara. Lo
da el módulo [`ejemplos/nativo/bufer.ara`](../ejemplos/nativo/bufer.ara), escrito en Ara. Se copia junto al programa
y se importa:

```python
importar nativo.bufer

externa "kernel32.dll" func lstrlenW(t: entero) -> entero

b = bufer(64)                         # 64 bytes a cero (HeapAlloc)
poner_i32(b, 0, -5)                   # también poner_u8, poner_u16, poner_i64, poner_f32
poner_f32(b, 4, 0.5)                  # un decimal de 32 bits (float), redondeado
n = poner_texto_ancho(b, 8, "ñandú")  # UTF-16 acabado en 0; devuelve los bytes que ocupa (también poner_texto: UTF-8)
imprimir(lstrlenW(direccion(b, 8)))   # la dirección del byte 8, para la DLL: 5
imprimir(leer_i32(b, 0), leer_f32(b, 4))
soltar_bufer(b)                       # HeapFree
```

- Cada `poner_…` y `leer_…` comprueba que los bytes caben en el búfer. Si no, el programa acaba con un error
  («búfer: los bytes 2 a 5 no caben en 4»). La dirección que se pasa a una DLL no se comprueba: la DLL puede
  escribir fuera si se le da un tamaño mayor.
- Los números van como los guarda x86-64: el byte de menos peso, primero. `leer_i32` da el número con signo;
  `leer_u8` y `leer_u16`, sin signo.

Debajo hay unas funciones que da el propio ejecutable: la «biblioteca» `ara:memoria`. No es una DLL, y su código va
dentro del ejecutable:

| Función | Qué hace |
|---|---|
| `cargar_u8(dir) -> entero`, `cargar_i32`, `cargar_i64` | lee 1, 4 u 8 bytes (`movzx`, `movsxd`, `mov`) |
| `cargar_f32(dir) -> decimal` | lee un float (`cvtss2sd`) |
| `guardar_u8(dir, v: entero)`, `guardar_i32`, `guardar_i64` | escribe los 1, 4 u 8 bytes bajos de `v` |
| `guardar_f32(dir, v: decimal)` | escribe un float (`cvtsd2ss`, redondeado al más cercano) |

No comprueban nada: una dirección mala cierra el programa. `nativo` comprueba sus nombres y sus tipos. Úsalas a
través del búfer.

## Ejemplo: una ventana con OpenGL

[`ejemplos/ventana_triangulo.ara`](../ejemplos/ventana_triangulo.ara) abre una ventana de Win32 y dibuja un
triángulo con OpenGL 1.1. Solo usa las DLL del sistema y el búfer:

- **La ventana.** `RegisterClassExW` y `CreateWindowExW`. La función de ventana es `DefWindowProcW`: su dirección se
  pide con `GetProcAddress`.
- **El bucle.** `PeekMessageW`, `TranslateMessage` y `DispatchMessageW`. Acaba cuando `IsWindow` da 0, al cerrar la
  ventana.
- **OpenGL.** `ChoosePixelFormat`, `SetPixelFormat`, `wglCreateContext` y `wglMakeCurrent`. Cada fotograma:
  `glClear`, `glBegin`, `glColor3d`, `glVertex2d`, `glEnd` y `SwapBuffers`.

![La ventana del ejemplo, con el triángulo](img/ventana_triangulo.png)

## Ejemplo: un cubo con OpenGL moderno

[`ejemplos/ventana_cubo.ara`](../ejemplos/ventana_cubo.ara) junta todo lo anterior:

- **Función de ventana en Ara.** `ventana_proc` atiende `WM_PAINT`, `WM_CLOSE` y `WM_DESTROY`, y pasa lo demás a
  `DefWindowProcW`. Va en `WNDCLASSEXW` con `retrollamada(ventana_proc)`, y Windows la llama desde
  `DispatchMessageW`. El bucle acaba cuando `WM_DESTROY` marca la ventana como cerrada.
- **OpenGL moderno.** El contexto de `wglCreateContext` es de compatibilidad, y con el controlador de este equipo da
  OpenGL 4.6. Las funciones de OpenGL 2.0 en adelante (`glCreateShader`, `glBufferData`, `glVertexAttribPointer`,
  `glUniformMatrix4fv`…) se piden con `wglGetProcAddress` y se llaman con `ara:indirecta`. Basta una declaración
  por forma de firma (`gl_u`, `gl_uu`, `gl_uiee`…).
- **Datos en `float`.** Los 36 vértices (posición y color) van en un búfer con `poner_f32`. La matriz la calcula el
  programa con `sen`, `cos` y `tan` y sube en cada fotograma. `glClearColor` recibe `f32`.
- **Cierre.** A los 5 segundos el programa se manda `WM_CLOSE` (`PostMessageW`) y su función de ventana destruye la
  ventana. También se cierra a mano.

![El cubo del ejemplo](img/ventana_cubo.png)

La captura sale del búfer trasero de OpenGL (`glReadPixels`, a un BMP y de ahí a PNG). No sale de la pantalla porque
en este equipo, sin sesión a la vista, una captura de pantalla sale negra. El código que la toma no está en el
ejemplo.

## Pruebas

- `el_codigo_maquina_llama_a_bibliotecas_de_windows` (`crates/ara_interprete/tests/autoalojado.rs`) traduce y
  ejecuta un programa que llama a kernel32.dll y a msvcrt.dll:
  - con enteros, decimales y booleanos;
  - con cinco argumentos (el quinto, en la pila);
  - con resultados de 32 y 64 bits;
  - con `f32`, `i32` y `u32` (sqrtf, powf, labs, _rotl y _rotr de msvcrt.dll).

  Comprueba también que `arm64` lo rechaza.
- `el_codigo_maquina_llama_a_una_direccion` llama con `ara:indirecta` a MulDiv, powf, pow y MultiByteToWideChar
  (6 argumentos) por la dirección que da GetProcAddress, y compara con la llamada directa.
- `el_codigo_maquina_da_funciones_a_una_dll` da funciones de Ara a qsort (msvcrt.dll) y a EnumWindows (user32.dll),
  y llama a una con seis argumentos (decimales, un booleano y dos en la pila) por `ara:indirecta`, que a su vez llama a
  una DLL. Comprueba también que `arm64` la rechaza.
- `el_codigo_maquina_usa_un_anfitrion_en_ara` traduce y ejecuta un programa con una clase de script y su anfitrión
  en Ara: externas con cuerpo (métodos, una propiedad leída y cambiada con `+=`, `esperar`), `Jugador(yo)`,
  `avisar` con dos `cuando` del mismo evento, y `Nodo(n)`/`entero(nodo)`. Comprueba también el error de una externa
  sin cuerpo que se usa y que un error dentro de una fibra acaba el programa con su mensaje.
- Las externas con cuerpo, `Clase(yo)` y `avisar` también están en `CASOS_SINTACTICOS`, `CASOS_SEMANTICOS` y
  `CASOS_SEMANTICOS_CON_ERROR`: el mismo árbol, la misma HIR, los mismos errores y el mismo WebAssembly en los dos
  compiladores.
- `el_codigo_maquina_usa_un_bufer_de_bytes` prueba el búfer:
  - enteros de 8, 16, 32 y 64 bits, floats y textos UTF-16 con caracteres fuera del plano básico;
  - funciones de kernel32.dll que leen o escriben en él (`lstrlenW`, `QueryPerformanceFrequency`,
    `MultiByteToWideChar`, con 6 argumentos);
  - el error al escribir fuera.
- Los ejemplos de `ejemplos/nativo/`, `ejemplos/ventana_triangulo.ara` y `ejemplos/ventana_cubo.ara` no se ejecutan en las pruebas que comparan con
  WebAssembly (`solo_windows_x64`). Sí se comprueban su árbol, su HIR y su WebAssembly contra el compilador en Rust.
- Los casos de `CASOS_SINTACTICOS`, `CASOS_SEMANTICOS` y `CASOS_SEMANTICOS_CON_ERROR` comparan el árbol, la HIR, los
  errores y el WebAssembly con el compilador en Rust.
