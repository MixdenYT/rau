# Chuleta

Todo lo esencial de Rau en una página, para tenerla abierta mientras escribes. Cada trozo es código que funciona; los detalles están en la [guía](GUIA.md).

## Lo primero del archivo

```python
# Un comentario llega hasta el final de la línea.
importar otro

const IVA = 0.21
global visitas = 0
```

`importar otro` carga `otro.rau`, que está junto al programa; lo suyo se usa como `otro.f()`. `const` es un valor fijo y `global` una variable que ven todas las funciones; los dos van arriba, sin sangría.

## Variables y tipos

```python
edad = 20                       # entero
precio = 9.5                    # decimal
nombre = "Ana"                  # texto
activo = verdadero              # booleano
puntos: lista[entero] = []      # lista vacía: hace falta el tipo
notas = [7.5, 9.0]              # lista[decimal]
edades = {"ana": 20}            # diccionario[texto, entero]
```

Una variable se crea al darle valor y no cambia de tipo. Los tipos son `entero`, `decimal`, `texto`, `booleano`, `lista[tipo]`, `diccionario[clave, valor]` y las estructuras y enumeraciones que definas.

## Textos

```python
saludo = "hola, {nombre}: {edad + 1} años"
imprimir(saludo, largo(saludo))
```

Lo que va entre llaves dentro de un texto se calcula y se inserta. Para una llave de verdad, `{{`.

## Operadores

```python
imprimir(7 + 2, 7 - 2, 7 * 2, 7 / 2, 7 // 2, 7 % 2)
imprimir(edad >= 18 y activo, no activo o edad != 20)
edad += 1
```

`/` da siempre un decimal (`3.5`); `//` es la división entera (`3`) y `%` el resto (`1`). También hay `-=`, `*=` y `/=`.

## Condiciones

```python
si precio > 10.0:
    imprimir("caro")
sino si precio > 5.0:
    imprimir("normal")
sino:
    imprimir("barato")
```

La condición tiene que ser un booleano: `si x != 0:`, no `si x:`.

## Bucles

```python
para i en rango(3):             # 0, 1, 2
    imprimir(i)
para i en rango(10, 0, -5):     # 10, 5
    imprimir(i)
para nota en notas:
    imprimir(nota)
para clave, valor en edades:
    imprimir(clave, valor)
mientras edad < 23:
    edad += 1
    si edad == 22:
        continuar
    si edad > 100:
        romper
```

`rango(n)` va de 0 a n-1; `rango(desde, hasta)` no incluye el final; el tercer valor es el paso.

## Funciones

```python
func area(ancho: decimal, alto: decimal) -> decimal:
    devolver ancho * alto

func contar():
    visitas += 1

contar()
imprimir(area(2.0, 3.5), visitas, otro.f())
```

Los parámetros llevan su tipo, y lo que se devuelve va detrás de `->`. Una función solo ve sus parámetros, las constantes (`const`) y las variables declaradas con `global`.

## Listas y diccionarios

```python
agregar(puntos, 3)
puntos[0] = 4
imprimir(puntos[0], puntos[-1], largo(puntos), contiene(puntos, 4))
edades["luis"] = 31
imprimir(edades["ana"], tiene(edades, "eva"), obtener(edades, "eva", 0))
```

Las posiciones empiezan en 0 y `[-1]` es el último. Leer una clave que no existe detiene el programa: se pregunta con `tiene` o se usa `obtener` con un valor por si no está.

## Estructuras

```python
estructura Punto:
    x: entero
    y: entero

    func mover(este, dx: entero):
        este.x += dx

p = Punto(1, 2)
p.mover(5)
imprimir(p.x, p)
```

El primer parámetro de un método es `este`. No hay herencia.

## Enumeraciones y `segun`

```python
enumeracion Color:
    rojo
    verde

c = Color.verde
segun c:
    caso Color.rojo:
        imprimir("rojo")
    sino:
        imprimir("otro color")
```

En un `segun` cada `caso` termina solo (no hace falta `romper`) y, con una enumeración, hay que cubrir todas las variantes o poner `sino:`.

## Pruebas

```python
func prueba_area():
    afirmar(area(2.0, 2.0) == 4.0, "2 x 2 son 4")
```

`rau probar archivo.rau` ejecuta cada función cuyo nombre empieza por `prueba_`.

## Las órdenes

```bash
rau programa.rau              # ejecutar
rau comprobar programa.rau    # solo buscar errores
rau probar programa.rau       # ejecutar las pruebas
rau compilar programa.rau -o programa   # un ejecutable
rau formato programa.rau      # dar formato al código
```

## Palabras reservadas

`const global importar func estructura enumeracion segun caso devolver si sino mientras para en romper continuar pasar verdadero falso y o no externa clase extiende cuando exportar`. Ninguna sirve como nombre de variable.
