# Rau para juegos

Estado: hecho (fase 8). El lenguaje (secciones 1 a 3) es de la parte 2; la conexión con Falcon (sección 4), de las partes 3 y 4; el conversor y las medidas (secciones 5 y 6), de la parte 5. Las pruebas del lenguaje estaban en la implementación en Rust, con un motor de juguete en Node, y se retiraron con ella: ya no hay motor de juguete en este repositorio. Hoy las clases de los juegos las cubren `herramientas/probar-compilador-web.mjs` (compila un proyecto de juego con el compilador para JavaScript y ejecuta lo compilado en Node) y los diagnósticos de `pruebas/diagnosticos.txt` (los errores de `externa`, `clase` y `cuando`); las de Falcon están en `pruebas/rau.test.js` de Falcon Engine.

Objetivo: que los scripts de [Falcon Engine](https://mixden.net/falcon-engine/) se escriban en Rau en vez de en Águila, compilados a WebAssembly ([`WASM.md`](WASM.md)), sin perder lo que hace cómodo a Águila:

- clases que dan comportamiento a un nodo;
- eventos `cuando`;
- `esperar` dentro de un evento;
- llamar a lo del nodo sin escribir `yo.` delante.

Rau no sabe nada de Falcon. Lo que añade es general:

1. **Declaraciones `externa`**: tipos, funciones, métodos, propiedades y eventos que da el **anfitrión** (el programa que carga el módulo de WebAssembly). Falcon declara su API en un archivo de Rau (`motor.rau`) que se compila junto a los scripts.
2. **Clases de script**: `clase Jugador extiende Personaje2D:`, con campos, `exportar`, `cuando` y funciones.
3. **`esperar` sin parar el programa**, con la integración de promesas de WebAssembly (JSPI).

## 1. Declaraciones `externa`

```python
externa tipo Nodo                                   # un objeto del anfitrión (en Rau, un manejador opaco)
externa func se_pulsa(accion: texto) -> booleano    # función del anfitrión
externa func Nodo.mover(este, vx: decimal)          # método
externa func Nodo.mover(este, vx: decimal, vy: decimal)   # otra aridad del mismo método
externa propiedad Nodo.x: decimal                   # se lee y se asigna (`n.x`, `n.x = 3`, `n.x += 1`)
externa evento se_actualiza(delta: decimal)         # un evento al que pueden responder las clases
```

- `externa` es palabra reservada. `tipo`, `propiedad` y `evento` solo tienen ese sentido justo detrás de `externa`, así que se pueden seguir usando como nombres.
- Detrás de un punto (`yo.y`, `Nodo.y`), en los campos de las estructuras y en los parámetros de las declaraciones se pueden usar `y` y `o` como nombres, aunque sean palabras reservadas: la API de un motor tiene propiedades `y`.
- **Tipos externos:** un valor de tipo externo es un manejador (un entero que da el anfitrión). Se puede guardar en variables, campos, listas y diccionarios, comparar con `==` y `!=`, y pasar a funciones. No tiene conteo de referencias: su vida la lleva el anfitrión.
- **Aridad:** una función o un método externo puede declararse varias veces con distinto número de parámetros (`mover(vx)` y `mover(vx, vy)`). Es la única sobrecarga que hay en Rau y solo existe para lo externo, porque la API de Falcon tiene muchos parámetros opcionales.
- **En WebAssembly** cada externa es una importación del módulo `anfitrion`:
  - el nombre de la importación es el de la declaración (`se_pulsa`, `Nodo.mover`, `Nodo.x`, `Nodo.x=` para asignar), con `#n` si hay varias aridades (`Nodo.mover#2`);
  - los tipos que cruzan son `f64` para `decimal`, `i32` para `booleano`, para los tipos externos y para los textos y listas (punteros), e `i64` para `entero`;
  - un texto que llega al anfitrión se le **presta** (lo lee con `leerTexto(p)` del cargador); uno que devuelve es nuevo (`textoNuevo(s)`).
- **Errores:** el anfitrión puede hacer fallar la operación con `fallar(mensaje)` del cargador. El error sale con la posición de la llamada, como cualquier error de Rau.
- **En un ejecutable** (`rau programa.rau` o `rau compilar`) no hay anfitrión: una externa sin cuerpo que se usa es un error de compilación que pide implementarla en Rau (`externa func ...:` con su cuerpo, ver [`NATIVO.md`](NATIVO.md)) o usar `rau wasm`.
- **Funciones de una DLL** (`externa "user32.dll" func MessageBoxW(...)`): en un ejecutable de Windows x64 las da la biblioteca, no el anfitrión. Ver [`NATIVO.md`](NATIVO.md).
- **Un anfitrión escrito en Rau** (para un ejecutable, donde no hay JavaScript): `externa func f(...):` con cuerpo implementa la externa `f`, `Clase(yo)` crea un objeto de una clase de script y `avisar(objeto, "evento", ...)` ejecuta sus `cuando`. Ver [`NATIVO.md`](NATIVO.md).

## 2. Clases de script

```python
clase Jugador extiende Personaje2D:
    exportar velocidad = 220.0      # campo que aparece en el Inspector
    monedas = 0                     # campo (el tipo sale del valor, o se escribe: `monedas: entero = 0`)

    cuando se_actualiza(delta):
        mover(eje("izquierda", "derecha") * velocidad)
        si se_pulsa("saltar") y en_el_suelo():
            saltar()

    cuando toca(otro):
        si otro.es("Moneda"):
            monedas += 1
            otro.eliminar()
            si monedas >= 10:
                ganar_partida()

    func curar(n: entero):
        monedas += n
```

- **Base:** `extiende` nombra un tipo externo (o un subtipo suyo; ver más abajo). Cada objeto de la clase está unido a un objeto del anfitrión, `yo`.
- **Nombres sin prefijo.** Dentro de la clase, un nombre se busca en este orden:
  1. variables locales;
  2. campos de la clase;
  3. funciones de la clase;
  4. métodos y propiedades externos del tipo base (sobre `yo`);
  5. lo global.

  Las `global` de los scripts (un marcador, una lista de enemigos) reciben su valor inicial al cargar el juego (`cargar` de `rau.mjs` lo hace solo), antes de que se cree ningún objeto, y duran lo que dure el juego: las ven todas las clases.

  Así `mover(...)`, `en_el_suelo()`, `x += 1` y `monedas` funcionan como en Águila. Asignar a un nombre que es un campo o una propiedad cambia el campo o la propiedad: no crea una variable local.
- **Campos:** `nombre = valor` o `nombre: tipo = valor`, con `exportar` delante si el Inspector lo puede cambiar. El valor inicial se calcula al crear el objeto y ya puede usar `yo`.
- **Eventos:** `cuando evento(params):` responde a un evento declarado con `externa evento`. Los parámetros toman los tipos de la declaración. Si el primero es un literal (`cuando se_pulsa("saltar"):`), el caso solo se ejecuta cuando el evento llega con ese valor. Varios `cuando` del mismo evento se ejecutan en orden.
- **Sin `extiende`:** la clase extiende `Nodo`, si el anfitrión declara ese tipo.
- **Los objetos de la clase los crea el anfitrión.** Uno de JavaScript usa `Jugador.crear`; uno escrito en Rau, `Jugador(yo)` (ver [`NATIVO.md`](NATIVO.md)).
- **Subtipos externos:** `externa tipo Personaje2D extiende Nodo2D` hace que un `Personaje2D` sirva donde se pide un `Nodo2D` y tenga sus métodos y propiedades. En ejecución todos son el mismo manejador.

### Lo que exporta el módulo para el anfitrión

Por cada clase `C`:

| Exportación | Firma | Para qué |
|---|---|---|
| `C.crear` | `(yo: i32) -> i32` | crea el objeto del script (campos con su valor inicial) y lo devuelve |
| `C.cuando.evento` | `(objeto, params…)` | ejecuta los `cuando evento` de la clase |
| `C.poner.campo` | `(objeto, valor)` | cambia un campo de tipo número, texto o booleano: el Inspector (solo los exportados) y la recarga en caliente, que conserva los valores |
| `C.func.nombre` | `(objeto, params…) -> valor` | llama a una función de la clase por su nombre (ver abajo) |
| `C.leer.campo` | `(objeto) -> valor` | «Valores en vivo» del editor |
| `C.soltar` | `(objeto)` | el nodo desaparece: se suelta el objeto |

Además, el módulo lleva una sección `rau.juego` (JSON) con:

- las clases, su base y sus campos (nombre, tipo y si se exportan);
- los eventos que responde cada una;
- qué exportaciones pueden quedar en espera (`esperar`, ver abajo).

Con eso el anfitrión monta el Inspector y sabe cómo llamar a cada cosa.

### Funciones que el anfitrión llama por su nombre

Una función de la clase cuyos parámetros son números, booleanos, textos u objetos externos, y que devuelve uno de esos tipos (salvo textos) o nada, se exporta como `C.func.nombre` y aparece en `funciones` de la descripción (con sus parámetros, su retorno y si puede esperar). Así otro script (`enemigo.llamar("recibir_dano", 34)`), las conexiones de señales del editor o el modo táctico de Falcon llaman a funciones de Rau igual que a las de Águila. Las demás funciones de la clase (las que reciben listas, por ejemplo) solo se llaman desde Rau.

## 3. `esperar` dentro de un evento

```python
cuando empieza():
    esperar(2)
    mostrar("¡Ya!")
```

`esperar(segundos)` pausa ese evento y el resto del juego sigue, como en Águila. Se implementa con **JSPI** (*JavaScript Promise Integration*), que ya viene activado en Electron 44 y en Node 25:

- en WebAssembly, `esperar` es la importación `anfitrion.esperar(f64)`, que el anfitrión envuelve en `WebAssembly.Suspending`: devuelve una promesa que se resuelve cuando pasa ese tiempo de juego, así que respeta la pausa y la velocidad;
- el compilador sabe qué funciones pueden llegar a llamar a `esperar` (directamente o a través de otras funciones). Solo las exportaciones de los eventos que pueden esperar se llaman con `WebAssembly.promising`. Los demás eventos, como `se_actualiza` cuando no espera, se llaman directamente, sin el coste de una promesa por fotograma;
- mientras un evento espera, sus variables siguen vivas en su propia pila, y otros eventos (u otra vez el mismo) pueden ejecutarse.

Sin JSPI (navegadores o Node antiguos), un evento que llega a `esperar` falla con un error que lo explica.

## 4. Rau dentro de Falcon Engine

Todo está en `src/rau/` de Falcon:

| Archivo | Qué es |
|---|---|
| `rau_web.wasm` | el compilador de Rau entero, compilado a WebAssembly: el escrito en Rau (`compilador/web.rau`, con `herramientas/compilador-rau.sh`). Conserva el nombre que tenía cuando era el de Rust, para que Falcon no cambie |
| `rau_runtime.wasm`, `rau.mjs`, `compilador.mjs` | el runtime, el cargador y la envoltura del compilador para JavaScript |
| `motor.rau` | la API de Falcon en Rau: los 24 tipos de nodo con sus propiedades y métodos, las funciones del motor y los 10 eventos |
| `puente.js` | compila los scripts y los une al mundo del juego |

`herramientas/copiar-a-falcon.sh ruta/a/Falcon-engine` compila el compilador y copia esos archivos.

- **En el juego.** Al empezar, todos los `.rau` del proyecto se compilan juntos con `motor.rau` (por eso dos clases no pueden llamarse igual). El script de un nodo es una `InstanciaRau`, que el mundo usa igual que un script de Águila: eventos, «Valores en vivo», el Inspector y la limpieza al eliminar el nodo. Las externas de `motor.rau` llaman a la misma API que usa Águila, así que se comportan igual. Un `.rau`, un `.agl` y un Blueprint pueden convivir en el mismo proyecto. Los `.ara` de proyectos de cuando Rau se llamaba Ara se compilan igual (con un aviso en la consola), y el editor los renombra a `.rau` al abrir el proyecto y cambia las escenas que los usan.
- **Errores.** Los de compilación y los de ejecución llevan su archivo, su línea y su columna, y van a la consola como los de Águila. Tras un error, ese `cuando` deja de ejecutarse para no inundar la consola.
- **Recarga en caliente.** Al guardar un `.rau` durante la prueba se recompila; si compila, cada nodo cambia a la clase nueva y los campos no exportados conservan su valor (si siguen existiendo con el mismo tipo). Si no, sigue el programa anterior y se muestra el error.
- **Diferencias con Águila.** `puntos` y `gravedad` son variables en Águila; en Rau se usan `puntos()`, `poner_puntos(n)`, `gravedad_global()` y `poner_gravedad_global(g)`. `despues(segundos, función)` no existe: se escribe con `esperar`. La coordenada `y` se escribe `yo.y` (`y` es el «y» de las condiciones), y un nodo que no existe (lo que da `nodo("nadie")`) se reconoce con `.existe()`.
- **Otros nodos.** Sus propiedades del motor se usan con tipo (`otro.x`). Los campos de su script, sea de Rau, de Águila o de un Blueprint, se leen y se cambian por su nombre: `otro.leer_numero("vida")`, `leer_texto`, `leer_booleano`, `leer_nodo` y `cambiar_numero("vida", 3.0)`, `cambiar_texto`… Sus funciones se llaman con `otro.llamar("recibir_dano", 34.0)` (hasta tres números) o, si devuelven un número, `otro.consultar(...)`. Si el campo o la función no existen, es un error de ejecución con la línea.
- **Blueprints.** Cada Blueprint es una clase de Rau (`blueprints/jugador.bp` → `clase JugadorBp extiende Personaje2D:` en `generado/blueprints/jugador.rau`) que se compila con los demás scripts. El compilador de Blueprints (`compilarBlueprint` en `src/motor/blueprints.js`) conoce el tipo de cada cable: el de cada salida, el de las variables y los parámetros (los «cualquiera» toman el del primer valor que les llega en una llamada), lo que devuelve cada función (lo que llega a «Devolver») y toda la API de `motor.rau`, que lee de `src/rau/api-motor.js` (`node herramientas/api-rau.mjs` la regenera; una prueba comprueba que está al día). Donde un dato no encaja con lo que pide una entrada añade la conversión que hacía Águila (`texto(x)`, `x != 0`, `entero(x)`, `otro.existe()`…), y si no la hay da un error en ese bloque, que el editor señala. El juego compila los `.bp` al empezar, así nunca ejecuta una versión vieja de `generado/`.
- **El editor.** Los scripts nuevos son `.rau` y su clase toma el nombre del archivo (`enemigo_volador.rau` → `EnemigoVolador`). Los `.rau` tienen resaltado, autocompletado, «Ordenar código» (el formateador de Rau) y errores en vivo: se compila el proyecto entero, porque un error en otro script impide ejecutar todos.
- **Juegos exportados.** Al exportar, los `.rau` se compilan una sola vez y se guardan en `.falcon/rau.wasm` (y `.falcon/rau.json`); si alguno tiene errores, la exportación se para y dice dónde. El juego exportado carga ese módulo con el runtime y no lleva el compilador.

## 5. De Águila a Rau

Al abrir un proyecto con scripts de Águila (`.agl`), Falcon explica qué va a hacer y lo hace si se acepta (si no, queda en el menú Juego):

1. Guarda los `.agl` y las escenas que van a cambiar en `.falcon/copia-aguila-<fecha>/`.
2. Convierte cada `.agl` en un `.rau` con el mismo nombre (`src/rau/convertir.js`) y comprueba que todo el Rau del proyecto compila junto.
3. Cambia las escenas para que usen los `.rau` y manda los `.agl` convertidos a la papelera, junto con los `generado/*.agl` de los Blueprints (ahora se compilan a Rau).
4. Escribe `CONVERSION_RAU.md`: qué se convirtió y qué se quedó en Águila, y por qué. Lo que se queda sigue funcionando con Águila.

El conversor trabaja sobre el árbol de Águila, no sobre el texto, y conserva los comentarios:

| Águila | Rau |
|---|---|
| un script sin `clase` | `clase <NombreDelArchivo> extiende <tipo del nodo que lo usa>:`, con un número si el nombre ya existe |
| `variable vida = 3` (fuera de los eventos) | un campo `vida = 3`, o `3.0` si en algún sitio recibe decimales |
| `variable x = 1` (dentro) | una variable local; si se llama como un campo o una propiedad del nodo, `x_local` |
| `función f(a, b):` | `func f(a: decimal, b: Nodo) -> booleano:`: los tipos salen de las llamadas, del uso (`a.x` hace a `a` un nodo) y de lo que se devuelve |
| `mostrar(a, b)`, `para cada x en l:`, `repetir 3 veces:` | `imprimir(a, b)`, `para x en l:`, `para vuelta en rango(3):` |
| `x == nulo`, `devolver nulo` | `no x.existe()`, `devolver nodo("")` |
| `x`, `y`, `texto`… del nodo | `yo.x`, `yo.y`, `yo.texto` |
| `puntos`, `puntos = n`, `gravedad` | `puntos()`, `poner_puntos(n)`, `gravedad_global()` |
| `otro.vida` (de otro script) | `otro.leer_numero("vida")` (o `leer_texto`, `leer_booleano`… según dónde se use) |
| `"Vida: " + vida` | `"Vida: " + texto_numero(vida)`: sin `.0` si no hay decimales, como en Águila |
| `min`, `max`, `aleatorio(a, b)`, `redondear(x, 2)`, `a ** b` | `minimo`, `maximo`, `a + aleatorio() * (b - a)`, `decimal(redondear(x * 100.0)) / 100.0`, `potencia(a, b)` |
| `lista.añadir(x)`, un texto con `{` | `agregar(lista, x)`, `{{` |
| `si vida:`, `si otro:` | `si vida != 0:`, `si otro.existe():` |

No se convierten, y se explica en el informe: `despues(segundos, función)` (en Rau se escribe con `esperar`), los diccionarios, más de una clase en un archivo, órdenes sueltas fuera de los eventos y llamar a funciones de otro script con datos que no son números.

Las pruebas (`pruebas/convertir.test.js` de Falcon) convierten los 17 scripts de Águila de Falcon 1.2 (`pruebas/aguila/`), comprueban que compilan y juegan una partida del shooter con los originales y con los convertidos: las dos dan exactamente el mismo resultado, marcador incluido.

## 6. Velocidad en juegos de verdad

`node herramientas/medir-rau.mjs` (en Falcon) mide cuánto tardan los scripts por fotograma, sin física ni dibujo, en Node 22 (2000 fotogramas):

| Juego | Águila | Rau | Rau es… |
|---|---|---|---|
| Shooter, 6 drones | 0,032 ms | 0,031 ms | igual |
| Shooter, 60 drones | 0,077 ms | 0,060 ms | 1,3× más rápido |
| Shooter, 300 drones | 0,507 ms | 0,253 ms | 2× más rápido |
| Bandada, 50 pájaros | 3,2 ms | 0,033 ms | 98× más rápido |
| Bandada, 150 pájaros | 24 ms | 0,12 ms | 195× más rápido |
| Bandada, 300 pájaros | 90 ms | 0,74 ms | 121× más rápido |

Antes de las mejoras de esta sección, Rau tardaba 0,56 ms en el shooter con 300 drones y 2,1 ms en la bandada de 300 pájaros (y Águila, 1 ms en el shooter: también se ha beneficiado de lo que se arregló en el motor).

- **Scripts que sobre todo llaman al motor** (el shooter: buscar nodos por su nombre, mover, mirar, leer campos de otro script): el tiempo se va en el puente entre WebAssembly y JavaScript y en el motor. Se ha quitado lo que se repetía en cada llamada: el nombre de un nodo se normalizaba (tildes y mayúsculas) con una expresión regular en cada `nodo("Jugador")`; los métodos de cada nodo, los campos y los eventos de cada script se buscaban recorriendo listas; y cada externa convertía sus datos con `...args`. Ahora hay tablas por nombre, convertidores preparados por tipo y envolturas con un número fijo de datos.
- **Lógica propia** (la bandada: listas y bucles; lo mismo pasa con la IA, las rutas, los inventarios o la generación de niveles): leer `xs[j]` cuando `xs` es un campo contaba y soltaba una referencia a la lista en cada lectura, dos llamadas al runtime (que en Falcon es otra instancia de WebAssembly). Ahora el compilador presta el campo sin contar cuando nada de lo que se evalúa mientras tanto puede cambiarlo (`Expr::sin_efectos`), y las cuentas de referencias que quedan se suben y bajan en línea: solo se llama al runtime para liberar. Con 150 pájaros Águila tarda 24 ms por fotograma, más que los 16,7 ms de un fotograma a 60 por segundo; Rau tarda 0,12 ms.
- **Arranque:** al pulsar Jugar, Falcon compila los scripts y el módulo; si no ha cambiado ningún script desde la última vez, reutiliza lo compilado (2–6 ms en vez de 50–80). La primera vez en una sesión incluye cargar el compilador. Los juegos exportados no compilan: traen el módulo hecho. El runtime es la versión ligera para la web (96 KB en vez de 226 KB; ver [`WASM.md`](WASM.md)).

## Fuera de esta fase

- Leer los campos de otro script con su tipo (`otro.como(Enemigo).vida`), sin pasar por el nombre en un texto. Por ahora basta con `leer_numero` y compañía; se verá con el conversor de la parte 5 según lo que usen de verdad los proyectos.
