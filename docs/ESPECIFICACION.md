# Especificación del lenguaje Rau

Versión de trabajo (borrador previo a la 1.0; implementación 0.2.0). Describe lo que hace la implementación actual y el §10 dice qué partes se consideran ya estables; las pruebas de `pruebas/` (`casos.txt` y `diagnosticos.txt`) y los programas de `ejemplos/` la acompañan. Para una introducción amable, véase [GUIA.md](GUIA.md).

Notación: `A | B` alternativa, `[A]` opcional, `{A}` cero o más, `"x"` texto literal, `NL` salto de línea, `SANGRIA`/`DESANGRIA` inicio y fin de un bloque.

## 1. Estructura léxica

### 1.1 Archivos y codificación

Un programa es uno o varios archivos de texto UTF-8 (ver §8, módulos). Las posiciones de los errores se miden en bytes y se muestran como línea y columna.

### 1.2 Comentarios y espacios

`#` comienza un comentario que llega hasta el final de la línea. Las líneas vacías o con solo un comentario no afectan a la sangría. Espacios, tabulaciones y `\r` separan tokens; una tabulación avanza hasta el siguiente múltiplo de 4 columnas.

### 1.3 Sangría y saltos de línea

Como en Python, la sangría delimita bloques. El lexer mantiene una pila de anchos de sangría que empieza en `[0]`:

- Una línea con más ancho que el tope de la pila apila el ancho y produce `SANGRIA`.
- Una línea con menos ancho desapila hasta igualar y produce un `DESANGRIA` por nivel cerrado. Si el ancho no coincide con ningún nivel, es el error «sangría inconsistente».
- Al final del archivo se cierran todos los niveles abiertos.

Un salto de línea produce `NL` salvo que haya algún `(`, `[` o `{` sin cerrar (contador de profundidad), en cuyo caso se ignora; así las expresiones pueden partirse en varias líneas dentro de paréntesis, corchetes y llaves. No se producen dos `NL` seguidos. No existe continuación de línea con `\`.

### 1.4 Identificadores

```
ident  = (letra | "_") { letra | dígito | "_" }
```

`letra` es cualquier carácter alfabético Unicode (tildes y `ñ` incluidas). Distingue mayúsculas de minúsculas.

### 1.5 Palabras reservadas

```
const global importar func estructura enumeracion segun caso devolver
si sino mientras para en romper continuar pasar verdadero falso y o no
externa clase extiende cuando exportar
```

No pueden usarse como identificadores. Además, los nombres de las funciones integradas (§7) no pueden usarse para definir funciones propias, y `PI` y `E` solo son constantes predefinidas: un programa puede definir las suyas con esos nombres.

### 1.6 Literales numéricos

```
entero   = dígito { dígito | "_" }
decimal  = entero "." dígito { dígito | "_" }
         | (entero | decimal-sin-exponente) ("e"|"E") ["+"|"-"] dígito { dígito }
```

Los guiones bajos se ignoran (`1_000`). Un `.` solo forma parte del número si le sigue un dígito (`3.x` es `3` seguido de `.x`). Un exponente sin dígitos no forma parte del número. Un `entero` fuera de `i64` o un `decimal` no finito es el error «número demasiado grande». No hay signo en el literal: `-7` es la negación unaria de `7`.

### 1.7 Literales de texto

Se escriben entre `"…"` o `'…'` (equivalentes) y no pueden contener un salto de línea. Escapes: `\n \t \r \\ \" \' \0`; cualquier otro es un error. En un texto, `{expr}` inserta el valor de una expresión (§5.4) y `{{`/`}}` son llaves literales; una `}` suelta o una `{` sin cerrar es un error. Dentro de las llaves puede haber textos anidados con cualquier tipo de comilla.

### 1.8 Símbolos

```
( ) [ ] { } , . : ->
+ - * / // %
= += -= *= /=
== != < <= > >=
```

Cualquier otro carácter es un error («carácter inesperado»). Los operadores compuestos no incluyen `//=` ni `%=`.

## 2. Gramática sintáctica

### 2.1 Programa

```
programa      = { NL | importar | declaracion | estructura | enumeracion | funcion | sentencia } FIN
importar      = "importar" ident { "." ident } NL
declaracion   = ("const" | "global") ident [ ":" tipo ] "=" expr NL
enumeracion   = "enumeracion" ident ":" NL SANGRIA { variante NL } DESANGRIA     (al menos una variante)
variante      = ident [ "(" param { "," param } ")" ]                              (los datos llevan tipo)
estructura    = "estructura" ident ":" NL SANGRIA { campo | metodo } DESANGRIA
campo         = ident ":" tipo NL
metodo        = "func" ident "(" [ ident [ "," parametros ] ] ")" [ "->" tipo ] bloque
funcion       = "func" ident "(" [ parametros ] ")" [ "->" tipo ] bloque
parametros    = ident ":" tipo { "," ident ":" tipo } [ "," ]
bloque        = ":" NL SANGRIA { NL | sentencia } DESANGRIA
```

Las sentencias del nivel superior forman el cuerpo principal del programa y se ejecutan en orden. `importar`, `const`, `global`, `estructura`, `enumeracion` y `func` solo pueden aparecer en el nivel superior; dentro de un bloque son errores («solo puede ir en el nivel superior», «no se pueden definir funciones dentro de bloques»). El primer parámetro de un método es el propio objeto y no lleva tipo: su tipo es el de la estructura (por costumbre se llama `este`); un método sin él, o cuyo primer parámetro es de otro tipo, es un error («el método debe recibir el objeto como primer parámetro»).

### 2.2 Tipos

```
tipo = ident [ "." ident ]
     | "lista" "[" tipo "]"
     | "diccionario" "[" tipo "," tipo "]"
```

`ident` es `entero`, `decimal`, `texto`, `booleano` o el nombre de una estructura o enumeración; `modulo.Tipo` nombra un tipo de un módulo importado.

### 2.3 Sentencias

```
sentencia   = asignacion | asig_indice | asig_campo | si | mientras | para | segun
            | "devolver" [ expr ] NL | "romper" NL | "continuar" NL | "pasar" NL | expr NL
asignacion  = ident [ ":" tipo ] "=" expr NL
            | ident ("+=" | "-=" | "*=" | "/=") expr NL
asig_indice = expr "[" expr "]" ("=" | "+=" | "-=" | "*=" | "/=") expr NL
asig_campo  = expr "." ident   ("=" | "+=" | "-=" | "*=" | "/=") expr NL
si          = "si" expr bloque { "sino" "si" expr bloque } [ "sino" bloque ]
mientras    = "mientras" expr bloque
para        = "para" ident "en" expr bloque
segun       = "segun" expr ":" NL SANGRIA { "caso" expr { "," expr } bloque } [ "sino" bloque ] DESANGRIA
```

Un `segun` necesita al menos un `caso`, y `sino` debe ser lo último. La anotación de tipo solo se admite con `=` simple. Una sentencia expresión (`expr NL`) normalmente es una llamada; su valor se descarta.

### 2.4 Expresiones y precedencia

De menor a mayor precedencia:

| Nivel | Operadores | Asociatividad |
|---|---|---|
| 1 | `o` | izquierda |
| 2 | `y` | izquierda |
| 3 | `no` (prefijo) | derecha |
| 4 | `== != < <= > >=`, `en`, `no en` | no asociativa: encadenar es un error |
| 5 | `+ -` | izquierda |
| 6 | `* / // %` | izquierda |
| 7 | `-` (prefijo) | derecha |
| 8 | `a[i]`, `a.campo`, `a.metodo(…)` | izquierda |

```
primaria = entero | decimal | texto | "verdadero" | "falso"
         | "(" expr ")"
         | "[" [ expr { "," expr } [ "," ] ] "]"
         | "{" [ expr ":" expr { "," expr ":" expr } [ "," ] ] "}"
         | ident
         | ident "(" [ expr { "," expr } [ "," ] ] ")"
```

Las comparaciones encadenadas (`a < b < c`) se rechazan con una nota que sugiere `a < b y b < c`. `valor en coleccion` da un booleano: con una lista equivale a `contiene(lista, valor)`, con un texto a `contiene(texto, trozo)` y con un diccionario a `tiene(diccionario, clave)`; `valor no en coleccion` es su negación. La colección se evalúa antes que el valor. Un texto interpolado se reescribe a una concatenación con `texto(expr)` de cada trozo (§5.4).

## 3. Tipos

### 3.1 Tipos del lenguaje

| Tipo | Valores | Representación |
|---|---|---|
| `entero` | enteros con signo de 64 bits | registro |
| `decimal` | coma flotante IEEE-754 de 64 bits | registro |
| `booleano` | `verdadero`, `falso` | registro |
| `texto` | cadenas UTF-8 inmutables | puntero con conteo de referencias (el texto vacío es el puntero nulo) |
| `lista[T]` | secuencia mutable de `T` | puntero con conteo de referencias |
| `diccionario[K, V]` | asociación mutable que recuerda el orden de inserción | puntero con conteo de referencias |
| estructura | registro mutable con campos con nombre | puntero con conteo de referencias |
| enumeración | una variante de un conjunto fijo | entero |

Restricciones actuales:

- `T` de una lista puede ser `entero`, `decimal`, `texto`, `booleano`, una estructura, una enumeración u otra lista (sin límite de niveles). No hay listas de diccionarios.
- `K` de un diccionario es `entero` o `texto`. `V` puede ser cualquier tipo.
- Una estructura no puede contenerse a sí misma; sus campos pueden ser de cualquier tipo, incluidas enumeraciones.

### 3.2 Inferencia y compatibilidad

Los tipos de las variables se infieren de su primera asignación; los de parámetros, retornos, campos y globales/constantes con anotación se escriben. Una variable **no cambia de tipo**. La única conversión implícita es `entero` → `decimal`, que se aplica al asignar a una variable o campo `decimal`, al pasar argumentos, al devolver, en los elementos de un literal de lista y en operaciones aritméticas mixtas. No hay conversiones implícitas en ningún otro sitio: en particular, `si`, `mientras`, `y`, `o` y `no` exigen `booleano`.

Una lista o diccionario vacío (`[]`, `{}`) no tiene tipo propio: necesita una anotación (`v: lista[entero] = []`) o un contexto que lo fije (argumento, retorno, campo, el otro lado de `==` o `+`, o los demás elementos de un literal: en `[[1], []]` la segunda es `lista[entero]`).

### 3.3 Variables y ámbito

- Las variables locales nacen en su primera asignación y viven hasta el final de la función (o del programa si están en el nivel superior), no del bloque. Una variable declarada en una rama no ejecutada no tiene objeto: usarla es un error de ejecución con su posición.
- Las funciones no ven las variables locales del nivel superior. Ven `const`, `global`, funciones, estructuras y enumeraciones.
- Un parámetro o variable local con el nombre de una `global` la tapa. Sin ninguna local de ese nombre, la asignación `g = …` modifica la `global`; por eso una función no puede crear una local que se llame como una `global`.
- Las `const` no se pueden reasignar. Su valor solo puede construirse con literales, operaciones entre ellos, variantes de enumeraciones y constantes definidas antes (no llamadas ni variables).
- Las funciones, estructuras y enumeraciones pueden usarse antes de su definición.

## 4. Semántica de ejecución

### 4.1 Orden

1. Se cargan los módulos importados (§8) y se unen en un solo programa.
2. Se evalúan las `global` (módulos primero, en orden de aparición).
3. Se ejecutan las sentencias del nivel superior en orden.
4. Al terminar, se liberan las globales.

En un juego (un programa con clases, [`JUEGOS.md`](JUEGOS.md)) no hay sentencias del nivel superior: las `global` se evalúan al cargar el juego, antes de que el anfitrión cree ningún objeto, y duran lo que dure el juego.

Una función con valor de retorno debe terminar en `devolver` en todas sus rutas; un `segun` sobre una enumeración que cubre todas las variantes y devuelve en cada caso cuenta como terminación. `romper` y `continuar` solo son válidos dentro de un bucle.

### 4.2 Aritmética

- `entero` con `+ - *` y `-` unario: error de **desbordamiento** si el resultado no cabe en 64 bits (no hay envolvimiento).
- `/` siempre produce `decimal`. Con operandos enteros, ambos se convierten antes. Dividir entre cero (`/`, `//` o `%`, con enteros o decimales) es un error de división entre cero: no se producen `inf` ni `NaN` por división.
- `//` y `%` redondean hacia abajo (como en Python): `-7 // 2 == -4`, `-7 % 2 == 1`. División o resto entre cero: error. `i64::MIN // -1` es desbordamiento.
- `decimal` sigue IEEE-754 en el resto de operaciones (el desbordamiento da `inf`, sin error).
- `texto + texto` concatena. No hay `texto * entero`.
- `lista + lista` (del mismo tipo, de cualquier elemento) crea una lista **nueva** con los elementos de las dos; las originales no cambian y los elementos que son referencias (textos, listas, estructuras) se comparten. `[]` toma el tipo del otro lado. `a += b` con listas **no** crea una lista: añade los elementos de `b` al final de `a` en el sitio, como `extend` en Python, así que quien comparta `a` ve el cambio (`a += a` duplica sus elementos). Ampliar con `+=` una lista que aún no se ha creado es un error de ejecución, igual que `agregar`. `lista * entero` (o `entero * lista`) crea una lista nueva con los elementos repetidos esas veces (vacía si el número es cero o negativo); solo con listas de enteros, decimales, textos o booleanos.

### 4.3 Comparación y lógica

- `== !=` comparan valores del mismo tipo (con `entero`/`decimal` mezclados, el entero se convierte). Los textos se comparan por contenido. Las enumeraciones solo admiten `==` y `!=`.
- `< <= > >=` valen para números y textos (orden lexicográfico por bytes UTF-8).
- Dos listas del mismo tipo se comparan con `==` y `!=` por contenido (mismo largo y mismos elementos en el mismo orden; los decimales con la igualdad de IEEE-754 y las listas y estructuras que contengan, a fondo). `[]` toma el tipo del otro lado. Las listas no admiten `< <= > >=`.
- Dos objetos de la misma estructura se comparan con `==` y `!=` campo a campo, a fondo (como una `dataclass` de Python, no por identidad). Una lista o un objeto siempre es igual a sí mismo. Comparar una variable de estructura sin valor es un error de ejecución. Si los datos se contienen a sí mismos (a través de listas) y la comparación pasa de 10 000 niveles, es un error de ejecución. Las estructuras no admiten `< <= > >=`.
- Los diccionarios, y las listas y estructuras que contienen alguno, **no** se comparan con `==` por ahora.
- `y` y `o` evalúan con cortocircuito y solo aceptan `booleano`. `no` también.

### 4.4 Valores compartidos

Textos, listas, diccionarios y estructuras son referencias con conteo. Asignar (`b = a`), pasar un argumento o guardar en una lista **comparte** el objeto, salvo los textos, que son inmutables. Un objeto se libera cuando se suelta su última referencia. Los datos que se apuntan en círculo (un nodo que guarda una lista en la que está él mismo, un hijo que guarda a su padre) no llegan nunca a cero: los libera el **recolector de ciclos**, que solo mira las listas y los diccionarios que guardan listas, objetos o diccionarios y los objetos con algún campo así (los demás no pueden formar un círculo y no le cuestan nada al programa). Se pone en marcha solo, al crear un objeto, cuando desde la última vez se han creado al menos 10 000 de esos datos y tantos como quedaron vivos entonces; `liberar_ciclos()` lo hace en el momento (al acabar un nivel, por ejemplo) y devuelve cuántos objetos liberó; y al terminar el programa se hace una última vez. No cambia lo que hace un programa: solo cuándo se devuelve la memoria. En un programa que termina bien no queda ningún objeto vivo; si quedara alguno, al terminar se avisa por la salida de errores de cuántos son (`aviso: al terminar quedaron N objeto(s) sin liberar…`), sin cambiar el código de salida.

### 4.5 Listas

`a[i]` con `0 <= i < largo(a)`; un índice negativo cuenta desde el final (`a[-1]` es el último). Fuera de rango es un error de ejecución. `a[i] op= v` lee y escribe el mismo elemento. `para x en a` recorre una vista de la lista; modificar su largo durante el bucle no está especificado.

### 4.6 Diccionarios

`d[k]` falla si la clave no existe; `d[k] = v` añade o reemplaza (conservando la posición original si ya estaba). `para k en d` recorre las claves en orden de inserción. `claves(d)` y `valores(d)` devuelven listas nuevas. Quitar una clave que no existe es un error.

### 4.7 Estructuras

`Nombre(a, b, …)` crea un objeto con **todos** los campos, en el orden de la declaración. Si la estructura define un método `crear` (que no puede devolver valor), `Nombre(args)` recibe en cambio los argumentos de `crear` sin `este`: crea el objeto con cada campo a su valor inicial (`0`, `0.0`, `""`, `falso`, la primera variante, una lista o diccionario vacíos nuevos; un campo de estructura queda sin valor), llama a `crear(objeto, args)` y devuelve el objeto. `crear` también se puede llamar como un método más. `o.campo` lee y `o.campo = v` escribe. `o.metodo(args)` equivale a `Nombre.metodo(o, args)`. Imprimir una estructura muestra `Nombre(campo=valor, …)`.

### 4.8 Enumeraciones y `segun`

Las variantes se escriben `Nombre.variante`. `segun x:` compara `x` con cada patrón del primer `caso` al último usando `==` y ejecuta el cuerpo del primero que coincide; si ninguno coincide, ejecuta `sino` si existe y, si no, no hace nada. Con una enumeración, el `segun` debe cubrir todas las variantes o tener `sino`, y repetir una variante es un error de compilación. Los patrones deben ser del mismo tipo que el sujeto.

Si alguna variante lleva datos (`circulo(radio: decimal)`), los valores de la enumeración son objetos con conteo de referencias, como las estructuras: `Forma.circulo(2.0)` crea uno (los argumentos se ajustan a los tipos de los datos, como en una llamada) y `Forma.vacia` otro sin datos. Sus datos no se pueden leer con `.` ni modificar, y la enumeración no tiene métodos ni se crea con `Forma(...)`. `==` y `!=` comparan la variante y sus datos a fondo (§4.3). En un `segun` sobre ella, cada patrón es `Forma.variante` o `Forma.variante(x, y, …)`: el segundo nombra una variable por dato (o `_` para ignorarlo), que se asigna al entrar en el caso; si la variable ya existe debe tener el mismo tipo. Un caso con varios patrones no puede tomar datos. Una variante no puede contener, directa o indirectamente, un valor de su propia enumeración salvo a través de una lista.

### 4.9 Bucles

`para i en rango(n)` y `rango(a, b)` recorren enteros de `0` a `n-1`, y de `a` a `b-1`; los límites se evalúan una vez. `rango(a, b, p)` va de `p` en `p` sin llegar a `b` (hacia abajo si `p` es negativo; `p == 0` es un error de ejecución). En la cabecera de un `para`, `rango` con uno o dos argumentos no crea ninguna lista; en cualquier otro sitio es una expresión de tipo `lista[entero]` con esos enteros (vacía si `a >= b`). `para x en lista` recorre sus elementos; `para l en texto`, sus letras (como `letras(texto)`); `para k en diccionario`, sus claves. `para k, v en diccionario` recorre las claves (las que había al empezar) y pone en `v` el valor de cada una, leído al principio de la vuelta; quitar dentro del bucle una clave aún no recorrida es un error de ejecución. No vale con listas ni con `paralelo para`. Un `para` introduce la variable del bucle, que sigue viva al terminar.

### 4.10 Llamadas

Los argumentos se evalúan de izquierda a derecha y se pasan por valor (las referencias se comparten). Recursión permitida con un límite de **10 000** llamadas anidadas; superarlo es el error «demasiada recursión».

## 5. Semántica de expresiones concretas

### 5.1 Conversión con `entero`, `decimal`, `texto`

`entero(decimal)` trunca hacia cero y falla si no cabe o es NaN/infinito («no se puede convertir el decimal a entero»); `entero(texto)` interpreta un entero decimal y falla si no lo es (`es_entero(texto)` y `es_decimal(texto)` dicen, sin fallar, si `entero(texto)` o `decimal(texto)` darían un número); `entero(booleano)` da 0 o 1; `entero(variante)` da la posición de la variante en su enumeración. `decimal(x)` análogo (sin variantes). Cualquier otro tipo es un error de compilación. `texto(x)` convierte cualquier valor a su representación impresa.

### 5.2 Impresión

`imprimir(a, b, …)` escribe los valores separados por un espacio y un salto de línea. Los textos se escriben sin comillas; los textos dentro de listas, diccionarios y estructuras se escriben con comillas simples (`['x', 'y']`, como Python). Un decimal se escribe con las menos cifras que, al leerlas, dan el mismo valor (`0.1 + 0.2` es `0.30000000000000004`), siempre con punto o exponente: uno sin parte fraccionaria lleva `.0` (`3.0`). Si su valor absoluto es menor que 10⁻⁴ o es 10¹⁶ o más, va en notación científica, con el signo del exponente y al menos dos cifras en él (`1e+16`, `2.5e-07`, `1.2345678901234568e+17`). Los no finitos se escriben `inf`, `-inf` y `nan`, y el cero negativo `-0.0`. Es lo mismo que escribe Python.

### 5.3 Literales de lista y diccionario

Todos los elementos deben tener el mismo tipo (con `entero` → `decimal` si hay mezcla). Las claves de un literal de diccionario han de ser `entero` o `texto` del mismo tipo.

### 5.4 Interpolación

`"a{e}b"` equivale a `"a" + texto(e) + "b"`. Los errores de tipo dentro de las llaves se señalan en la posición exacta de la expresión.

## 6. Errores

### 6.1 Errores de compilación

Se detectan antes de ejecutar nada y se muestran todos los de la fase semántica a la vez (la fase léxica y la sintáctica paran en el primero). Cada diagnóstico incluye mensaje, posición con el código subrayado y, cuando ayuda, una nota. Categorías:

- **Léxicos:** carácter inesperado, texto sin cerrar, escape desconocido, sangría inconsistente, número demasiado grande, llaves de interpolación mal cerradas.
- **Sintácticos:** se esperaba X pero se encontró Y; sangría inesperada; construcciones fuera de lugar; comparaciones encadenadas.
- **Semánticos:** nombre no definido, tipos incompatibles, argumentos de más o de menos, función sin `devolver` en alguna ruta, `romper`/`continuar` fuera de bucle, `segun` no exhaustivo, asignación a constante, nombres duplicados, módulos que no existen o con sentencias sueltas.
- **Pistas:** cuando se puede, el error lleva una ayuda: el nombre parecido ante una errata («¿quisiste decir `imprimir`?»), cómo se escribe en Rau una palabra de otro lenguaje (`if`, `else`, `while`, `def`, `return`, `print`, `true`, `and`, `int`…), `==` cuando se usa `=` para comparar, y que los bloques van con `:` y sangría, sin llaves ni `;`. También se explica cómo escribir `lista.append(x)` o `texto.length` (`agregar(lista, x)`, `largo(texto)`), `&&`, `||` y `!` (`y`, `o`, `no`), `x++` (`x += 1`), que no hay valor nulo y qué función convierte un tipo en otro (`entero(...)`, `decimal(...)`, `texto(...)`) cuando no encajan. Las dan igual los dos compiladores y las dos órdenes `rau`.

### 6.2 Errores de ejecución

Detienen el programa con código de salida distinto de cero y muestran línea, columna y el código subrayado. También en un ejecutable hecho con `rau compilar`: lleva dentro una tabla con sus archivos y sus líneas (un byte por línea de código, más o menos), y enseña el código si el archivo sigue donde estaba al compilar y no ha cambiado; si no, solo `archivo:línea:columna`. Son:

| Error | Causa |
|---|---|
| desbordamiento | `+ - *`, `-` unario, `abs`, `potencia`, `//`, `%` fuera de 64 bits |
| división entre cero | `/`, `//` o `%` con divisor 0 (entero o decimal) |
| demasiada recursión | más de 10 000 llamadas anidadas |
| índice fuera de rango | `a[i]` con `i` fuera de `-largo..largo-1` |
| clave inexistente | `d[k]` o `quitar(d, k)` |
| lista vacía | `sacar` sobre una lista vacía |
| conversión | `entero(decimal)` no representable; `entero`/`decimal` de un texto inválido |
| objeto sin valor | usar una variable declarada en una rama no ejecutada |
| raíz de negativo | `raiz(x)` con `x < 0` |
| entrada/salida | `leer_archivo`, `escribir_archivo`, `agregar_archivo` que fallan |

Los errores de ejecución no se pueden capturar: Rau no tiene excepciones por ahora.

## 7. Funciones integradas

Tabla completa con ejemplos en la [guía](GUIA.md#funciones-integradas). Resumen por grupos:

- **Entrada y salida:** `imprimir`, `leer`. Con la entrada acabada, `leer` devuelve `""`; un programa que sigue pidiendo datos así (mil veces seguidas) se detiene con un error en vez de no acabar nunca.
- **Conversión:** `texto`, `entero`, `decimal`.
- **Números:** `abs`, `raiz`, `potencia`, `minimo`, `maximo`, `piso`, `techo`, `redondear` (con un segundo argumento entero, `redondear(x, n)` da un `decimal` con `n` cifras detrás del punto; `n` negativo es un error de ejecución); la trigonometría en radianes `sen`, `cos`, `tan`, `asen`, `acos`, `atan`, `atan2` (siempre `decimal`); y las constantes `PI` y `E`. La trigonometría y `potencia` con decimales no usan las funciones del sistema, sino las mismas cuentas (las de fdlibm) en todos los motores: dan el mismo resultado bit a bit con el JIT, en WebAssembly y en los ejecutables, en cualquier sistema.
- **Colecciones:** `largo`, `agregar`, `ordenar`, `invertir`, `mezclar` (desordena la lista al azar, en el sitio), `elegir` (un elemento al azar, sin quitarlo; error si la lista está vacía), `sacar`, `insertar`, `sublista`, `suma`, `minimo`/`maximo` (de una lista), `contiene`, `claves`, `valores`, `tiene`, `quitar`, `obtener`.
  `obtener(diccionario, clave, por_defecto)` da el valor de la clave, o `por_defecto` si no está (con valores que son números, textos o booleanos).
  `sacar(lista)` quita y devuelve el último elemento; `sacar(lista, indice)`, el de esa posición.
  `insertar(lista, indice, valor)` mete el valor en esa posición y corre los siguientes.
  `sublista(lista, desde, hasta)` da una lista nueva con los elementos desde `desde` hasta justo antes de `hasta`.
- **Textos:** `mayusculas`, `minusculas`, `recortar`, `contiene`, `reemplazar`, `dividir`, `unir`, `letras`, `empieza_con`, `termina_con`, `posicion`, `subtexto`, `repetir`.
  `unir(lista, separador)` acepta listas de textos, enteros, decimales o booleanos (cada elemento, como lo escribe `imprimir`).
  `posicion(texto, trozo)` dice en qué letra empieza `trozo` por primera vez (la primera es la 0), o -1 si no está;
  `posicion(lista, valor)`, el índice del primer elemento igual a `valor`, o -1.
  `subtexto(texto, desde, hasta)` da las letras desde `desde` hasta justo antes de `hasta`: `subtexto("hola", 1, 3)` es `"ol"`.
  `letras(texto)` da una lista con cada letra (cada carácter Unicode, aunque ocupe varios bytes):
  `letras("año")` es `["a", "ñ", "o"]`. `texto[i]` lee la letra de la posición `i`
  (negativa, desde el final; fuera del texto es un error de ejecución) y `para letra en texto:` las recorre. Las
  letras no se pueden cambiar (`texto[i] = ...` es un error): un texto no cambia una vez creado. Cada `texto[i]`
  cuenta las letras desde el principio, así que para recorrer un texto largo conviene `para` o `letras(texto)`.
- **Archivos:** `leer_archivo`, `escribir_archivo`, `agregar_archivo`, `existe_archivo`. El error de uno que falla dice el motivo, el mismo en todos los motores: «no existe», «es una carpeta», «no existe la carpeta» (al escribir dentro de una que falta), «no hay permiso» o «no es texto UTF-8 válido». `crear_carpeta` falla si ya hay un archivo con ese nombre.
- **¿Es un número?:** `es_entero(texto)` y `es_decimal(texto)` dicen, sin fallar, si `entero(texto)` o `decimal(texto)` darían un número (con las mismas reglas: espacios alrededor, signo…). Sirven para comprobar lo que escribe alguien antes de convertirlo.
- **Bytes y caracteres:** `bytes(texto)` (sus bytes en UTF-8, como `lista[entero]`), `texto_de_bytes(lista, desde, hasta)` (error si el tramo se sale, si algún valor no está entre 0 y 255 o si no forman UTF-8 válido), `leer_bytes(ruta)`, `escribir_bytes(ruta, lista)`, `es_letra(código)` y `es_alfanumerico(código)` (por código Unicode; `falso` si el código no es de ningún carácter).
- **Aleatorios y tiempo:** `aleatorio()` (decimal en [0, 1)), `aleatorio_entre(a, b)` (entero entre `a` y `b`, ambos incluidos; error si `a > b`), `semilla(n)` (fija la secuencia: misma semilla, mismos números), `ahora()` (segundos desde 1970 UTC, decimal) y `esperar(segundos)` (error si es negativo). El generador no es criptográfico.
- **La red fuera del JIT:** en los ejecutables de código máquina propio de Linux x86-64, `tcp_*` hace lo mismo que con el JIT (lo implementa el runtime escrito en Rau con llamadas al sistema; `tcp_enviar_archivo_gzip` comprime con deflate de códigos fijos, así que el resultado es gzip válido pero ocupa algo más que con el JIT). `http_obtener` y `http_pedir` también funcionan ahí, con los mismos límites (1 MiB, tiempos, solo `http://` y `https://`, hasta 3 redirecciones): como necesitan TLS, lanzan el `curl` del sistema, al que le pasan la dirección, las cabeceras y el cuerpo en archivos temporales privados (modo 0600, en `$TMPDIR` o `/tmp`) que borran al acabar, nunca en la línea de órdenes; si no hay `curl` en el `PATH` devuelven `""`. En los de Windows y en WebAssembly no hay red: `tcp_escuchar` falla y `http_obtener` y `http_pedir` devuelven `""`.
- **Memoria:** `liberar_ciclos()` libera ahora los datos que solo se sostienen entre sí (ver §4.4) y devuelve cuántos objetos eran, contando lo que colgaba de ellos. Dentro de un `paralelo para` no hace nada y devuelve 0.
- **Salida de errores:** `imprimir_error(mensaje)` escribe el texto y un salto de línea por la salida de errores estándar. Donde no la hay (WebAssembly con `rau wasm`, y por ahora los ejecutables de código máquina propio de Windows) lo escribe por la salida normal.
- **Entrada en bytes:** `leer_entrada(n)` devuelve, como `lista[entero]`, hasta `n` bytes de la entrada estándar sin interpretarlos: los que ya hayan llegado o, si no hay ninguno, espera a los primeros. Una lista vacía si la entrada se acabó, si `n` no es positivo o si no hay entrada (WebAssembly sin sistema; por ahora, también en los ejecutables nativos de Windows).
- **Errores propios:** `fallar(mensaje)` acaba el programa con ese error (se muestra como los demás errores de ejecución, con la línea de la llamada, y el código de salida es 1). `afirmar(condición, mensaje)` hace lo mismo solo si la condición es falsa. Son la base de las pruebas: `rau probar archivo.rau` ejecuta, cada una por separado, las funciones sin parámetros cuyo nombre empieza por `prueba_` y dice cuáles acaban bien.
- **Programa:** `salir(código)` termina el programa con ese código de salida (se queda con los 8 bits bajos: de 0 a 255). `crear_carpeta(ruta)` crea la carpeta y las que falten por encima (no pasa nada si ya existe) y `borrar_archivo(ruta)` borra un archivo; fallan si no se puede. `es_carpeta(ruta)` dice si en esa ruta hay una carpeta. `listar_carpeta(ruta)` devuelve una `lista[texto]` con los nombres de lo que hay en la carpeta (archivos y carpetas, sin `.` ni `..`), ordenados; falla si no existe o no es una carpeta (en los ejecutables de Windows todavía no está: falla diciéndolo). `ejecutar_programa(programa, argumentos)` ejecuta otro programa (se busca en `PATH` si no lleva carpeta) con esa `lista[texto]` de argumentos, espera a que termine y devuelve su código de salida como `entero` (128 + la señal si lo paró una); escribe y lee donde este programa, y falla si no se puede ejecutar (tampoco se puede en el navegador ni, por ahora, en los ejecutables nativos de Windows). `argumentos_del_programa()` devuelve, como `lista[texto]`, lo que se escribió detrás del programa al ejecutarlo (sin el nombre del programa); en Windows se separa como `CommandLineToArgvW`. Vacía si el anfitrión no la da (WebAssembly sin sistema, ejecutables nativos de Windows ARM64 por ahora).
- **Red y entorno:** `tcp_escuchar(puerto)` (servidor en todas las interfaces; el puerto 0 elige uno), `tcp_puerto(servidor)`, `tcp_aceptar(servidor)` (espera una conexión y vacía antes la salida pendiente), `tcp_esperar(servidor, milisegundos)` (de 0 a 3600000; acepta y lee sin bloquearse de todas las conexiones que van llegando y devuelve la primera cuya petición está completa, llega al límite, se cierra o pasa de 2 s, ya leída para el siguiente `tcp_leer`; -1 si no hay ninguna a tiempo; en las conexiones que devuelve, los envíos no se bloquean: lo que el cliente aún no acepta espera en una cola de hasta 4 MiB que vacían los siguientes `tcp_esperar`, también tras `tcp_cerrar`, y un cliente que no avanza en 2 s se abandona; al cerrar el servidor se termina de enviar lo pendiente y, si el programa acaba sin cerrarlo, lo pendiente se pierde), `tcp_leer(conexion)` (la petición hasta la línea en blanco, máximo 16 KiB; vacío si el otro lado se va o tarda más de 2 s), `tcp_enviar(conexion, texto)` (los fallos de envío se ignoran), `tcp_enviar_archivo(conexion, ruta)` (envía los bytes de un archivo, binario o de texto), `tcp_enviar_archivo_gzip(conexion, ruta)` (igual, pero comprimido en gzip sobre la marcha), `tamano_archivo(ruta)` (sus bytes), `modificado_archivo(ruta)` (su última modificación, en segundos desde 1970), `crear_fecha(año, mes, día, hora, minuto, segundo)` y `formatear_fecha(segundos, formato)` (calendario gregoriano en UTC, años 1 a 9999; códigos `%Y %m %d %H %M %S %j %u %A %B %z %%`, cualquier otro es un error), `formatear_fecha_en(segundos, formato, desfase)` (con la hora de una zona de desfase fijo, en minutos respecto a UTC, de -1439 a 1439; sin horarios de verano ni zonas por nombre; la fecha local también debe caer en los años 1 a 9999), `http_pedir(método, url, cuerpo, cabeceras)` (igual con `GET`, `POST`, `PUT`, `PATCH` o `DELETE`; cuerpo solo con `POST`, `PUT` y `PATCH`; cabeceras una por línea; un método o una cabecera no válidos dan un texto vacío), `http_obtener(url)` (GET de una dirección `http://` o `https://` con TLS; devuelve el cuerpo, o un texto vacío si falla, tarda más de 5 s, no responde 2xx o pasa de 1 MiB), `tcp_cerrar(h)` y `entorno(nombre)` (variable de entorno, vacío si no existe). Un servidor o una conexión es un `entero`; usar uno cerrado o inexistente es un error. Todo corre en un solo hilo (el recuento de referencias no es atómico): `tcp_aceptar` atiende de uno en uno y `tcp_esperar` reparte entre varias conexiones. Los servidores no hablan TLS (el HTTPS lo pone quien los aloja); el cliente HTTP sí.
- **Bucles:** `rango` (fuera de un `para`, la lista de sus enteros).
- **Código nativo:** `retrollamada(f)` (la dirección de la función `f` del programa, para dársela a una DLL; solo en los ejecutables de Windows x64, ver [`NATIVO.md`](NATIVO.md)).
- **Anfitrión escrito en Rau:** `avisar(objeto, "evento", datos...)` (ejecuta en orden los `cuando evento` de la clase de script del objeto; ver [`NATIVO.md`](NATIVO.md)).

## 8. Módulos

`importar carpeta.archivo` carga `carpeta/archivo.rau`, relativo a la carpeta del archivo principal. Un módulo solo puede contener `importar`, `const`, `global`, `func`, `estructura` y `enumeracion`; las sentencias sueltas son un error. Todos los archivos se unen en un solo programa: sus miembros quedan en el mismo espacio de nombres y las `global` de los módulos se inicializan antes que las del importador. Cada miembro también puede nombrarse con el nombre del archivo como prefijo (`archivo.nombre`, `archivo.Tipo`). Un módulo se carga una sola vez aunque se importe varias veces, y los ciclos de importaciones se toleran por eso mismo. Dos miembros con el mismo nombre en archivos distintos son un error de nombre duplicado. Importar un módulo que no existe es un error. Si hay un `rau.toml` con `[dependencias]` (ver la [guía](GUIA.md#paquetes-y-dependencias)), el primer componente de una ruta que no existe junto al programa puede ser el nombre de una dependencia, y el resto se busca dentro de su carpeta.

## 9. Garantías de implementación

- **Seguridad de tipos:** un programa que compila no puede fallar por un error de tipos en ejecución.
- **Sin comportamiento indefinido:** desbordamiento, índices y divisiones se comprueban; los errores terminan el programa con diagnóstico.
- **Sin fugas** en programas que terminan sin error.
- **Equivalencia de motores:** el JIT (Cranelift) y el motor de referencia (closures) producen la misma salida en todo programa que el segundo soporta (sin listas, diccionarios, estructuras, enumeraciones ni globales). Las optimizaciones de la HIR (plegado de constantes, código muerto, inlining de funciones pequeñas) no cambian el comportamiento observable salvo en un detalle: al sustituir una función sin llamadas por su cuerpo, la profundidad contada para el límite de recursión (§4.10) puede ser menor; lo demás se comprueba con pruebas diferenciales.

## 10. Estabilidad y versiones

Borrador de lo que la 1.0 se compromete a mantener. Hasta que salga la 1.0, todo puede cambiar; desde entonces rige esta sección.

### 10.1 Estable (congelado para la 1.0)

Un programa que solo usa esto y compila con una 1.x seguirá compilando y haciendo lo mismo en cualquier 1.y posterior:

- La estructura léxica (§1): codificación, comentarios, sangría, identificadores, palabras reservadas, literales, escapes e interpolación. Se podrán **añadir** palabras reservadas solo en una versión mayor.
- La gramática (§2), los tipos `entero`, `decimal`, `texto`, `booleano`, listas, diccionarios, estructuras y enumeraciones, con o sin datos (§3), y su inferencia y compatibilidad.
- La semántica de ejecución (§4 y §5): orden de evaluación, aritmética con detección de desbordamiento, división, comparación, valores compartidos, bucles, llamadas y el límite de recursión.
- Que los errores de §6 sean errores (no que se acepte lo que hoy se rechaza), y su posición en el código. El texto exacto de los mensajes **no** es estable.
- Las funciones integradas de entrada y salida, conversión, números, colecciones, textos, archivos, aleatorios y tiempo (§7), con sus nombres, tipos y casos de error. La secuencia exacta de `aleatorio` con una `semilla` sí es estable; sin semilla, no.
- Las fechas: `crear_fecha`, `formatear_fecha`, `formatear_fecha_en` y sus códigos (`%Y %m %d %H %M %S %j %u %A %B %z %%`).
- Los módulos y `importar` (§8) dentro de un mismo proyecto, y `const`.
- Las garantías de §9.

### 10.2 Experimental (puede cambiar en una versión menor)

Se puede usar, pero una 1.x podrá cambiarlo avisando en las notas de la versión:

- **Red:** `tcp_*`, `http_obtener`, `http_pedir` y `entorno`. Son la base de los servidores escritos en Rau y aún les falta, por ejemplo, cabeceras de respuesta en el cliente o TLS en los servidores; puede que acaben en un módulo de la biblioteca en vez de como integradas.
- **`global`:** las variables globales que cambian de valor funcionan con el JIT, en WebAssembly y en los ejecutables, pero no con el motor de referencia (closures), que no las soporta.
- **Paquetes:** `rau.toml`, `[dependencias]` y `rau instalar` (hoy solo descargan por git, sin versiones ni registro).
- **Juegos** (`externa`, `clase … extiende`, `cuando`, `exportar` y `esperar` dentro de eventos): solo con WebAssembly; diseño y reglas en [`JUEGOS.md`](JUEGOS.md).
- **WebAssembly** (`rau wasm`): mismo lenguaje y mismas comprobaciones que el JIT, pero sin archivos, red, `leer`, `esperar` ni variables de entorno; la recursión puede quedarse sin pila antes de las 10 000 llamadas. Ver [`WASM.md`](WASM.md).
- **Las herramientas:** opciones de la línea de órdenes, el formateador (`rau formato`), el servidor de lenguaje y la extensión de VS Code. No forman parte del lenguaje.

### 10.3 Política de versiones y compatibilidad

- Las versiones siguen el esquema `mayor.menor.parche`. Una versión de **parche** solo arregla errores; una **menor** añade cosas (integradas, mensajes mejores, optimizaciones) y puede cambiar lo experimental; una **mayor** es la única que puede romper lo estable.
- Arreglar un caso en que la implementación no cumple esta especificación no cuenta como ruptura: manda la especificación. Si un arreglo así puede romper programas reales, se anuncia en las notas de la versión.
- Antes de quitar o cambiar algo estable, al menos una versión menor lo marca como obsoleto con un aviso de compilación.
- Añadir una función integrada es compatible, aunque un programa ya tuviera una función propia con ese nombre: en ese caso el compilador avisa («`nombre` también es una función integrada») y usa la del programa en todo él. Solo siguen reservados los nombres de las integradas que son parte del lenguaje (`imprimir`, `texto`, `entero`, `decimal`, `rango`, `retrollamada`, `avisar` y `esperar`): definir una función con uno de ellos es un error, y a esa lista no se le añadirá ninguno en una 1.x. Tampoco se puede dar el nombre de una integrada a una estructura, una enumeración, una constante o una global.
- Las optimizaciones no cuentan como cambio observable, salvo lo dicho en §9 sobre la profundidad de recursión.

### 10.4 Cerrado para la 1.0

Lo que quedaba por decidir queda así. Lo que «no entra» sigue siendo un error de compilación, de modo que una versión posterior puede añadirlo sin romper nada:

- **Comparar diccionarios** (`==`, `!=`): no entra; es el error «no se puede usar `==`». Las listas sí se comparan con `==` y `!=`, elemento a elemento.
- **Orden entre listas** (`<`, `<=`, `>`, `>=`): no entra. `ordenar` solo ordena listas de `entero`, `decimal`, `texto` o `booleano`.
- **Listas de diccionarios:** no entran («una lista no puede contener valores de tipo diccionario»). Sí valen un diccionario de listas y una lista de estructuras que tengan un diccionario en un campo.
- **Valores por defecto en los campos y argumentos con nombre:** no entran. Una estructura se crea con todos sus campos, en orden, o con su `crear`.
- **Excepciones:** no entran. Un error en ejecución termina el programa con su diagnóstico (§6); lo que puede fallar de forma esperada se pregunta antes (`existe_archivo`, `tiene`) o devuelve un valor que lo dice (`tcp_aceptar` da `-1`, `http_obtener` da `""`).
- **Versiones y registro de paquetes:** no entran en el lenguaje; `rau.toml` y `rau instalar` siguen siendo experimentales (§10.2).
- **La salida de `imprimir` para decimales:** es estable, como la describe §5.2.
- **Funciones propias con nombre de integrada:** un aviso, no un error (§10.3).
- **Código que no se ejecuta nunca:** lo que sigue a `devolver`, `romper` o `continuar` en el mismo bloque da un aviso («este código no se ejecuta nunca»), no un error: el programa compila y se ejecuta igual.
- **División entre un cero escrito tal cual:** `x / 0`, `x // 0` y `x % 0` (también con `0.0`) dan un aviso («división entre cero») al comprobar; al ejecutar, el programa se detiene en esa línea con el mismo error.
- **Líneas que no hacen nada:** `x = x` («se guarda en sí misma») y comparar una variable consigo misma (`x == x`, `x < x`...: «se compara consigo misma», con lo que da siempre) dan un aviso; con decimales no se avisa de la comparación.
- **Ramas iguales:** un `si` con su `sino`, cada uno con una sola línea y las dos iguales (`devolver 1` o `x = 2` en ambas), da un aviso («las dos ramas hacen lo mismo»).
- **Condiciones imposibles o seguras:** `x == 1 y x == 2` («no se cumple nunca») y `x != 1 o x != 2` («se cumple siempre»), con dos valores distintos escritos tal cual, dan un aviso que propone cambiar `y` por `o` o al revés. Lo mismo con dos límites escritos tal cual: `x > 5 y x < 2` (ningún número entre los dos) y `x < 5 o x > 2` (entre los dos los cubren todos).
- **Una posición más allá de la última:** `lista[largo(lista)]` (o con un texto) da un aviso; el último elemento es `lista[largo(lista) - 1]` o `lista[-1]`.
- **Cambiar un parámetro al final:** si la última línea de una función da un valor a un parámetro (`n = n + 1`), se avisa («este cambio de `n` se pierde»): el parámetro es una copia. No se avisa con `lista += otra`, que añade en la lista de quien llama.
- **Valores que se pisan:** `x = 0` y, en la línea siguiente, `x = 5` da un aviso («este valor de `x` no se usa nunca») en la primera: el valor escrito tal cual se pierde sin leerse. No se avisa si la segunda línea usa `x` o llama a una función.
- **Valor que no se usa:** una línea que solo calcula (`x + 1`, `x == 4`, `x`, `5`) da el aviso «este valor se calcula y no se usa»; si es `x == ...`, recuerda que para guardar se usa un solo `=`. Las llamadas sueltas (`f()`) no avisan.
- **Clave repetida:** en un diccionario escrito con llaves, una clave (texto o entero) que aparece dos veces da el aviso «esta clave está repetida en el diccionario»: solo se queda el último valor.
- **Condición fija:** `si verdadero:`, `si falso:` y `mientras falso:` dan un aviso («esta condición se cumple siempre» o «no se cumple nunca»). `mientras verdadero:` no avisa: es la forma normal de un bucle que se corta con `romper`.
- **Rango vacío:** `para i en rango(5, 1):` con los dos números escritos tal cual y el primero mayor da el aviso «este `rango` está vacío» y recuerda la forma con paso, `rango(5, 1, -1)`.
- **Bucle sin fin:** un `mientras` cuya condición solo usa variables y literales, y en cuyo bloque ninguna de esas variables se asigna, da el aviso «este bucle no termina nunca». No se avisa si dentro hay un `romper`, un `devolver` o una llamada que pudiera cambiarlas (cualquiera salvo `imprimir`, `texto`, `entero`, `decimal` y `largo`).
- **Condición repetida:** un `sino si` con la misma condición que una rama anterior da el aviso «esta condición ya se comprobó más arriba» (su bloque no se ejecuta nunca), y `a y a` u `a o a` dan «a los dos lados de `y` está la misma condición». Solo se compara lo escrito con variables, campos y literales: con una llamada de por medio no se avisa.
- **Valores que se pierden:** en una función, una variable que solo recibe valores y nunca se lee da el aviso «la variable `x` no se usa» (no de nombres que empiezan por `_`), y un parámetro que el cuerpo no nombra da «el parámetro `x` no se usa» (salvo `este`, los que empiezan por `_`, las funciones cuyo cuerpo es solo `pasar` y los programas con errores); un `para x en lista:` cuya última sentencia asigna a `x` da «cambiar `x` no cambia `lista`»; y una integrada que solo calcula (`mayusculas`, `reemplazar`, `raiz`...) llamada como sentencia da «el resultado de `mayusculas` no se usa».
- **Lista que crece al recorrerla:** `agregar` o `insertar` sobre la misma lista que recorre el `para`, en un cuerpo sin más control de flujo, da el aviso «esta lista crece mientras se recorre».

Lo que no está en este documento puede cambiar.
