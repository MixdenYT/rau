# Investigación: cómo hacer un "Python rápido"

Este documento resume la investigación que guió el diseño de Rau.

> **Nota histórica.** Las secciones sobre el motor describen la primera implementación, escrita en Rust (closures tipadas y después un JIT con Cranelift). Esa implementación se retiró: hoy el compilador, el runtime y la orden `rau` están escritos en Rau y generan su propio código máquina ([`../compilador/README.md`](https://github.com/MixdenYT/rau/blob/main/compilador/README.md)). Las decisiones sobre el lenguaje (tipos estáticos, HIR especializada, conteo de referencias) siguen vigentes.

## 1. ¿Por qué es lento Python?

CPython compila el código a *bytecode* y lo interpreta con un bucle que despacha instrucción por instrucción. Los estudios que miden el coste de cada característica dinámica coinciden en que los grandes culpables no son la interpretación en sí, sino:

- **El tipado dinámico.** Cada `a + b` tiene que averiguar en ejecución qué tipos tienen `a` y `b` y buscar la operación adecuada. Desde la versión 3.11, CPython "especializa" instrucciones según los tipos que va viendo, pero sigue pagando comprobaciones en cada ejecución.
- **El *boxing*.** Cada número es un objeto en el *heap* con contador de referencias y tipo. Sumar dos enteros implica leer dos objetos y, muchas veces, crear uno nuevo.
- **La vinculación tardía.** Llamar a una función implica buscarla por nombre en un diccionario, y cada llamada reserva un marco de pila.
- **El GIL.** Un candado global impide que dos hilos ejecuten *bytecode* de Python a la vez.

## 2. Cómo lo resuelven otros

**Codon** (MIT) mantiene la sintaxis de Python, pero comprueba los tipos de todo el programa *antes* de ejecutar, con inferencia de tipos al estilo Hindley-Milner, y compila con LLVM sin información de tipos en ejecución. A cambio, prohíbe algunas características dinámicas, como cambiar el tipo de una variable, y usa enteros de 64 bits en lugar de enteros ilimitados. Sus autores informan de mejoras de 10 a 100 veces sobre CPython.

**Mojo** añade a la sintaxis de Python tipos estáticos, estructuras con memoria compacta y un modelo de propiedad inspirado en Rust, y compila con MLIR/LLVM.

**La lección:** la velocidad no sale de un intérprete más listo, sino de **conocer los tipos antes de ejecutar**.

## 3. Decisiones de Rau

| Problema de Python | Decisión en Rau |
|---|---|
| Tipos dinámicos | Tipos estáticos; las variables locales se **infieren** del primer valor, así que el código se ve igual que en Python |
| Cada operación pregunta el tipo | La HIR guarda operaciones **ya especializadas** (`suma de enteros`, `comparación de textos`…) |
| Números en cajas | Los valores numéricos viven en una pila plana de `u64` **sin etiquetas de tipo** |
| Búsqueda de variables por nombre | Las variables se convierten en **ranuras numéricas** al compilar |
| Enteros ilimitados (lentos) | Enteros de 64 bits, como Codon, pero **detectando el desbordamiento** en lugar de dar un resultado incorrecto |
| `if x:` acepta cualquier cosa | Las condiciones deben ser booleanas: más rápido y menos errores |
| GIL | Rau no tiene intérprete global: la concurrencia real queda abierta para el futuro |
| Sangría significativa | Se conserva, con el mismo algoritmo de pila que usa CPython: cada línea con más sangría genera `SANGRIA` y cada nivel cerrado genera `DESANGRIA` |

## 4. Backend de la fase 1: closures tipadas

Antes de llegar al código nativo hacía falta un backend rápido y sencillo. Se probaron dos:

1. **Recorrer el árbol con valores etiquetados** (un `enum Valor`): unas **5 veces más lento** que CPython 3.12. Descartado.
2. **Compilar a closures tipadas:** cada expresión se traduce una sola vez a una closure de Rust que devuelve directamente `i64`, `f64`, `bool` o texto. Las constantes y variables en operaciones enteras se leen sin llamada indirecta, y los errores van en una caja para que los resultados viajen en registros. Resultado: **6 veces más rápido** que la primera versión y **más rápido que CPython** (≈1,25× en recursión y ≈1,9× en bucles).

## 5. Elección del motor definitivo: 7 alternativas medidas

Se implementaron siete formas de ejecutar la misma HIR, y las pruebas exigen que todas den exactamente la misma salida. Esta es la suma de los 4 benchmarks (CPython 3.12: 0,789 s):

| Motor | Idea | Total |
|---|---|---|
| Árbol | Recorrer la HIR con valores etiquetados | 3,117 s |
| Closures | Closures tipadas sin etiquetas | 0,441 s |
| Closures + fusión | Comparar y saltar en una sola closure, `x += k` en el sitio | 0,395 s |
| VM de registros | Bytecode con registros `u64` sin etiquetas | 0,366 s |
| VM + fusión | Constantes precargadas, comparación y salto fusionados | 0,284 s |
| **JIT Cranelift** | **Código máquina nativo** | **0,104 s** |
| JIT con `opt_level=speed` | Igual, con más optimización | 0,105 s (empate) |

**Decisión:** JIT con Cranelift. En la versión 0.2 solo compilaba las funciones numéricas, y el resto usaba closures. Las dos variantes del JIT empataron, y se mantiene `opt_level=speed` porque genera mejor código en general. Los motores experimentales se retiraron del código para mantenerlo simple.

## Fuentes

- Barany, G. *Python Interpreter Performance Deconstructed* (Dyla 2014).
- Shajii, A. et al. *Codon: A Compiler for High-Performance Pythonic Applications and DSLs* (CC 2023) y la documentación de Exaloop.
- Referencia del lenguaje Python: *Lexical analysis — Indentation*.
- Documentación pública de Mojo (Modular).


## 6. Versión 0.3: todo el programa en código máquina

Desde la versión 0.3, el JIT compila también el código de nivel superior, los textos e `imprimir`:

- **Textos con conteo de referencias.** Un texto es un puntero a una estructura con contador, y el puntero nulo es el texto vacío, así que inicializar una variable de texto no cuesta nada. Cada expresión de texto produce una referencia propia, y las funciones de soporte en Rust consumen las que reciben. Al salir de una función se sueltan sus variables.
- **Concatenación en el sitio.** Si un texto no lo comparte nadie, `s = s + "x"` lo amplía sin copiarlo, el mismo truco que usa CPython.
- **Sin fugas.** Un contador de textos vivos debe volver a 0 al terminar cada programa de prueba.
- **Las closures quedan como motor de referencia.** Cada prueba ejecuta el programa con el JIT y con las closures, y exige el mismo resultado.

Como referencia del techo práctico, el mismo algoritmo de `primos` en C con `gcc -O2` tarda 0,020 s, frente a 0,042 s de Rau. La diferencia se explica por las comprobaciones de seguridad (desbordamiento, recursión) y la división con redondeo de Python.

## 7. Barrido de 100 variantes del JIT

Se midieron 100 configuraciones: 96 combinaciones de 6 ajustes (nivel de optimización de Cranelift, asignador de registros, análisis de alias, verificador, control de profundidad solo en funciones recursivas y comprobación de error solo si la función llamada puede fallar) y 4 tamaños de pila. El mejor de 3 intentos se repitió después con 10 intentos para el top 10.

- El asignador `single_pass` es un **35 % más lento**; `backtracking` (el que se usa) es el bueno.
- Todo lo demás queda dentro del **ruido de medición (±2 %)**, y el orden del top 10 cambia de una ronda a otra.
- Única mejora conservada: apagar el verificador de Cranelift, que solo revisa la IR durante la compilación.

**Conclusión:** los ajustes ya están en su óptimo. Más velocidad requiere cambios reales en el compilador (por ejemplo, *inlining* o llevar la profundidad en un registro), no retocar perillas.
