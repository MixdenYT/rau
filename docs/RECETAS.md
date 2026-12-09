# Recetas

Trozos cortos para las tareas de todos los días. Todos funcionan tal cual; debajo de cada uno va lo que imprime.

## Pedir un número al usuario

`leer` devuelve siempre un texto. Antes de convertirlo, comprueba que de verdad es un número:

```python
dato = leer("¿cuántos años tienes? ")
si es_entero(dato):
    edad = entero(dato)
    imprimir("el año que viene, {edad + 1}")
sino:
    imprimir("eso no es un número")
```

## Contar cuántas veces sale cada palabra

```python
frase = "el perro y el gato y el pez"
veces: diccionario[texto, entero] = {}
para palabra en dividir(frase, " "):
    veces[palabra] = obtener(veces, palabra, 0) + 1
para palabra, n en veces:
    imprimir("{palabra}: {n}")
```

```
el: 3
perro: 1
y: 2
gato: 1
pez: 1
```

`obtener(diccionario, clave, valor)` da el valor de la clave o, si no está, el que le pasas. Un diccionario recuerda el orden en que se añadieron las claves.

## Ordenar una lista, y el mayor, el menor y la suma

```python
numeros = [5, 2, 9, 1]
ordenar(numeros)
imprimir(numeros)
invertir(numeros)
imprimir(numeros, maximo(numeros), minimo(numeros), suma(numeros))
```

```
[1, 2, 5, 9]
[9, 5, 2, 1] 9 1 17
```

`ordenar` e `invertir` cambian la lista que reciben y no devuelven nada: se llaman en su propia línea.

## Buscar en una lista

```python
nombres = ["Ana", "Luis", "Eva"]
imprimir(contiene(nombres, "Eva"), posicion(nombres, "Luis"))
```

```
verdadero 1
```

## Leer y escribir un archivo

```python
escribir_archivo("notas.txt", "uno\ndos\n")
agregar_archivo("notas.txt", "tres\n")
si existe_archivo("notas.txt"):
    para linea en dividir(recortar(leer_archivo("notas.txt")), "\n"):
        imprimir("- {linea}")
```

```
- uno
- dos
- tres
```

`escribir_archivo` sustituye lo que hubiera; `agregar_archivo` añade al final. Leer un archivo que no existe detiene el programa, así que se pregunta antes con `existe_archivo`.

## Trabajar con textos

```python
t = "  Hola Mundo  "
imprimir(mayusculas(recortar(t)), largo(recortar(t)), contiene(t, "Hola"))
imprimir(unir(["a", "b", "c"], "-"), subtexto("programa", 0, 3), letras("abc"))
imprimir(repetir("=", 10))
```

```
HOLA MUNDO 10 verdadero
a-b-c pro ['a', 'b', 'c']
==========
```

## Decimales: redondear y convertir

```python
precio = 3.14159
imprimir(redondear(precio, 2), entero(precio), decimal(2) / 3)
```

```
3.14 3 0.6666666666666666
```

`entero(...)` quita los decimales sin redondear. `/` da siempre un decimal; la división entera es `//`.

## Una lista de estructuras

```python
estructura Alumno:
    nombre: texto
    nota: decimal

alumnos = [Alumno("Ana", 7.5), Alumno("Luis", 4.0)]
para a en alumnos:
    si a.nota >= 5.0:
        imprimir("{a.nombre} aprueba")
```

```
Ana aprueba
```

## Un número al azar

```python
dado = aleatorio_entre(1, 6)      # un entero del 1 al 6, los dos incluidos
moneda = aleatorio() < 0.5        # aleatorio() da un decimal entre 0 y 1
```

## Repetir hasta que el usuario acierte

```python
secreto = aleatorio_entre(1, 10)
mientras verdadero:
    dato = leer("adivina (1-10): ")
    si no es_entero(dato):
        imprimir("escribe un número")
        continuar
    si entero(dato) == secreto:
        imprimir("¡acertaste!")
        romper
    imprimir("no, prueba otra vez")
```

## Más

Todas las funciones integradas, con sus parámetros, están en la [guía](GUIA.md#funciones-integradas). Hay un programa corto por tema en los [ejemplos](../ejemplos/).
