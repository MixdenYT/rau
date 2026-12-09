# Guía del lenguaje Rau (v0.1)

## Estructura de un programa

Un archivo `.rau` se ejecuta de arriba abajo, como un script de Python. Las funciones pueden definirse en cualquier parte del archivo y usarse antes de su definición.

Los bloques se marcan con `:` al final de la línea y **sangría** en las líneas siguientes. Se recomiendan 4 espacios por nivel. Los comentarios empiezan por `#`.

## Módulos

Un programa puede repartirse en varios archivos. `importar carpeta.archivo` carga `carpeta/archivo.rau` (la ruta se cuenta desde la carpeta del programa principal) y deja disponibles sus funciones, estructuras y enumeraciones:

```python
# geometria.rau  (un módulo solo contiene definiciones)
importar texto

estructura Rectangulo:
    ancho: entero
    alto: entero

# principal.rau
importar geometria

r = Rectangulo(3, 4)
```

Cada módulo se carga una sola vez aunque se importe desde varios sitios, y las importaciones circulares no dan problemas. Los errores, de compilación o de ejecución, señalan el archivo y la línea del módulo donde ocurren. `rau compilar` incrusta en el ejecutable el programa y todos sus módulos.

Los nombres importados se pueden usar directamente o con el nombre del módulo por delante (`geometria.Rectangulo(3, 4)`, `texto.rotular(...)`, `config.MAXIMO`, `forma.Color.verde`, y también como tipo: `p: geometria.Punto`). El prefijo es el nombre del archivo; una variable propia con ese nombre lo tapa. Las variables `global` de un módulo se pueden cambiar con `modulo.nombre = valor`. Dos módulos no pueden definir el mismo nombre. Un módulo no puede tener código suelto, y `importar` solo va en el nivel superior.

## Tipos

| Tipo | Ejemplos | Notas |
|---|---|---|
| `entero` | `42`, `-7`, `1_000_000` | 64 bits; el desbordamiento produce un error |
| `decimal` | `3.14`, `0.5`, `1e-3` | Coma flotante de 64 bits |
| `texto` | `"hola"`, `'adiós'` | Escapes: `\n \t \r \\ \" \' \0`; admite `{expresiones}` (ver abajo) |
| `booleano` | `verdadero`, `falso` | |
| `lista[T]` | `[1, 2, 3]`, `["a", "b"]` | `T` es entero, decimal, texto, booleano o una estructura (ver abajo) |
| `Nombre` | `Punto(1, 2)`, `Color.rojo` | Una estructura o una enumeración que defines tú (ver abajo) |

## Interpolación de texto

Dentro de un texto, lo que va entre llaves se calcula y se inserta. Sirve cualquier expresión, de cualquier tipo:

```python
nombre = "Lucía"
edad = 25
imprimir("Hola {nombre}, tienes {edad} años")      # Hola Lucía, tienes 25 años
imprimir("El año que viene: {edad + 1}")           # El año que viene: 26
```

Todos los textos interpolan (con comillas dobles o simples). Para escribir una llave literal se duplica: `"{{1, 2}}"` da `{1, 2}`. Es equivalente a `"Hola " + texto(nombre) + …`, y los errores de tipo se señalan dentro de las llaves.

## Listas

Una lista guarda valores de un mismo tipo. Su tipo se infiere del contenido, y una lista vacía necesita que lo escribas:

```python
notas = [7, 9, 6]                 # lista[entero]
precios = [1, 2.5]                # lista[decimal]: el 1 pasa a 1.0
vacia: lista[entero] = []         # una lista vacía lleva su tipo

imprimir(notas[0], notas[-1])     # 7 6  (los índices negativos cuentan desde el final)
notas[1] = 10                     # también +=, -=, *=, /=
agregar(notas, 5)                 # añade al final
imprimir(largo(notas))            # 4

para n en notas:                  # recorre sus elementos
    imprimir(n)
```

Una lista de números, textos o booleanos se repite con `*`: `[0] * 5` es `[0, 0, 0, 0, 0]`. Un índice fuera de rango es un error de ejecución que señala el sitio exacto. Las listas se **comparten**, como en Python: si haces `b = a`, ambas variables son la misma lista, y una función puede modificar la que recibe. Se pueden pasar y devolver desde funciones (`func f(xs: lista[entero]) -> lista[entero]`) e imprimir directamente (`[1, 2, 3]`).

Las listas pueden contener otras listas (`lista[lista[entero]]`, sin límite de niveles): `m[1][2] = 5`, `agregar(m[0], 7)`, `para fila en m:`. Las listas interiores se comparten por referencia, igual que en Python: `m = [a, a]` guarda la misma lista dos veces. Dos listas del mismo tipo se comparan con `==` y `!=` por contenido (`[1, 2] == [1, 2]`, `datos != []`; una lista vacía toma el tipo de la otra); valen las de números, textos, booleanos y estructuras, y las listas de ellas. Por ahora no se pueden ordenar con `<`. Se suman con `+`, que crea una lista nueva (`[1, 2] + [3]` da `[1, 2, 3]`; las originales no cambian); en cambio `a += b` amplía `a` en el sitio, como `extend` en Python, y quien comparta esa lista ve el cambio. En la sección de funciones integradas hay utilidades para listas (`ordenar`, `invertir`, `contiene`, `sacar`).

## Diccionarios

Un `diccionario[clave, valor]` asocia valores a claves; la clave es `entero` o `texto` y el valor puede ser de cualquier tipo. Recuerda el orden de inserción, como en Python:

```
edades: diccionario[texto, entero] = {"ana": 30, "luis": 25}
edades["marta"] = 41          # añade o reemplaza
edades["ana"] += 1
imprimir(edades["ana"], largo(edades))
si tiene(edades, "luis"):
    quitar(edades, "luis")
para nombre en edades:        # recorre las claves
    imprimir(nombre, edades[nombre])
para nombre, edad en edades:  # la clave y su valor a la vez
    imprimir(nombre, edad)
imprimir(claves(edades), valores(edades))
```

Leer o quitar una clave que no existe es un error de ejecución. Un `{}` vacío necesita el tipo al guardarlo (`d: diccionario[texto, entero] = {}`). Los diccionarios se comparten por referencia, igual que las listas. Por ahora no hay listas de diccionarios ni se pueden comparar con `==`.

## Estructuras

Una estructura agrupa campos con tipo y métodos. El primer parámetro de un método es el propio objeto (por costumbre, `este`) y no lleva tipo:

```python
estructura Punto:
    x: entero
    z: entero

    func mover(este, dx: entero, dz: entero):
        este.x += dx
        este.z += dz

    func distancia2(este) -> entero:
        devolver este.x * este.x + este.z * este.z

p = Punto(3, 4)                  # se crea con todos sus campos, en orden
imprimir(p, p.distancia2())      # Punto(x=3, z=4) 25
p.mover(1, 1)
p.x = 10                         # también +=, -=, *=, /=
q = p                            # las estructuras se comparten, como las listas
```

Los campos pueden ser de cualquier tipo, incluidas otras estructuras (`l.fin.x = 10`) y listas, y puedes hacer `lista[Punto]`. Una estructura no puede contenerse a sí misma. Una variable declarada en una rama que no se ejecutó no tiene objeto: usarla es un error de ejecución con su posición.

Dos objetos del mismo tipo se comparan con `==` y `!=` campo a campo, como las `dataclass` de Python: `Punto(1, 2) == Punto(1, 2)` es `verdadero` aunque sean objetos distintos. La comparación entra en las listas y estructuras que contengan (también vale `[p, q] == [r, s]`). No se pueden comparar las estructuras que tengan diccionarios. Los datos que se apuntan en círculo (un nodo que está en la lista de sus propios vecinos) se liberan solos, algo más tarde que los demás, cuando pasa el recolector de ciclos (`liberar_ciclos()` lo llama en el momento); compararlos da un error.

### Constructor propio: `crear`

Si una estructura tiene un método `crear`, `Nombre(...)` deja de pedir todos los campos y recibe los argumentos de `crear` (sin `este`), como `__init__` en Python:

```python
estructura Cuenta:
    titular: texto
    saldo: decimal
    movimientos: lista[decimal]

    func crear(este, titular: texto):
        este.titular = mayusculas(titular)

c = Cuenta("ana")
imprimir(c)        # Cuenta(titular='ANA', saldo=0.0, movimientos=[])
```

Antes de llamar a `crear`, cada campo tiene su valor inicial: `0`, `0.0`, `""`, `falso`, la primera variante de una enumeración, y una lista o un diccionario vacíos (nuevos en cada objeto). Un campo que es otra estructura empieza sin valor: si `crear` no le asigna un objeto, usarlo es un error de ejecución. `crear` no devuelve nada.

## Enumeraciones y `segun`

Una enumeración es un conjunto fijo de opciones. Cada variante se escribe `Nombre.variante`:

```python
enumeracion Color:
    rojo
    verde
    azul

c = Color.verde
imprimir(c, c == Color.rojo)      # Color.verde falso   (solo se pueden comparar con == y !=)
```

`segun` compara un valor con varios casos (con `==`) y ejecuta el primero que coincida. Un `caso` admite varios valores separados por comas, y `sino:` recoge el resto:

```python
func siguiente(c: Color) -> Color:
    segun c:
        caso Color.rojo:
            devolver Color.verde
        caso Color.verde, Color.azul:
            devolver Color.rojo

segun n:
    caso 0:
        imprimir("cero")
    caso 1, 2, 3:
        imprimir("pocos")
    sino:
        imprimir("muchos")
```

Con una enumeración, el `segun` debe cubrir **todas** las variantes (o tener `sino`): si falta alguna, o repites una, es un error de compilación. Por eso una función cuyo `segun` cubre todas las variantes y devuelve en cada caso no necesita un `devolver` final. También funciona con enteros, textos y booleanos. Las enumeraciones se pueden usar como tipo de parámetro, de retorno y de campo de una estructura.

También hay listas de variantes (`lista[Color]`), que se imprimen con sus nombres (`[Color.rojo, Color.azul]`) y funcionan con `==`, `+`, `contiene`, `para` y `segun`; no se pueden `ordenar`.

### Variantes con datos

Una variante puede llevar datos, con nombre y tipo, como los parámetros de una función. Se crea como una llamada y `segun` los saca a variables nuevas (`_` ignora uno; sin paréntesis, el caso no toma los datos):

```python
enumeracion Forma:
    circulo(radio: decimal)
    rect(ancho: decimal, alto: decimal)
    vacia

func area(f: Forma) -> decimal:
    segun f:
        caso Forma.circulo(r):
            devolver 3.14 * r * r
        caso Forma.rect(a, b):
            devolver a * b
        caso Forma.vacia:
            devolver 0.0

formas = [Forma.circulo(2), Forma.rect(2, 3), Forma.vacia]
imprimir(formas)    # [Forma.circulo(radio=2.0), Forma.rect(ancho=2.0, alto=3.0), Forma.vacia]
imprimir(area(formas[1]), formas[0] == Forma.circulo(2.0))   # 6.0 verdadero
```

Los datos solo se leen con `segun` (no con `.`), y un `caso` que toma datos tiene una sola variante. Dos valores son iguales si son la misma variante con los mismos datos. Estos valores se comparten por referencia, como las estructuras (aunque no se pueden modificar sus datos, sí lo de dentro de una lista que lleven), y pueden ir en listas, diccionarios y campos. Una enumeración no puede llevarse a sí misma dentro de una variante (sí dentro de una lista).

## Juegos y WebAssembly

Rau compila a WebAssembly con `rau wasm` ([WASM.md](WebAssembly)) y puede hacer de lenguaje de scripts de un motor de juegos. El motor declara lo que da con `externa` (tipos, funciones, propiedades y eventos), y los scripts son clases que responden a eventos:

```python
clase Jugador extiende Personaje2D:
    exportar velocidad = 220.0
    monedas = 0

    cuando se_actualiza(delta):
        mover(eje("izquierda", "derecha") * velocidad)

    cuando toca(otro):
        si otro.es("Moneda"):
            monedas += 1
            otro.eliminar()
            esperar(0.5)          # pausa este evento; el juego sigue
            mostrar_monedas()
```

Dentro de la clase, los campos (`monedas`) y lo del nodo (`mover`, `x`, `yo`) se usan sin prefijo. Todos los detalles están en [JUEGOS.md](Juegos).

## Constantes

`const` define un valor fijo, visible en todo el programa y dentro de las funciones. Se escribe en el nivel superior de cualquier archivo (también en módulos):

```python
const ANCHO = 4
const ALTO = 3
const AREA = ANCHO * ALTO
const PI: decimal = 3                 # con tipo explícito: 3.0
const SALUDO = "Hola, {AREA}"
const MODO = Modo.facil               # una variante de enumeración

func perimetro() -> entero:
    devolver 2 * (ANCHO + ALTO)
```

El valor solo puede usar literales, operaciones entre ellos, variantes de enumeraciones y constantes definidas **antes**; no llamadas a funciones ni variables. Las constantes no se pueden reasignar (`ANCHO = 5` es un error). 
### Variables globales

`global` crea una variable que **sí cambia** y que ven todas las funciones. Se escribe en el nivel superior de cualquier archivo y se inicializa al empezar el programa, módulos primero:

```
global visitas = 0
global registro: lista[texto] = []

func saludar(nombre: texto):
    visitas += 1
    agregar(registro, "Hola, {nombre}")
```

Su valor inicial puede ser cualquier expresión (también llamadas a funciones y constantes o globales anteriores). El tipo queda fijo. Un parámetro o una local con el mismo nombre tapa a la global; si no hay ninguna, `visitas = 1` cambia la global, así que dentro de una función no puedes crear una local con el nombre de una global. Úsalas con moderación: pasar parámetros suele ser más claro.

## Variables

```python
x = 10              # declara x como entero
x = 20              # reasigna: debe seguir siendo entero
z: decimal = 10     # anotación explícita (10 se convierte a 10.0)
x += 5              # también -=, *=, /=
```

Una variable **no puede cambiar de tipo**. La única conversión automática es de `entero` a `decimal`.

## Operadores

| Operación | Operadores | Notas |
|---|---|---|
| Aritmética | `+ - * / // %` | `/` siempre da `decimal`; `//` y `%` redondean hacia abajo, como en Python |
| Texto | `+` | Concatena dos textos |
| Comparación | `== != < <= > >=` | No se pueden encadenar: usa `a < b y b < c` |
| Pertenencia | `en`, `no en` | `3 en lista`, `"ol" en "hola"`, `clave en diccionario`; da un booleano |
| Lógica | `y`, `o`, `no` | Cortocircuito; solo con booleanos |

Por eso `y` y `o` son palabras reservadas y no pueden usarse como nombres de variable.

## Control de flujo

```python
si condicion:
    ...
sino si otra:
    ...
sino:
    ...

mientras condicion:
    ...

para i en rango(10):        # 0..9
    ...
para i en rango(2, 10):     # 2..9
    ...
para i en rango(10, 0, -1): # 10..1, de uno en uno hacia abajo (el tercero es el paso)
    ...
```

Dentro de los bucles: `romper` sale del bucle y `continuar` salta a la siguiente vuelta. `pasar` es una sentencia vacía.

Las condiciones deben ser `booleano`: `si x:` con un entero es un error. Escribe `si x != 0:`.

### Bucles paralelos

`paralelo para` reparte las vueltas de un bucle entre todos los núcleos del procesador:

```python
paralelo para i en rango(largo(entrada)):
    salida[i] = calcular(entrada[i])
```

Da siempre el mismo resultado que un `para` normal, también cuando una vuelta falla (se informa del primer error, como en orden). Para garantizarlo, el compilador solo lo acepta si ninguna vuelta puede depender de otra:

- recorre `rango(...)`;
- dentro solo hay cuentas con números y booleanos, y llamadas a funciones que reciben números, calculan y devuelven un número (también recursivas);
- de fuera lee números, booleanos y posiciones de listas de números o booleanos (`lista[cualquier_posición]`, `largo(lista)`), pero no cambia ninguna variable de fuera;
- solo escribe en sus propias variables y en `lista[i]`, la posición de su vuelta; de una lista en la que escribe solo lee `lista[i]`;
- cada variable suya recibe valor en cada vuelta antes de usarse, y ni ellas ni `i` existen después del bucle;
- no vale `romper`, `devolver`, `imprimir` ni otro `paralelo para` dentro (`continuar` sí).

Para sumar o contar, guarda el resultado de cada vuelta en una lista y súmala después con un `para` normal.

Merece la pena cuando cada vuelta trabaja bastante: repartir un bucle cuesta unas decenas de microsegundos. La variable de entorno `RAU_HILOS` fija el número de hilos (por defecto, los núcleos del equipo). En WebAssembly (y por tanto en Falcon Engine) el bucle funciona igual, pero en un solo hilo.

## Funciones

```python
func saludar(nombre: texto):
    imprimir("Hola,", nombre)

func mayor(a: entero, b: entero) -> entero:
    si a > b:
        devolver a
    devolver b
```

- Los parámetros siempre llevan tipo.
- Sin `->`, la función no devuelve valor.
- Con `->`, todas las rutas deben terminar en `devolver`.
- Las funciones no ven las variables del nivel superior: pásalas como parámetro.

## Funciones integradas

| Función | Descripción |
|---|---|
| `imprimir(a, b, …)` | Muestra los valores separados por espacios |
| `imprimir_error(mensaje)` | Escribe el texto (y un salto de línea) por la salida de errores, no por la normal: para avisos y errores de un programa cuya salida se guarda o se pasa a otro (`programa > datos.txt`) |
| `liberar_ciclos()` | Libera ahora los datos que solo se sostienen entre sí (los que se apuntan en círculo) y devuelve cuántos objetos eran. No hace falta llamarla: Rau lo hace solo cada cierto tiempo y al terminar; sirve para elegir el momento (al acabar un nivel de un juego, por ejemplo) |
| `texto(x)` | Convierte cualquier valor a texto |
| `agregar(lista, x)` | Añade `x` al final de la lista |
| `entero(x)` | De `decimal` (trunca), `texto` (lo interpreta), `booleano` (0 o 1) o una variante de una enumeración (su posición) |
| `decimal(x)` | De `entero`, `texto` o `booleano` |
| `rango(fin)`, `rango(inicio, fin)`, `rango(inicio, fin, paso)` | En un `para`, recorre esos enteros; en cualquier otro sitio, da la lista: `rango(3)` es `[0, 1, 2]` |
| `leer()`, `leer(mensaje)` | Escribe el mensaje, lee una línea de la entrada y la devuelve como `texto` (vacío si no hay más) |
| `abs(x)` | Valor absoluto (`entero` o `decimal`) |
| `raiz(x)` | Raíz cuadrada, siempre `decimal`; error si `x` es negativo |
| `potencia(a, b)` | `a` elevado a `b`: entero si ambos lo son (y `b` no es negativo), si no decimal |
| `minimo(a, b)`, `maximo(a, b)` | El menor y el mayor de dos números |
| `sen(x)`, `cos(x)`, `tan(x)` | Seno, coseno y tangente de un ángulo en radianes (`entero` o `decimal`); siempre `decimal`. Grados a radianes: `x * PI / 180.0` |
| `asen(x)`, `acos(x)`, `atan(x)` | Las inversas, en radianes; fuera de [-1, 1], `asen` y `acos` dan «no es un número» (`nan`) |
| `atan2(y, x)` | El ángulo, en radianes y entre -π y π, del punto (x, y) visto desde el origen (ojo: primero `y`) |
| `piso(x)`, `techo(x)`, `redondear(x)` | Redondean un decimal a `entero` (hacia abajo, hacia arriba, al más cercano; los empates van al par, como `round` de Python) |
| `redondear(x, decimales)` | El `decimal` más cercano con esas cifras detrás del punto: `redondear(3.14159, 2)` es `3.14` |
| `largo(x)` | Elementos de una lista o diccionario, o caracteres de un texto |
| `mayusculas(t)`, `minusculas(t)`, `recortar(t)` | Cambia las mayúsculas/minúsculas; `recortar` quita los espacios de los extremos |
| `contiene(t, sub)`, `contiene(lista, x)` | ¿Está el trozo en el texto? ¿Está el valor en la lista? (listas de números, textos o booleanos). También se escribe `sub en t` y `x en lista` |
| `reemplazar(t, viejo, nuevo)` | Sustituye todas las apariciones |
| `dividir(t, separador)`, `unir(lista, separador)` | De un texto a una `lista[texto]` y al revés. `unir` también junta números y booleanos: `unir([1, 2, 3], ", ")` es `"1, 2, 3"` |
| `empieza_con(t, principio)`, `termina_con(t, final)` | `verdadero` si el texto empieza o termina así |
| `posicion(t, trozo)` | En qué letra empieza `trozo` por primera vez (la primera es la 0); -1 si no está |
| `posicion(lista, valor)` | El índice del primer elemento igual a `valor` (en listas de números, textos, booleanos o variantes); -1 si no está |
| `repetir(t, veces)` | El texto repetido esas veces: `repetir("ab", 3)` es `"ababab"` |
| `subtexto(t, desde, hasta)` | Un trozo del texto: las letras desde `desde` hasta justo antes de `hasta`. `subtexto("hola", 1, 3)` es `"ol"` |
| `letras(t)` | Las letras del texto, una a una, en una `lista[texto]`: `letras("año")` es `["a", "ñ", "o"]`. Para leer una basta `t[i]`, y para recorrerlas, `para letra en t:` |
| `elegir(lista)` | Un elemento de la lista al azar (la lista no cambia): `elegir(["piedra", "papel", "tijera"])`. Falla si está vacía |
| `ordenar(lista)`, `invertir(lista)`, `mezclar(lista)` | Modifican la lista: la ordenan (solo números, textos o booleanos), le dan la vuelta o la desordenan al azar (con `semilla(n)` antes, siempre igual) |
| `sacar(lista)` | Quita el último elemento y lo devuelve; error si la lista está vacía |
| `minimo(lista)`, `maximo(lista)` | El menor y el mayor de una lista de números; error si está vacía |
| `suma(lista)` | La suma de una lista de enteros o de decimales; 0 si está vacía |
| `sublista(lista, desde, hasta)` | Una lista nueva con los elementos desde `desde` hasta justo antes de `hasta`. `sublista([1, 2, 3, 4], 1, 3)` es `[2, 3]` |
| `insertar(lista, indice, valor)` | Mete el valor en esa posición y corre los siguientes un sitio. `insertar(l, 0, x)` lo pone el primero; `insertar(l, largo(l), x)` es como `agregar` |
| `sacar(lista, indice)` | Quita el elemento de esa posición y lo devuelve; los siguientes se corren un sitio. `sacar(l, 0)` quita el primero y `sacar(l, -1)` el último |
| `claves(d)`, `valores(d)` | Una lista nueva con las claves o los valores del diccionario |
| `tiene(d, clave)`, `quitar(d, clave)` | ¿Existe la clave? (también `clave en d`) / la quita (error si no existe) |
| `obtener(d, clave, por_defecto)` | El valor de la clave, o `por_defecto` si no está: `veces[p] = obtener(veces, p, 0) + 1` cuenta sin comprobar antes |
| `leer_archivo(ruta)` | Todo el contenido del archivo como `texto` |
| `escribir_archivo(ruta, t)`, `agregar_archivo(ruta, t)` | Crea o reemplaza el archivo; o añade al final |
| `existe_archivo(ruta)` | ¿Existe ese archivo? |
| `bytes(t)` | Los bytes del texto (UTF-8) como `lista[entero]`, para recorrerlo carácter a carácter |
| `texto_de_bytes(lista, desde, hasta)` | El texto que forman los bytes de las posiciones `desde` a `hasta - 1`; error si no son UTF-8 válido |
| `leer_bytes(ruta)`, `escribir_bytes(ruta, lista)` | Lee o escribe un archivo tal cual, byte a byte (cada elemento entre 0 y 255) |
| `retrollamada(f)` | La dirección de la función `f` del programa, para que la llame una DLL (función de ventana, `qsort`…). Solo en ejecutables de Windows x64: ver [NATIVO.md](Nativo) |
| `avisar(objeto, "evento", datos...)` | Ejecuta los `cuando evento` del objeto de una clase de script, en orden. Para un anfitrión escrito en Rau: ver [NATIVO.md](Nativo) |
| `es_entero(texto)`, `es_decimal(texto)` | ¿Se puede convertir ese texto con `entero(...)` o `decimal(...)`? Para comprobar lo que escribe alguien antes de convertirlo: `si es_entero(respuesta):` |
| `es_letra(código)`, `es_alfanumerico(código)` | ¿Es una letra (o una letra o cifra) el carácter con ese código Unicode? Vale para cualquier alfabeto |
| `aleatorio()`, `aleatorio_entre(a, b)` | Un decimal en [0, 1); un entero entre `a` y `b`, los dos incluidos (error si `a > b`) |
| `semilla(n)` | Fija la semilla: con la misma, los aleatorios salen siempre iguales (útil para pruebas). No sirve para claves ni seguridad |
| `ahora()`, `esperar(segundos)` | Segundos desde 1970 (UTC) como decimal; pausa el programa (un entero también vale) |
| `tcp_escuchar(puerto)`, `tcp_puerto(s)` | Abre un servidor TCP (el puerto 0 elige uno libre) y dice en qué puerto escucha. Devuelve un `entero` que lo representa |
| `tcp_aceptar(s)` | Espera a que llegue una conexión y devuelve su `entero` |
| `tcp_esperar(s, milisegundos)` | Atiende varias conexiones a la vez: acepta y lee sin bloquearse y devuelve la primera conexión cuya petición ya llegó entera (su `tcp_leer` responde al momento), o `-1` si en ese tiempo no hay ninguna. Un cliente lento no frena a los demás, ni al leer ni al enviar: en estas conexiones lo que el cliente aún no ha recogido espera en una cola (hasta 4 MiB) que los siguientes `tcp_esperar` van vaciando, aunque ya hayas hecho `tcp_cerrar` |
| `tcp_leer(c)`, `tcp_enviar(c, t)`, `tcp_cerrar(c)` | Lee la petición (hasta la línea en blanco, máx. 16 KiB, 2 s), envía un texto y cierra la conexión |
| `tcp_enviar_archivo_gzip(c, ruta)` | Como `tcp_enviar_archivo`, pero lo comprime en gzip al enviarlo (la respuesta HTTP no puede llevar `Content-Length`; hay que añadir `Content-Encoding: gzip`) |
| `tcp_enviar_archivo(c, ruta)`, `tamano_archivo(ruta)` | Envía un archivo tal cual (también imágenes u otros binarios) y dice cuántos bytes tiene |
| `crear_fecha(año, mes, día, hora, minuto, segundo)` | Los segundos desde 1970 (UTC) de esa fecha; error si no existe (años 1 a 9999, con años bisiestos) |
| `formatear_fecha(segundos, formato)` | Texto con la fecha: `%Y` año, `%m` mes, `%d` día, `%H:%M:%S` hora, `%j` día del año, `%u` día de la semana (1 = lunes), `%A` y `%B` nombres en español, `%z` el desfase (`+0000`), `%%`. Para sacar un número: `entero(formatear_fecha(t, "%m"))` |
| `formatear_fecha_en(segundos, formato, desfase)` | Igual, pero con la hora de una zona de desfase fijo: `desfase` son los minutos respecto a UTC (`60` = UTC+01:00, `-330` = UTC-05:30; de -1439 a 1439). No conoce horarios de verano ni zonas por nombre: tú eliges el desfase de cada fecha |
| `http_pedir(método, url, cuerpo, cabeceras)` | Con `GET`, `POST`, `PUT`, `PATCH` o `DELETE`. El cuerpo solo se envía con `POST`, `PUT` y `PATCH`; las cabeceras van una por línea (`"Content-Type: application/json\nAuthorization: Bearer ..."`). Pensada para APIs: espera hasta 10 minutos (10 s para conectar) y también devuelve el cuerpo de las respuestas de error (4xx y 5xx), que suele explicar qué falló. `""` si no hay conexión o se pasa del tiempo |
| `http_obtener(url)` | Pide una dirección `http://` o `https://` (GET, TLS incluido) y devuelve el cuerpo; `""` si falla, tarda más de 5 s o no responde 2xx |
| `modificado_archivo(ruta)` | Última modificación del archivo, en segundos desde 1970 |
| `entorno(nombre)` | Valor de una variable de entorno, o `""` si no existe |
| `fallar(mensaje)` | Acaba el programa con ese error, que se muestra con la línea donde ocurrió: `fallar("{n} no es par")`. |
| `afirmar(condición, mensaje)` | Si la condición es falsa, acaba el programa con ese error. Con ella se escriben las pruebas (ver «Pruebas», más abajo). |
| `salir(código)` | Termina el programa en ese momento con ese código de salida (de 0 a 255; 0 es «todo bien»). Es lo que mira quien lo ejecutó: la terminal, un script o la integración continua. |
| `argumentos_del_programa()` | Lo que se escribió detrás del programa al ejecutarlo, como `lista[texto]`: con `rau programa.rau uno "dos tres"`, `["uno", "dos tres"]` (también con un ejecutable de `rau compilar`). Sin el nombre del programa. En WebAssembly lo da el anfitrión (`node rau.mjs programa.wasm rau_runtime_sistema.wasm -- uno dos`); en los ejecutables nativos de Windows ARM64 todavía es una lista vacía |
| `crear_carpeta(ruta)` | Crea la carpeta y las que falten por encima: `crear_carpeta("datos/2026")`. No pasa nada si ya existe |
| `borrar_archivo(ruta)` | Borra un archivo. Falla si no existe |
| `es_carpeta(ruta)` | Si en esa ruta hay una carpeta (`existe_archivo` solo dice `verdadero` con los archivos) |
| `listar_carpeta(ruta)` | Los nombres de lo que hay en la carpeta, ordenados: `para nombre en listar_carpeta("."):`. Falla si no existe o no es una carpeta. Con `es_carpeta` se recorre un árbol entero: `ejemplos/carpetas.rau` |
| `leer_entrada(n)` | Hasta `n` bytes de la entrada estándar, tal cual, como `lista[entero]`: los que haya ya (o los primeros que lleguen, esperando si hace falta). Una lista vacía si la entrada se acabó. Para protocolos que no van por líneas (`rau lsp` lee así los mensajes del editor); para leer líneas, `leer()` |
| `ejecutar_programa(programa, argumentos)` | Ejecuta otro programa con esos argumentos (`lista[texto]`), espera a que termine y devuelve su código de salida: `ejecutar_programa("git", ["status"])`. Se busca en `PATH` si no lleva carpeta; escribe y lee donde tu programa. Falla si no se puede ejecutar |
| `PI`, `E` | Constantes matemáticas (un programa puede definir las suyas con esos nombres) |

Ejemplo de entrada y matemáticas:

```python
nombre = leer("¿Cómo te llamas? ")
si nombre == "":
    nombre = "mundo"
radio = decimal(leer("Radio: "))     # decimal("") da error: el usuario debe escribir un número
imprimir("Hola, {nombre}. Área: {PI * potencia(radio, 2)}")
```

Si defines una función con el nombre de una integrada, tu programa usa la tuya y el compilador te avisa («`largo` también es una función integrada»). Solo están reservados del todo `imprimir`, `texto`, `entero`, `decimal`, `rango`, `retrollamada`, `avisar` y `esperar`.

## Paquetes y dependencias

Un proyecto puede usar código de otras carpetas o repositorios con un archivo `rau.toml` junto al programa principal (o en una carpeta superior):

```toml
[dependencias]
mates  = { ruta = "../mates" }                                   # una carpeta del disco, relativa al rau.toml
utiles = { git = "https://github.com/usuario/utiles", rev = "v1.0" }   # un repositorio git (rev: rama o etiqueta, opcional)
```

Con eso, `importar mates.vectores` carga `vectores.rau` de la carpeta de `mates`, y `importar utiles.cadenas`, el archivo `cadenas.rau` del repositorio. Una carpeta propia con el mismo nombre que la dependencia tiene prioridad. Las dependencias por git se descargan con `rau instalar` en `.rau/paquetes/<nombre>` (añade `.rau/` a tu `.gitignore`); las que ya están descargadas no se tocan, y para actualizar una basta con borrar su carpeta. Un ejecutable hecho con `rau compilar` lleva dentro los módulos de sus dependencias.

No hay registro central ni versiones: cada dependencia es una carpeta con archivos `.rau`. Dentro de un paquete, importa a sus hermanos con el nombre completo de la dependencia (`importar mates.otro`). El editor (`rau lsp`) también encuentra las dependencias.

## Pruebas

Una prueba es una función sin parámetros cuyo nombre empieza por `prueba_`. Dentro, `afirmar(condición, mensaje)` comprueba lo que tiene que cumplirse:

```rau
func mitad(n: entero) -> entero:
    si n % 2 != 0:
        fallar("{n} no es par")
    devolver n // 2

func prueba_mitad_de_un_par():
    afirmar(mitad(10) == 5, "la mitad de 10 es 5")
    afirmar(mitad(0) == 0, "la mitad de 0 es 0")
```

`rau probar programa.rau` ejecuta las pruebas una a una y dice cuáles pasan:

```text
✔ prueba_mitad_de_un_par

1 prueba, y pasa
```

Si una falla, se ve su error (el mensaje de `afirmar`, o cualquier otro error de ejecución, con su línea) y las demás siguen: cada prueba se ejecuta por separado. La orden acaba con el código 1 si alguna falla, así que sirve en un script o en la integración continua. El código suelto del archivo se ejecuta antes de cada prueba, así que lo habitual es dejar las funciones y sus pruebas en un archivo sin código suelto, y el programa en otro que lo importa (como en el [tutorial](Tutorial)); si fallan todas y hay código suelto, `rau probar` lo recuerda. Una función `prueba_...` con parámetros no es una prueba, y también lo avisa. Con un texto detrás, `rau probar programa.rau mitad`, solo se ejecutan las pruebas que lo llevan en el nombre. Con una carpeta en vez de un archivo (`rau probar .`), se ejecutan las de todos sus `.rau` que tengan alguna. Hay un ejemplo en [`ejemplos/pruebas.rau`](https://github.com/MixdenYT/rau/blob/main/ejemplos/pruebas.rau).

## Si vienes de Python

Rau se parece mucho a Python, con las palabras en español y los tipos comprobados antes de ejecutar. Si escribes algo a la manera de Python, el error casi siempre te dice cómo se escribe en Rau; esta tabla lo resume:

| En Python | En Rau |
|---|---|
| `if` / `elif` / `else` | `si` / `sino si` / `sino` |
| `while`, `for x in xs`, `break`, `continue`, `pass` | `mientras`, `para x en xs`, `romper`, `continuar`, `pasar` |
| `for i in range(10)` | `para i en rango(10)` (también `rango(desde, hasta)` y `rango(desde, hasta, paso)`) |
| `def f(a, b=2):` | `func f(a: entero, b: entero) -> entero:` (los parámetros llevan tipo y no tienen valor por defecto) |
| `return` | `devolver` |
| `True`, `False`, `and`, `or`, `not`, `in` | `verdadero`, `falso`, `y`, `o`, `no`, `en` |
| `None` | no hay valor nulo: una variable siempre tiene un valor de su tipo |
| `print(x)`, `input("…")`, `len(x)` | `imprimir(x)`, `leer("…")`, `largo(x)` |
| `int(x)`, `float(x)`, `str(x)` | `entero(x)`, `decimal(x)`, `texto(x)` |
| `f"total: {x}"`, `"total: %d" % x` | `"total: {x}"` (todos los textos insertan valores) |
| `xs.append(v)`, `xs.pop()`, `xs.sort()` | `agregar(xs, v)`, `sacar(xs)`, `ordenar(xs)`: funciones, no métodos |
| `xs[1:3]`, `s[1:3]` | `sublista(xs, 1, 3)`, `subtexto(s, 1, 3)` |
| `[x * 2 for x in xs]` | una lista vacía con su tipo y un bucle con `agregar` |
| `d.get(k, 0)`, `k in d`, `d.keys()` | `obtener(d, k, 0)`, `k en d`, `claves(d)` |
| `(1, 2)` | una lista `[1, 2]` o una estructura |
| `2 ** 3`, `7 // 2`, `7 / 2` | `potencia(2, 3)`, `7 // 2`, `7 / 2` (la división `/` da siempre un decimal) |
| `x = a if c else b` | un bloque `si c:` y, debajo, `sino:` |
| `class P:` con `self` | `estructura P:` con sus campos y sus métodos, cuyo primer parámetro es `este` |
| `lambda x: x * 2` | una función con nombre, con `func` |
| `try` / `except`, `raise` | no hay excepciones: se comprueba antes (`existe_archivo`, `es_entero`, `tiene`, `obtener`) y se detiene el programa con `fallar(mensaje)` |
| `import math`, `random`, `time`, `os` | ya vienen sin importar nada: `raiz`, `aleatorio`, `ahora`, `listar_carpeta`… |
| `import mi_modulo` | `importar mi_modulo` (el archivo `mi_modulo.rau` junto al programa) |

## Avisos

Además de los errores, `rau` y `rau comprobar` dan **avisos**: el programa compila y se ejecuta igual, pero casi seguro que esa línea no hace lo que querías. Empiezan por `aviso:` y señalan el sitio exacto, igual que un error.

| Aviso | Cuándo sale | Ejemplo |
| --- | --- | --- |
| este código no se ejecuta nunca | Hay líneas después de `devolver`, `romper` o `continuar` en el mismo bloque | `devolver 1` y debajo `imprimir("fin")` |
| división entre cero | El divisor es un `0` escrito tal cual | `total / 0` |
| `x` se guarda en sí misma | La línea no cambia nada; en un método suele faltar `este.` | `x = x` |
| este valor de `x` no se usa nunca | A una variable se le da un valor y la línea siguiente le da otro sin haberlo leído | `x = 0` y debajo `x = 5` |
| esta posición está siempre fuera de `l` | `l[largo(l)]` es una posición más allá de la última (se cuenta desde 0) | `imprimir(l[largo(l)])`: el último es `l[-1]` |
| este cambio de `n` se pierde | La función acaba dando un valor a un parámetro: es una copia, fuera no cambia nada | `func sube(n: entero):` con `n = n + 1` al final: hay que devolverlo |
| las dos ramas hacen lo mismo | El `si` y su `sino` tienen la misma línea, así que la condición no cambia nada | `si x > 0: devolver 1` y `sino: devolver 1` |
| esta condición no se cumple nunca / se cumple siempre | Lo mismo comparado con dos valores distintos: con `==` y `y` no puede ser, con `!=` y `o` es siempre cierto | `si x == 1 y x == 2:` · `mientras t != "si" o t != "no":` |
| esta condición no se cumple nunca / se cumple siempre | Dos límites que no dejan ningún número en medio (con `y`) o que entre los dos los cubren todos (con `o`) | `si nota < 0 y nota > 10:` · `si x < 5 o x > 2:` |
| `x` se compara consigo misma | A los dos lados está la misma variable | `si x == x:` |
| este valor se calcula y no se usa | Una cuenta o una comparación suelta; a menudo un `==` que quería ser `=` | `x == 4` |
| esta clave está repetida en el diccionario | La misma clave aparece dos veces entre llaves: solo queda el último valor | `{"a": 1, "a": 2}` |
| esta condición se cumple siempre / no se cumple nunca | La condición es `verdadero` o `falso` tal cual | `si falso:` |
| este `rango` está vacío | En un `para`, el primer número es mayor que el segundo y no hay paso | `rango(5, 1)` |
| este bucle no termina nunca | La condición de un `mientras` solo mira variables y dentro ninguna cambia, ni hay `romper` | `mientras x > 0:` sin tocar `x` |
| esta condición ya se comprobó más arriba | Un `sino si` repite la condición de una rama anterior | `si x > 3: ... sino si x > 3:` |
| a los dos lados de `y` (u `o`) está la misma condición | La misma comparación escrita dos veces | `x > 1 y x > 1` |
| esta lista crece mientras se recorre | Dentro de `para x en lista:` se añade a esa misma lista: el bucle no acabaría | `para x en xs:` con `agregar(xs, x)` |
| la variable `b` no se usa | En una función, una variable recibe un valor que luego nadie lee | `b = a * 2` y no volver a nombrar `b` |
| el parámetro `alto` no se usa | Una función recibe un parámetro y no lo mira (no se avisa si la función solo tiene `pasar`) | `func area(ancho, alto)` que devuelve `ancho * ancho` |
| cambiar `x` no cambia `xs` | El `para x en xs:` acaba dando otro valor a `x`: la lista (o el texto, o el diccionario) sigue igual | `para x en xs:` con `x = x * 2` |
| el resultado de `mayusculas` no se usa | Una integrada que solo calcula, llamada en su propia línea: no cambia lo que recibe | `mayusculas(nombre)` |
| `largo` también es una función integrada | Defines una función con el nombre de una integrada: se usa la tuya | `func largo(x: entero)` |

## Formato del código

`rau formato programa.rau` reescribe el archivo con el estilo habitual: sangría de 4 espacios (las tabulaciones se convierten), sin espacios al final de línea, comas como `a, b`, un espacio a cada lado de los operadores (`x = a + b`), uno detrás de los `:` (`a: entero`) y ninguno por dentro de paréntesis, corchetes y llaves (`f(a)`, `l[0]`), varios espacios seguidos reducidos a uno, comentarios al final de línea separados por dos espacios, como mucho dos líneas en blanco seguidas y un único salto de línea al final. Conserva los comentarios y no cambia lo que hace el programa; darle formato dos veces da lo mismo que una. Con `--comprobar` no escribe nada y falla si el archivo necesita formato (útil en CI); con `--stdout` muestra el resultado. Lo que hay dentro de un texto no se toca. Por ahora no parte líneas largas, y rechaza los programas que tienen errores.

## Palabras reservadas

`const global importar func estructura enumeracion segun caso devolver si sino mientras para en romper continuar pasar verdadero falso y o no externa clase extiende cuando exportar` (las cinco últimas, para los juegos y los programas de WebAssembly: ver [JUEGOS.md](Juegos)). `paralelo` solo es especial justo delante de `para`.
