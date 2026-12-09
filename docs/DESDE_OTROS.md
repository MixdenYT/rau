# Si vienes de otro lenguaje

Una chuleta para quien ya programa en Python, JavaScript, Java o C y quiere escribir Rau sin leer toda la [guía](GUIA.md). Si se te escapa algo de la columna izquierda, el propio compilador te dice la forma de la derecha.

## Lo básico

| En otros lenguajes | En Rau |
|---|---|
| `print("hola")`, `console.log("hola")` | `imprimir("hola")` |
| `x = input("nombre: ")` | `x = leer("nombre: ")` |
| `int(input())`, `nextInt()` | `entero(leer())` |
| `var x = 5`, `let x = 5`, `int x = 5` | `x = 5` (o, con el tipo a la vista, `x: entero = 5`) |
| `f"hola {nombre}"`, `"hola " + nombre` | `"hola {nombre}"` (todos los textos insertan valores con llaves) |
| `// comentario`, `/* ... */` | `# comentario` |
| `true`, `false`, `True`, `False` | `verdadero`, `falso` |
| `null`, `None` | no existe: una variable siempre tiene un valor de su tipo |
| `;` al final de la línea | nada: cada instrucción va en su línea |

Una variable no cambia de tipo: si `x` nació como entero, sigue siendo entero.

## Operadores

| En otros lenguajes | En Rau |
|---|---|
| `&&`, `and` | `y` |
| `\|\|`, `or` | `o` |
| `!x`, `not x` | `no x` |
| `===`, `is` | `==` |
| `!==`, `<>` | `!=` |
| `2 ** 3`, `2 ^ 3`, `pow(2, 3)` | `potencia(2, 3)` |
| `7 / 2` (división entera en C o Java) | `7 // 2` (`/` da siempre un decimal) |
| `7 mod 2` | `7 % 2` |
| `x++`, `x--` | `x += 1`, `x -= 1` |
| `a if c else b`, `c ? a : b` | un bloque `si c:` y, debajo, `sino:` |
| `3 < x < 9` | `3 < x y x < 9` |

## Condiciones y bucles

| En otros lenguajes | En Rau |
|---|---|
| `if x > 0 { ... }`, `if x > 0:` | `si x > 0:` y el bloque con sangría |
| `elif`, `else if` | `sino si` |
| `else` | `sino:` |
| `while x > 0:` | `mientras x > 0:` |
| `for i in range(10):`, `for (i = 0; i < 10; i++)` | `para i en rango(10):` |
| `for i in range(1, 11):` | `para i en rango(1, 11):` |
| `for x in lista:` | `para x en lista:` |
| `do { ... } while (c)`, `loop { ... }` | `mientras verdadero:` y, dentro, `romper` |
| `break`, `continue` | `romper`, `continuar` |
| `switch x { case 1: ... default: ... }` | `segun x:` con `caso 1:` y `sino:` (sin `break`: cada caso termina solo) |
| `if x:` con un número o un texto | `si x != 0:` — la condición tiene que ser un booleano |

## Funciones

| En otros lenguajes | En Rau |
|---|---|
| `def f(a, b):`, `function f(a, b) { }` | `func f(a: entero, b: entero) -> entero:` |
| `return x` | `devolver x` |
| parámetros con valor por defecto | no hay: se pasa siempre el argumento |
| `*args` | una lista: `func f(valores: lista[entero]):` |
| devolver varios valores, tuplas | una lista o una estructura |
| `lambda x: x + 1` | una función con nombre |
| `global total` dentro de la función | `global total = 0` una vez, arriba del archivo; dentro se usa sin más |

Los parámetros llevan siempre su tipo, y el tipo que se devuelve va detrás de `->` (si la función no devuelve nada, no se pone).

## Listas, diccionarios y textos

En Rau no hay métodos sobre listas, textos ni diccionarios: son funciones que reciben el valor.

| En otros lenguajes | En Rau |
|---|---|
| `xs = []` | `xs: lista[entero] = []` (una lista vacía necesita su tipo) |
| `xs.append(3)`, `xs.push(3)` | `agregar(xs, 3)` |
| `len(xs)`, `xs.length` | `largo(xs)` |
| `xs.pop()` | `sacar(xs)` |
| `3 in xs`, `xs.includes(3)` | `contiene(xs, 3)` |
| `xs[1:3]` | `sublista(xs, 1, 3)` |
| `[x * 2 for x in xs]` | una lista vacía y un bucle `para` con `agregar` |
| `d = {}` | `d: diccionario[texto, entero] = {}` |
| `"a" in d`, `d.has("a")` | `tiene(d, "a")` |
| `d.get("a", 0)` | `obtener(d, "a", 0)` |
| `del d["a"]` | `quitar(d, "a")` |
| `d.keys()`, `d.values()` | `claves(d)`, `valores(d)` |
| `s.upper()`, `s.split(",")` | `mayusculas(s)`, `dividir(s, ",")` |
| `str(5)`, `int("5")`, `float("2.5")` | `texto(5)`, `entero("5")`, `decimal("2.5")` |
| `"""varias líneas"""` | un texto en una línea, con `\n` donde va el salto |

## Estructuras y enumeraciones

| En otros lenguajes | En Rau |
|---|---|
| `class Punto:`, `struct Punto { }` | `estructura Punto:` con sus campos, `x: entero` |
| `new Punto(1, 2)`, `Punto{x: 1, y: 2}`, `Punto(x=1, y=2)` | `Punto(1, 2)` |
| `self`, `this` | `este`, como primer parámetro de cada método |
| `enum Color { Rojo, Verde }` | `enumeracion Color:` y una variante por línea |
| `Color::Rojo` | `Color.Rojo` |
| `try` / `except`, `throw` | no hay excepciones: se comprueba antes (`existe_archivo`, `es_entero`, `tiene`) y se detiene el programa con `fallar(mensaje)` |

## Otros archivos y matemáticas

| En otros lenguajes | En Rau |
|---|---|
| `import otro`, `from otro import f` | `importar otro` (el archivo `otro.rau`, junto al programa) y `otro.f()` |
| `import math`, `math.sqrt(x)`, `Math.floor(x)` | nada que importar: `raiz(x)`, `piso(x)`, `techo(x)`, `abs(x)` |
| `random.randint(1, 10)` | `aleatorio_entre(1, 10)` |
