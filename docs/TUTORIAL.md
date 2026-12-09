# Un programa completo: lista de tareas

Después de [Empezar](EMPEZAR.md), aquí se hace paso a paso un programa de verdad: una lista de tareas que se
guarda en un archivo, con un menú para verlas, añadirlas, marcarlas y borrarlas. Sale todo lo que se usa a
diario: estructuras, listas, archivos, comprobar lo que escribe la gente, pruebas y dos archivos que se importan.

El resultado son dos archivos, juntos en una carpeta:

- `tareas.rau`: qué es una tarea y cómo se guarda. Sin nada que pregunte ni escriba: así se puede probar.
- `agenda.rau`: el menú. Es el que se ejecuta.

## 1. Qué es una tarea

En `tareas.rau`. Una estructura junta los datos de una cosa:

```python
const ARCHIVO = "tareas.txt"

estructura Tarea:
    titulo: texto
    hecha: booleano
```

`Tarea("Comprar pan", falso)` crea una, y `t.titulo` y `t.hecha` leen sus datos.

## 2. Guardarla en una línea

En el archivo, cada tarea será una línea: `x Comprar pan` si está hecha y `- Comprar pan` si no. Dos funciones,
una de ida y otra de vuelta:

```python
func a_linea(t: Tarea) -> texto:
    si t.hecha:
        devolver "x {t.titulo}"
    devolver "- {t.titulo}"

func de_linea(linea: texto) -> Tarea:
    devolver Tarea(subtexto(linea, 2, largo(linea)), empieza_con(linea, "x"))
```

`"x {t.titulo}"` mete el valor dentro del texto. `subtexto(linea, 2, largo(linea))` es la línea sin sus dos
primeras letras.

## 3. Leer y escribir el archivo

```python
func cargar() -> lista[Tarea]:
    tareas: lista[Tarea] = []
    si existe_archivo(ARCHIVO):
        para linea en dividir(leer_archivo(ARCHIVO), "\n"):
            si largo(linea) > 2:
                agregar(tareas, de_linea(linea))
    devolver tareas

func guardar(tareas: lista[Tarea]):
    lineas: lista[texto] = []
    para t en tareas:
        agregar(lineas, a_linea(t))
    escribir_archivo(ARCHIVO, unir(lineas, "\n") + "\n")
```

Una lista vacía necesita que le digas de qué es (`tareas: lista[Tarea] = []`): no hay nada dentro de lo que
deducirlo. La primera vez el archivo no existe; por eso se pregunta antes con `existe_archivo`.

## 4. Lo que escribe la gente

Quien use el programa escribirá el número de una tarea… o cualquier otra cosa. Esta función da la posición en
la lista, o `-1` si lo escrito no vale:

```python
func elegida(dato: texto, cuantas: entero) -> entero:
    si no es_entero(dato):
        devolver -1
    n = entero(dato)
    si n < 1 o n > cuantas:
        devolver -1
    devolver n - 1
```

`entero("hola")` detiene el programa con un error; `es_entero` permite preguntar antes. La gente cuenta desde 1
y las listas desde 0: de ahí el `n - 1`.

## 5. Pruebas

Al final de `tareas.rau`, unas funciones que empiezan por `prueba_` comprueban que lo anterior hace lo que
debe:

```python
func prueba_ida_y_vuelta():
    t = de_linea(a_linea(Tarea("Comprar pan", verdadero)))
    afirmar(t.titulo == "Comprar pan" y t.hecha, "la tarea se guarda y se lee igual")

func prueba_elegida():
    afirmar(elegida("2", 3) == 1, "la tarea 2 es la posición 1")
    afirmar(elegida("9", 3) == -1, "no hay tarea 9")
    afirmar(elegida("hola", 3) == -1, "eso no es un número")
```

```
$ rau probar tareas.rau
✔ prueba_ida_y_vuelta
✔ prueba_elegida

2 pruebas, y pasan todas
```

Cada vez que cambies algo, `rau probar tareas.rau` te dice en un momento si has roto lo que ya funcionaba.

<!-- agenda.rau -->
## 6. El menú

En `agenda.rau`. `importar tareas` trae todo lo del otro archivo:

```python
importar tareas

func mostrar(lista_de_tareas: lista[Tarea]):
    si largo(lista_de_tareas) == 0:
        imprimir("no hay tareas")
    para i en rango(largo(lista_de_tareas)):
        marca = " "
        si lista_de_tareas[i].hecha:
            marca = "x"
        imprimir("{i + 1}. [{marca}] {lista_de_tareas[i].titulo}")

pendientes = cargar()
mientras verdadero:
    orden = leer("(v)er, (a)ñadir, (h)echa, (b)orrar, (s)alir: ")
    si orden == "v":
        mostrar(pendientes)
    sino si orden == "a":
        agregar(pendientes, Tarea(leer("título: "), falso))
        guardar(pendientes)
    sino si orden == "h" o orden == "b":
        i = elegida(leer("número: "), largo(pendientes))
        si i < 0:
            imprimir("no hay ninguna tarea con ese número")
        sino si orden == "h":
            pendientes[i].hecha = verdadero
            guardar(pendientes)
        sino:
            sacar(pendientes, i)
            guardar(pendientes)
    sino si orden == "s":
        romper
    sino:
        imprimir("no entiendo «{orden}»")
```

`mientras verdadero:` repite hasta que un `romper` lo corta. Después de cada cambio se guarda: si el programa
se cierra de golpe, no se pierde nada.

## 7. Usarlo

```
$ rau agenda.rau
(v)er, (a)ñadir, (h)echa, (b)orrar, (s)alir: a
título: Comprar pan
(v)er, (a)ñadir, (h)echa, (b)orrar, (s)alir: a
título: Llamar a Eva
(v)er, (a)ñadir, (h)echa, (b)orrar, (s)alir: h
número: 1
(v)er, (a)ñadir, (h)echa, (b)orrar, (s)alir: v
1. [x] Comprar pan
2. [ ] Llamar a Eva
(v)er, (a)ñadir, (h)echa, (b)orrar, (s)alir: s
```

Y para tenerlo como un programa suelto, que funciona sin instalar Rau:

```
$ rau compilar agenda.rau
$ ./agenda
```

## Para seguir

Ideas para ampliarlo por tu cuenta, de menos a más:

- Una orden `(l)impiar` que borre todas las hechas.
- Que `(v)er` diga al final cuántas quedan por hacer.
- Una fecha en cada tarea (`ahora()` da el momento actual).
- Que se pueda escribir `a Comprar pan` de una vez (`empieza_con` y `subtexto`).

Si algo no compila, el error dice la línea y casi siempre cómo arreglarlo: mira [Entender los errores](ERRORES.md).
Para lo que no ha salido aquí, la [chuleta](CHULETA.md) y las [recetas](RECETAS.md).
