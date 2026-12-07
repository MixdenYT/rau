#!/usr/bin/env python3
"""Genera el sitio web de Rau (HTML estático) a partir de los documentos del repositorio.

Uso:  python3 web/construir.py [carpeta_de_salida]      (por defecto web/sitio)
Necesita el paquete `markdown` (pip install markdown). No hay JavaScript externo ni fuentes remotas.
"""
import html
import re
import sys
from pathlib import Path

import markdown

RAIZ = Path(__file__).resolve().parent.parent
SALIDA = Path(sys.argv[1]) if len(sys.argv) > 1 else RAIZ / "web" / "sitio"
REPO = "https://github.com/MixdenYT/rau"

# (archivo de origen, página de salida, título, texto del menú)
PAGINAS = [
    ("docs/GUIA.md", "guia.html", "Guía del lenguaje", "Guía"),
    ("docs/ESPECIFICACION.md", "especificacion.html", "Especificación", "Especificación"),
    ("ROADMAP.md", "roadmap.html", "Hoja de ruta", "Hoja de ruta"),
    ("docs/INVESTIGACION.md", "investigacion.html", "Investigación del motor de ejecución", "Investigación"),
]
ENLACES = {Path(o).name: d for o, d, *_ in PAGINAS}
ENLACES["README.md"] = "index.html"

PALABRAS = set("const global importar func estructura enumeracion segun caso devolver si sino mientras para en romper continuar pasar y o no".split())
CONSTANTES = {"verdadero", "falso"}
INTEGRADAS = set(
    "imprimir texto entero decimal rango largo agregar leer abs raiz potencia minimo maximo piso techo redondear sen cos tan asen acos atan atan2 leer_archivo "
    "escribir_archivo agregar_archivo existe_archivo mayusculas minusculas recortar contiene reemplazar dividir unir ordenar "
    "invertir sacar claves valores tiene quitar aleatorio aleatorio_entre semilla ahora esperar tcp_escuchar tcp_puerto tcp_aceptar tcp_leer tcp_enviar tcp_enviar_archivo tcp_cerrar entorno tamano_archivo modificado_archivo http_obtener crear_fecha formatear_fecha tcp_enviar_archivo_gzip http_pedir formatear_fecha_en tcp_esperar "
    "bytes texto_de_bytes leer_bytes escribir_bytes es_letra es_alfanumerico retrollamada avisar argumentos_del_programa salir ejecutar_programa crear_carpeta borrar_archivo leer_entrada imprimir_error liberar_ciclos letras empieza_con termina_con posicion subtexto insertar sublista repetir suma".split()
)
TIPOS = {"booleano", "lista", "diccionario"} | {"entero", "decimal", "texto"}
TOKEN = re.compile(
    r"""(?P<comentario>\#[^\n]*)|(?P<texto>"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')|(?P<numero>\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?)|(?P<palabra>[^\W\d]\w*)""",
    re.UNICODE,
)


def resaltar(codigo: str) -> str:
    """Colorea código Rau con <span class="t-…">; el resto se escapa tal cual."""
    salida, pos = [], 0
    for m in TOKEN.finditer(codigo):
        salida.append(html.escape(codigo[pos : m.start()]))
        pos = m.end()
        texto, tipo = m.group(), m.lastgroup
        if tipo == "palabra":
            if texto in PALABRAS:
                tipo = "clave"
            elif texto in CONSTANTES:
                tipo = "const"
            elif texto in INTEGRADAS:
                tipo = "func"
            elif texto in TIPOS:
                tipo = "tipo"
            else:
                salida.append(html.escape(texto))
                continue
        salida.append(f'<span class="t-{tipo}">{html.escape(texto)}</span>')
    salida.append(html.escape(codigo[pos:]))
    return "".join(salida)


def parece_rau(codigo: str) -> bool:
    return re.search(r"^\s*(func|si|sino|para|mientras|estructura|enumeracion|segun|imprimir|importar|const|global)\b", codigo, re.M) is not None


def bloques_de_codigo(cuerpo: str) -> str:
    def cambiar(m):
        lang, codigo = m.group(1), html.unescape(m.group(2))
        if lang in ("python", "rau") or (lang is None and parece_rau(codigo)):
            return f'<pre class="rau"><code>{resaltar(codigo)}</code></pre>'
        return m.group(0)

    return re.sub(r'<pre><code(?: class="language-(\w+)")?>(.*?)</code></pre>', cambiar, cuerpo, flags=re.S)


def reescribir_enlaces(cuerpo: str) -> str:
    def cambiar(m):
        ruta, ancla = m.group(1), m.group(2) or ""
        nombre = ruta.rsplit("/", 1)[-1]
        if nombre in ENLACES:
            return f'href="{ENLACES[nombre]}{ancla}"'
        if re.match(r"^(https?:|mailto:|#)", ruta):
            return m.group(0)
        # Archivos del repositorio (ejemplos, editores, crates…): a GitHub.
        return f'href="{REPO}/blob/main/{ruta.lstrip("./")}{ancla}"'

    return re.sub(r'href="([^"#]+?)(#[^"]*)?"', cambiar, cuerpo)


def convertir(ruta: Path) -> tuple[str, str]:
    md = markdown.Markdown(extensions=["fenced_code", "tables", "toc", "sane_lists"], extension_configs={"toc": {"permalink": "¶"}})
    cuerpo = md.convert(ruta.read_text(encoding="utf-8"))
    return reescribir_enlaces(bloques_de_codigo(cuerpo)), md.toc


CSS = """
:root{--fondo:#fbfaf7;--texto:#1d2330;--suave:#5b6577;--borde:#e2dfd6;--marca:#1f6fd1;--acento:#f2b705;--codigo:#f1efe8;--tarjeta:#fff;
--c-clave:#b0307a;--c-texto:#1a7f4b;--c-num:#b45309;--c-com:#7a8294;--c-func:#1f6fd1;--c-tipo:#7c3aed;--c-const:#b45309}
:root[data-tema=oscuro]{--fondo:#12161d;--texto:#e6e9ef;--suave:#9aa4b5;--borde:#2a313d;--marca:#6aa9ff;--acento:#f2c94c;--codigo:#1a2029;--tarjeta:#171c25;
--c-clave:#f08bc4;--c-texto:#7fd6a0;--c-num:#f0b36a;--c-com:#7a8699;--c-func:#7db4ff;--c-tipo:#b79cff;--c-const:#f0b36a}
@media (prefers-color-scheme:dark){:root:not([data-tema=claro]){--fondo:#12161d;--texto:#e6e9ef;--suave:#9aa4b5;--borde:#2a313d;--marca:#6aa9ff;--acento:#f2c94c;--codigo:#1a2029;--tarjeta:#171c25;
--c-clave:#f08bc4;--c-texto:#7fd6a0;--c-num:#f0b36a;--c-com:#7a8699;--c-func:#7db4ff;--c-tipo:#b79cff;--c-const:#f0b36a}}
*{box-sizing:border-box}
html{scroll-behavior:smooth}
body{margin:0;background:var(--fondo);color:var(--texto);font:17px/1.65 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
a{color:var(--marca)}
header{border-bottom:1px solid var(--borde);background:var(--fondo);position:sticky;top:0;z-index:5}
.barra{max-width:920px;margin:0 auto;padding:10px 16px;display:flex;align-items:center;gap:6px 18px;flex-wrap:wrap}
.logo{font-weight:800;font-size:1.25rem;color:var(--texto);text-decoration:none;margin-right:auto}
nav{display:flex;gap:4px 16px;flex-wrap:wrap}
nav a{color:var(--suave);text-decoration:none;font-size:.95rem}
nav a:hover,nav a[aria-current]{color:var(--texto)}
nav a[aria-current]{border-bottom:2px solid var(--acento)}
button#tema{background:none;border:1px solid var(--borde);color:var(--suave);border-radius:8px;padding:2px 10px;cursor:pointer;font:inherit;font-size:.9rem}
main{max-width:820px;margin:0 auto;padding:28px 16px 64px}
h1,h2,h3{line-height:1.25;margin:1.8em 0 .5em}
h1{margin-top:.4em;font-size:2.1rem}
h2{font-size:1.5rem;border-bottom:1px solid var(--borde);padding-bottom:.2em}
h3{font-size:1.2rem}
.headerlink{margin-left:.4em;text-decoration:none;opacity:0;font-weight:400}
h1:hover .headerlink,h2:hover .headerlink,h3:hover .headerlink{opacity:.6}
code{background:var(--codigo);padding:.1em .35em;border-radius:5px;font:.88em ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
pre{background:var(--codigo);border:1px solid var(--borde);border-radius:10px;padding:14px 16px;overflow-x:auto;line-height:1.5}
pre code{background:none;padding:0;font-size:.9rem}
table{border-collapse:collapse;display:block;overflow-x:auto;max-width:100%}
th,td{border:1px solid var(--borde);padding:6px 12px;text-align:left;vertical-align:top}
th{background:var(--codigo)}
blockquote{margin:1em 0;padding:.2em 1em;border-left:4px solid var(--acento);color:var(--suave)}
.t-clave{color:var(--c-clave);font-weight:600}.t-texto{color:var(--c-texto)}.t-numero{color:var(--c-num)}
.t-comentario{color:var(--c-com);font-style:italic}.t-func{color:var(--c-func)}.t-tipo{color:var(--c-tipo)}.t-const{color:var(--c-const)}
.heroe{padding:34px 0 8px}
.heroe h1{font-size:2.8rem;margin:0}
.heroe p.lema{font-size:1.25rem;color:var(--suave);max-width:36em}
.botones{display:flex;gap:12px;flex-wrap:wrap;margin:18px 0}
.boton{display:inline-block;padding:9px 18px;border-radius:10px;border:1px solid var(--borde);text-decoration:none;color:var(--texto);background:var(--tarjeta)}
.boton.primario{background:var(--marca);border-color:var(--marca);color:#fff}
.tarjetas{display:grid;grid-template-columns:repeat(auto-fit,minmax(230px,1fr));gap:14px;margin:26px 0}
.tarjeta{background:var(--tarjeta);border:1px solid var(--borde);border-radius:12px;padding:6px 18px 12px}
.tarjeta h3{margin:.7em 0 .3em}
footer{border-top:1px solid var(--borde);color:var(--suave);font-size:.9rem}
footer div{max-width:920px;margin:0 auto;padding:18px 16px}
@media (max-width:560px){body{font-size:16px}.heroe h1{font-size:2.2rem}h1{font-size:1.7rem}}
"""

JS = """(function(){var r=document.documentElement,b=document.getElementById('tema');
try{var g=localStorage.getItem('tema');if(g)r.dataset.tema=g}catch(e){}
function oscuro(){return r.dataset.tema?r.dataset.tema==='oscuro':matchMedia('(prefers-color-scheme: dark)').matches}
b.onclick=function(){var n=oscuro()?'claro':'oscuro';r.dataset.tema=n;try{localStorage.setItem('tema',n)}catch(e){}}})();"""

FAVICON = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='7' fill='%231f6fd1'/%3E%3Cpath d='M9 6h9a6 6 0 0 1 1.5 11.8L24 26h-5.4l-4-8H14v8H9V6zm5 4.5v3.5h3.5a1.75 1.75 0 0 0 0-3.5H14z' fill='%23f2b705'/%3E%3C/svg%3E"


def pagina(titulo: str, cuerpo: str, actual: str, descripcion: str, clase: str = "") -> str:
    menu = "".join(
        f'<a href="{d}"{" aria-current=\"page\"" if d == actual else ""}>{html.escape(m)}</a>' for _, d, _, m in PAGINAS
    )
    nombre = "Rau" if titulo == "Rau" else f"{titulo} · Rau"
    return f"""<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(nombre)}</title>
<meta name="description" content="{html.escape(descripcion)}">
<link rel="icon" href="{FAVICON}">
<style>{CSS}</style>
</head>
<body>
<header><div class="barra"><a class="logo" href="index.html">🦜 Rau</a><nav>{menu}<a href="{REPO}">GitHub</a></nav><button id="tema" type="button" aria-label="Cambiar entre tema claro y oscuro">Tema</button></div></header>
<main class="{clase}">
{cuerpo}
</main>
<footer><div>Rau es software libre (licencia MIT). <a href="{REPO}">Código en GitHub</a>.</div></footer>
<script>{JS}</script>
</body>
</html>
"""


INICIO = """
<section class="heroe">
<h1>🦜 Rau</h1>
<p class="lema">Un lenguaje de programación en español, con la sencillez de Python y la velocidad de un lenguaje compilado.</p>
<div class="botones"><a class="boton primario" href="guia.html">Empezar con la guía</a><a class="boton" href="especificacion.html">Especificación</a><a class="boton" href="__REPO__">Código</a></div>
</section>
__CODIGO__
<div class="tarjetas">
<div class="tarjeta"><h3>En español</h3><p>Palabras clave, mensajes de error y documentación en tu idioma: <code>si</code>, <code>mientras</code>, <code>para</code>, <code>func</code>, <code>devolver</code>.</p></div>
<div class="tarjeta"><h3>Tipos estáticos</h3><p>Los tipos de las variables se infieren y los errores salen antes de ejecutar, con el código subrayado y una nota que ayuda.</p></div>
<div class="tarjeta"><h3>Rápido de verdad</h3><p>Compila a código máquina con Cranelift al arrancar: de 4× a 29× más rápido que Python en los programas de prueba, con desbordamientos y divisiones comprobados.</p></div>
<div class="tarjeta"><h3>Con herramientas</h3><p>Formateador, servidor de lenguaje para tu editor, gramática tree-sitter, módulos y dependencias, y ejecutables independientes.</p></div>
</div>
<h2>Instalación</h2>
<p>Necesitas <a href="https://rustup.rs">Rust</a> 1.85 o superior.</p>
__INSTALAR__
<h2>Uso</h2>
__USO__
<p>Sigue con la <a href="guia.html">guía del lenguaje</a>, mira la <a href="roadmap.html">hoja de ruta</a> o lee cómo se eligió el motor de ejecución en la <a href="investigacion.html">investigación</a>.</p>
"""

EJEMPLO = """# Una estructura con métodos, una enumeración y una interpolación
enumeracion Color:
    rojo
    verde

estructura Punto:
    px: entero
    py: entero

    func distancia2(este) -> entero:
        devolver este.px * este.px + este.py * este.py

func fibonacci(n: entero) -> entero:
    si n < 2:
        devolver n
    devolver fibonacci(n - 1) + fibonacci(n - 2)

p = Punto(3, 4)
imprimir("distancia² =", p.distancia2())
para i en rango(10):
    imprimir("fib({i}) =", fibonacci(i))
"""

INSTALAR = """git clone https://github.com/MixdenYT/rau.git
cd rau
cargo install --path crates/rau_cli"""

USO = """rau programa.rau              # ejecutar
rau comprobar programa.rau    # solo sintaxis y tipos
rau compilar programa.rau     # ejecutable independiente
rau formato programa.rau      # dar formato al código
rau instalar                  # descargar las dependencias de rau.toml
rau lsp                       # servidor de lenguaje para editores"""


def bloque(codigo: str, rau: bool = False) -> str:
    contenido = resaltar(codigo) if rau else html.escape(codigo)
    return f'<pre{" class=\"rau\"" if rau else ""}><code>{contenido}</code></pre>'


def construir() -> list[str]:
    SALIDA.mkdir(parents=True, exist_ok=True)
    escritas = []
    inicio = (
        INICIO.replace("__REPO__", REPO)
        .replace("__CODIGO__", bloque(EJEMPLO, rau=True))
        .replace("__INSTALAR__", bloque(INSTALAR))
        .replace("__USO__", bloque(USO))
    )
    (SALIDA / "index.html").write_text(
        pagina("Rau", inicio, "index.html", "Rau: un lenguaje de programación en español, con sintaxis tipo Python, tipos estáticos y compilación a código máquina."),
        encoding="utf-8",
    )
    escritas.append("index.html")
    for origen, destino, titulo, _ in PAGINAS:
        cuerpo, _toc = convertir(RAIZ / origen)
        (SALIDA / destino).write_text(pagina(titulo, cuerpo, destino, f"{titulo} del lenguaje de programación Rau."), encoding="utf-8")
        escritas.append(destino)
    return escritas


def comprobar_enlaces(paginas: list[str]) -> list[str]:
    """Todos los enlaces internos (a páginas y a anclas) tienen que existir."""
    ids = {p: set(re.findall(r'\bid="([^"]+)"', (SALIDA / p).read_text(encoding="utf-8"))) for p in paginas}
    errores = []
    for p in paginas:
        for destino, ancla in re.findall(r'href="([^":]*?\.html)?(#[^"]*)?"', (SALIDA / p).read_text(encoding="utf-8")):
            if not destino and not ancla:
                continue
            objetivo = destino or p
            if objetivo not in ids:
                errores.append(f"{p}: enlace a una página que no existe: {objetivo}")
            elif ancla and ancla[1:] not in ids[objetivo]:
                errores.append(f"{p}: enlace a un ancla que no existe: {objetivo}{ancla}")
    return errores


if __name__ == "__main__":
    paginas = construir()
    problemas = comprobar_enlaces(paginas)
    for p in problemas:
        print("ERROR", p, file=sys.stderr)
    print(f"{len(paginas)} páginas en {SALIDA}")
    sys.exit(1 if problemas else 0)
