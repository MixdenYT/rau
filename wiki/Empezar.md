# Empezar con Rau

De no tener nada instalado a un programa que funciona, con sus pruebas y su ejecutable. Unos diez minutos.

## 1. Instalar

**Linux (x86-64).** Una línea; descarga un solo archivo de unos 3 MB y lo deja en `~/.local/bin`:

```bash
curl -fsSL https://raw.githubusercontent.com/MixdenYT/rau/main/instalar.sh | sh
rau version
```

Si `rau` no se encuentra después de instalar, falta `~/.local/bin` en el `PATH`: añade `export PATH="$HOME/.local/bin:$PATH"` a tu `~/.bashrc` y abre otra terminal.

**Windows (x86-64).** Descarga `rau-windows-x86_64.exe` (o el `.zip`) de la [última publicación](https://github.com/MixdenYT/rau/releases). En Windows `rau` todavía no ejecuta un `.rau` directamente: se compila con `rau compilar programa.rau -o programa.exe` y se ejecuta el `.exe`.

**macOS.** Por ahora no hay binarios.

**Desde las fuentes** (Linux): `git clone https://github.com/MixdenYT/rau.git`, entrar en la carpeta y `sh herramientas/construir.sh`. Deja la orden en `target/rau-propio/rau` en unos segundos, sin instalar nada más.

## 2. El primer programa

Crea un archivo `hola.rau`:

```python
nombre = "mundo"
imprimir("hola, {nombre}")
```

Y ejecútalo:

```bash
rau hola.rau
```

```
hola, mundo
```

Tres cosas que ya se ven aquí: una variable se crea al darle valor, dentro de un texto lo que va entre llaves se calcula y se inserta, y no hay punto y coma ni `main`: el archivo se ejecuta de arriba abajo.

## 3. Un programa de verdad

Guarda esto como `notas.rau`:

```python
func media(notas: lista[decimal]) -> decimal:
    devolver suma(notas) / largo(notas)

func prueba_media():
    afirmar(media([4.0, 6.0]) == 5.0, "la media de 4 y 6 es 5")

notas = [7.5, 9.0, 4.5]
m = media(notas)
imprimir("media: {m}")
si m >= 5.0:
    imprimir("aprobado")
sino:
    imprimir("suspenso")
para i en rango(largo(notas)):
    imprimir("nota {i + 1}: {notas[i]}")
```

```bash
rau notas.rau
```

```
media: 7.0
aprobado
nota 1: 7.5
nota 2: 9.0
nota 3: 4.5
```

Lo que hay que saber para leerlo:

- **Funciones:** `func nombre(parámetro: tipo) -> tipo_que_devuelve:`. Los parámetros llevan siempre su tipo; las variables normales no, Rau lo deduce.
- **Bloques:** la línea acaba en `:` y lo de dentro va con sangría (4 espacios).
- **Tipos:** `entero`, `decimal`, `texto`, `booleano`, `lista[tipo]`, `diccionario[clave, valor]` y las estructuras y enumeraciones que definas. Una variable no cambia de tipo.
- **Palabras:** `si` / `sino si` / `sino`, `mientras`, `para ... en`, `devolver`, `romper`, `continuar`, `verdadero`, `falso`, `y`, `o`, `no`.

## 4. Comprobar, probar y compilar

```bash
rau comprobar notas.rau        # solo mira si hay errores, sin ejecutar
rau probar notas.rau           # ejecuta las funciones prueba_...()
rau compilar notas.rau -o notas   # un ejecutable de código máquina, sin dependencias
./notas
rau formato notas.rau          # deja el código con el formato estándar
```

`rau probar` responde:

```
✔ prueba_media

1 prueba, y pasa
```

El ejecutable de este ejemplo ocupa unos 60 KB y no necesita tener Rau instalado para funcionar. Si la salida acaba en `.exe`, es un ejecutable de Windows (se puede generar desde Linux).

## 5. Cuando algo falla

Rau explica cada error señalando el sitio y, casi siempre, diciendo qué escribir en su lugar:

```
error: la variable `nombr` no está definida
  --> e2.rau:2:10
  |
2 | imprimir(nombr)
  |          ^^^^^ nombre desconocido
  = ayuda: ¿quisiste decir `nombre`?
```

En [Entender los errores](Errores) está cómo leerlos y los más frecuentes.

## 6. El editor

Para Visual Studio Code hay una extensión con resaltado, errores mientras escribes, autocompletado y formato: está en [`editores/vscode`](https://github.com/MixdenYT/rau/blob/main/editores/README.md). Cualquier editor con LSP (Neovim, Helix, Zed) puede usar `rau lsp`.

## Todas las órdenes

| Orden | Qué hace |
|---|---|
| `rau archivo.rau [argumentos]` | Ejecuta el programa |
| `rau comprobar archivo.rau` | Comprueba sintaxis y tipos, sin ejecutar (admite varios archivos o una carpeta: `rau comprobar .`) |
| `rau probar archivo.rau [texto]` | Ejecuta las pruebas (`prueba_...`); con un texto, solo las que lo llevan en el nombre. Con una carpeta (`rau probar .`), las de todos sus archivos |
| `rau compilar archivo.rau [-o salida]` | Genera un ejecutable (de Windows si acaba en `.exe`) |
| `rau wasm archivo.rau [-o carpeta]` | Compila a WebAssembly, para el navegador o Node |
| `rau formato archivo.rau` | Da formato al código (`--comprobar` solo avisa; admite varios archivos o una carpeta) |
| `rau instalar` | Descarga las dependencias de `rau.toml` |
| `rau lsp` | Servidor de lenguaje para editores |
| `rau ayuda [orden]` | La ayuda, o la explicación de una orden |

Con `--tiempo` delante del archivo, `rau` dice cuánto tardó en compilar y en ejecutar.

## Y ahora

- El [tutorial](Tutorial): un programa completo (una lista de tareas), paso a paso.
- La [guía del lenguaje](Guia): todo, por orden.
- La [chuleta](Chuleta): lo esencial en una página.
- Las [recetas](Recetas): trozos cortos para las tareas de todos los días.
- [Si vienes de otro lenguaje](Desde-otros-lenguajes): tablas de equivalencias con Python, JavaScript, Java y C.
- Los [ejemplos](Ejemplos) del repositorio: un archivo corto por tema.
