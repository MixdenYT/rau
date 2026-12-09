# Preguntas frecuentes

## ¿Qué es Rau?

Un lenguaje de programación en español, con sintaxis parecida a la de Python y tipos estáticos. Los programas se escriben en archivos `.rau` y se pueden ejecutar directamente, compilar a un ejecutable de código máquina o compilar a WebAssembly.

## ¿En qué está escrito?

En Rau. El compilador, el formateador, el servidor de lenguaje y la propia orden `rau` son programas de Rau compilados por sí mismos; el repositorio lleva una `rau` ya compilada (la «semilla») para arrancar. No depende de Rust, C ni LLVM.

## ¿En qué sistemas funciona?

| Sistema | Estado |
|---|---|
| Linux x86-64 | Completo: ejecutar, compilar, probar, formato, LSP |
| Windows x86-64 | Se compila a `.exe` (también desde Linux); todavía no ejecuta un `.rau` directamente ni tiene `rau lsp` |
| Navegador y Node | Con `rau wasm` (ver [Rau en WebAssembly](WebAssembly)) |
| macOS, Linux ARM64 | Sin binarios por ahora |

## ¿Es rápido?

Sí. Compila a código máquina propio, y en los benchmarks del repositorio (`bench/contra-rust.sh`) los programas de Rau tardan de media alrededor de 0,9 veces lo que tardan los mismos programas en Rust con optimizaciones. Compilar es casi instantáneo: un programa pequeño se compila en unas decenas de milisegundos.

## ¿Tengo que escribir los tipos?

Solo en los parámetros de las funciones, en lo que devuelven y al crear una lista o un diccionario vacíos. En el resto Rau los deduce: `x = 5` es un entero sin tener que decirlo. A cambio, una variable no cambia de tipo, y los errores de tipos salen antes de ejecutar.

## ¿Hay valores nulos? ¿Y excepciones?

No hay `null` ni `None`: una variable siempre tiene un valor de su tipo. Tampoco hay excepciones: lo que puede fallar se comprueba antes (`existe_archivo`, `es_entero`, `tiene`, `obtener` con un valor por si no está) y un programa se detiene a propósito con `fallar(mensaje)`.

## ¿Hay clases y herencia?

Hay estructuras con campos y métodos, y enumeraciones (con datos, si hace falta) que se recorren con `segun`. No hay herencia: una estructura puede llevar dentro otra como campo.

## ¿Cómo divido un programa en varios archivos?

Con `importar`: `importar geometria` carga `geometria.rau`, que está junto al programa, y sus funciones se usan como `geometria.area(...)`. Para usar código de otra carpeta o de un repositorio git, se declara en un `rau.toml` ([Paquetes y dependencias](Guia#paquetes-y-dependencias)).

## ¿Puedo hacer juegos o ventanas?

En Windows, un ejecutable de Rau puede llamar a las DLL del sistema, así que puede abrir ventanas y dibujar con OpenGL sin nada más ([Bibliotecas del sistema](Nativo)). Para juegos con motor, Rau funciona como lenguaje de scripts de Falcon Engine ([Rau para juegos](Juegos)).

## ¿Puedo usarlo en una página web?

Sí: `rau wasm programa.rau` genera el WebAssembly y el JavaScript que lo carga ([Rau en WebAssembly](WebAssembly)). El propio compilador también funciona en el navegador.

## ¿Qué editor uso?

Visual Studio Code con la extensión de [`editores/vscode`](https://github.com/MixdenYT/rau/blob/main/editores/README.md) (resaltado, errores en vivo, autocompletado, formato). Con cualquier otro editor que hable LSP, `rau lsp`.

## ¿Por qué mi programa de Python no funciona tal cual?

Rau se parece a Python, pero no es Python en español: las palabras cambian (`print` → `imprimir`, `def` → `func`), los métodos son funciones (`agregar(lista, x)` en vez de `lista.append(x)`) y los tipos son fijos. Las equivalencias están en [Si vienes de otro lenguaje](Desde-otros-lenguajes), y el compilador te va diciendo la forma de Rau cuando escribes la de Python.

## ¿Es estable?

Está en la versión 0.2.0. El lenguaje base no debería cambiar mucho, pero puede haber cambios hasta la 1.0; la [especificación](Especificacion) dice qué partes se consideran estables. El plan está en el [ROADMAP](https://github.com/MixdenYT/rau/blob/main/ROADMAP.md).

## ¿Qué licencia tiene?

MIT. Se puede usar, modificar y distribuir libremente, también en proyectos comerciales.

## ¿Cómo aviso de un fallo o propongo algo?

En las [incidencias](https://github.com/MixdenYT/rau/issues) del repositorio. Un mensaje de error que no se entiende también cuenta como fallo.
