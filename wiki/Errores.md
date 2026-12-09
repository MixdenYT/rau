# Entender los errores

Rau está hecho para que cada error se entienda a la primera. Esta página explica cómo leerlos y repasa los que más salen al empezar.

## Cómo se lee un error

```
error: no se puede usar `+` entre texto y entero
  --> e1.rau:2:10
  |
2 | imprimir(edad + 1)
  |          ^^^^^^^^ tipos incompatibles
  = ayuda: si el texto guarda un número (por ejemplo, viene de `leer()`), conviértelo antes de sumar: `entero(...)`; para unirlo a un texto, insértalo: `"edad: {edad}"`
```

| Parte | Qué dice |
|---|---|
| `error: ...` | Qué pasa, en una frase |
| `--> e1.rau:2:10` | Dónde: archivo, línea y columna |
| La línea con `^^^^` debajo | El trozo exacto del código, y qué tiene de malo |
| `= ayuda: ...` | Qué hacer para arreglarlo |

Empieza siempre por la **ayuda**: casi siempre trae escrita la forma correcta.

Hay tres clases de mensaje:

- **`error`**: el programa no se ejecuta hasta que lo arregles. Sale al comprobar, antes de ejecutar nada.
- **`error en ejecución`**: el programa estaba bien escrito, pero al ejecutarse pasó algo imposible (un índice que no existe, dividir entre cero). Se detiene ahí y señala la línea.
- **`aviso`**: el programa se ejecuta, pero esa línea casi seguro no hace lo que querías (una variable que no se usa, un bucle que no da ninguna vuelta). La lista completa está en la [guía](Guia#avisos).

`rau comprobar archivo.rau` enseña los errores y avisos sin ejecutar el programa.

## Los más frecuentes

### Falta `:` al final de la línea

```
error: se esperaba `:` antes del bloque, pero se encontró un salto de línea
  --> e4.rau:2:9
  |
2 | si x > 3
  |         ^ aquí se esperaba `:` antes del bloque
  = ayuda: falta `:` al final de la línea: lo que abre un bloque (`si`, `mientras`, `para`, `func`...) termina en `:`
```

Todo lo que abre un bloque (`si`, `sino`, `mientras`, `para`, `func`, `segun`, `estructura`) acaba en `:`, y lo de dentro va en las líneas de abajo, con sangría.

### Un nombre mal escrito

```
error: la variable `nombr` no está definida
  --> e2.rau:2:10
  |
2 | imprimir(nombr)
  |          ^^^^^ nombre desconocido
  = ayuda: ¿quisiste decir `nombre`?
```

Si hay un nombre parecido, Rau lo propone. Vale igual para funciones, campos, tipos y variantes de una enumeración. Las mayúsculas cuentan: `Total` y `total` son distintos.

### Sumar un texto y un número

Es el error del principio de la página. Lo que se lee con `leer()` es siempre un texto, aunque el usuario escriba cifras:

```python
edad = entero(leer("edad: "))     # ahora sí es un número
imprimir("el año que viene: {edad + 1}")
```

Para meter un número en un texto no hace falta convertirlo: se pone entre llaves.

### Una variable de fuera, dentro de una función

```
error: la variable `total` no está definida
  --> e5.rau:3:5
  |
3 |     total += n
  |     ^^^^^ nombre desconocido
  = ayuda: las funciones no ven las variables del nivel superior; pásala como parámetro o declárala arriba con `global`: `global total = 0`
```

Una función solo ve sus parámetros, sus propias variables, las constantes (`const`) y las variables declaradas con `global`. Lo normal es pasarle lo que necesita y que devuelva el resultado.

### Un índice que no existe

```
error en ejecución: índice 3 fuera de rango: la lista tiene 3 elementos (el último es el índice 2: se empieza a contar en 0)
  --> e3.rau:2:10
  |
2 | imprimir(x[3])
  |          ^^^^ falló aquí
```

Las posiciones empiezan en 0. El último elemento es `lista[largo(lista) - 1]`, o más corto, `lista[-1]`.

### Una lista o un diccionario vacíos, sin tipo

`x = []` no dice de qué es la lista, y Rau necesita saberlo. Se indica al crearla:

```python
numeros: lista[entero] = []
edades: diccionario[texto, entero] = {}
```

### Cambiar el tipo de una variable

Si `x` nació como entero, sigue siendo entero: `x = "hola"` después es un error. Usa otra variable, o convierte el valor (`entero(...)`, `decimal(...)`, `texto(...)`).

Una trampa habitual: `/` da siempre un decimal. Para quedarte con un entero, la división entera es `//`.

### Una condición que no es verdadero o falso

`si x:` con un número o un texto no vale: la condición tiene que ser un booleano. Se escribe la comparación entera: `si x != 0:`, `si nombre != "":`, `si largo(lista) > 0:`.

### Una función que no devuelve lo que calcula

```
error: la función `sumar` puede terminar sin devolver un valor
  --> programa.rau:1:6
  |
1 | func sumar(a: entero, b: entero) -> entero:
  |      ^^^^^ debe devolver entero en todos los caminos
  = ayuda: la última línea calcula un valor pero no lo devuelve: ponle `devolver` delante
```

Una función entrega su resultado con `devolver`; un valor suelto en la última línea (`a + b`) se calcula y se pierde. Si el `devolver` está dentro de un `si`, hace falta otro para cuando la condición no se cumple.

### Un menú que no acaba nunca

```
error en ejecución: la entrada se acabó y el programa sigue pidiendo datos: cuando no queda nada que leer, `leer` devuelve "" (sal del bucle con `romper` al recibirlo)
```

Pasa cuando un programa con un `mientras verdadero:` recibe la entrada de un archivo o de otro programa (`rau menu.rau < respuestas.txt`) y las respuestas se terminan sin la orden de salir. Añade esa orden al archivo, o sal del bucle cuando `leer` devuelva `""`.

### Comparar con palabras

`si x no es 5:`, `si x mayor que 5:` o `si x => 5:` no valen: las comparaciones se escriben con signos, `==`, `!=`, `<`, `>`, `<=` y `>=` (el `=` siempre detrás). Para unir dos, `y` y `o`, con la comparación entera a cada lado: `si x > 5 y x < 20:`.

### Palabras de otro lenguaje

Si escribes `print`, `def`, `return`, `elif`, `while`, `True`, `&&`, `len(...)` o `lista.append(...)`, el error te dice cómo se escribe en Rau. Están todas juntas en [Si vienes de otro lenguaje](Desde-otros-lenguajes).

## Cuando salen varios errores

Arregla el **primero** y vuelve a comprobar. Muchas veces los siguientes son consecuencia del primero y desaparecen solos; Rau ya evita repetir errores en cadena, pero el de más arriba sigue siendo el que manda.

## Si un mensaje no se entiende

Eso es un fallo de Rau, no tuyo. Abre una [incidencia](https://github.com/MixdenYT/rau/issues) con el programa y el mensaje: los mensajes de error tienen sus propias pruebas en el repositorio (`pruebas/diagnosticos.txt`, más de 800 casos) y cada uno que se mejora se añade ahí.
