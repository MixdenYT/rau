//! El compilador de Rau escrito en Rau (`compilador/`) tiene que dar exactamente lo mismo que el escrito en Rust.
//! Aquí se ejecuta con el JIT sobre los programas del repositorio (también sobre sí mismo) y sobre casos con
//! errores, y se compara lo que vuelca con lo que dan `rau_sintaxis::lexer` y `rau_sintaxis::parser`.

use rau_semantica::hir::{Expr as HExpr, Op, Pos, Sent as HSent};
use rau_sintaxis::ast::*;
use rau_sintaxis::lexer::{Parte, Tok, Token};
use rau_sintaxis::Diagnostico;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Ejecuta `compilador/rau.rau` con esas órdenes (una por línea) y devuelve lo que escribe para cada una.
fn compilador_en_rau(ordenes: &[String]) -> Vec<String> {
    let carpeta = raiz().join("compilador");
    let leer = |k: &str| std::fs::read_to_string(carpeta.join(k)).ok().map(|t| (k.to_string(), t));
    let (_, principal) = leer("rau.rau").expect("falta compilador/rau.rau");
    let (fuentes, ast) = rau_sintaxis::modulos::cargar("rau.rau", "rau.rau", principal, &leer);
    let donde = |d: &Diagnostico| {
        let (f, r) = fuentes.localizar(&d.span).expect("el error debe caer en algún archivo");
        let linea = f.texto[..r.start].matches('\n').count() + 1;
        format!("{}:{linea}: {} [{}] ({})", f.nombre, d.mensaje, &f.texto[r], d.etiqueta)
    };
    let ast = ast.unwrap_or_else(|d| panic!("el compilador en Rau no se puede leer: {}", donde(&d)));
    let hir = rau_semantica::comprobar(&ast).unwrap_or_else(|e| panic!("el compilador en Rau tiene errores:\n{}", e.iter().map(&donde).collect::<Vec<_>>().join("\n")));
    let entrada = ordenes.join("\n") + "\n";
    let mut salida = Vec::new();
    if let Err(e) = rau_interprete::ejecutar_con(&hir, &mut salida, &mut entrada.as_bytes()) {
        let d = Diagnostico::new(e.0, e.1.unwrap_or(0..0), "");
        panic!("el compilador en Rau falló al ejecutarse: {}\n{}", donde(&d), String::from_utf8_lossy(&salida).lines().rev().take(5).collect::<Vec<_>>().join("\n"));
    }
    assert_eq!(rau_interprete::objetos_vivos(), 0, "el compilador en Rau dejó memoria sin liberar");
    let salida = String::from_utf8(salida).unwrap();
    let partes: Vec<String> = salida.split("=== fin\n").map(str::to_string).collect();
    assert_eq!(partes.len(), ordenes.len() + 1, "una respuesta por orden");
    partes[..ordenes.len()].to_vec()
}

/// Los programas de Rau del repositorio: ejemplos, benchmarks y el propio compilador.
fn programas() -> Vec<PathBuf> {
    fn buscar(carpeta: &Path, salida: &mut Vec<PathBuf>) {
        for entrada in std::fs::read_dir(carpeta).unwrap() {
            let ruta = entrada.unwrap().path();
            if ruta.is_dir() {
                buscar(&ruta, salida);
            } else if ruta.extension().is_some_and(|e| e == "rau") {
                salida.push(ruta);
            }
        }
    }
    let mut todos = Vec::new();
    for carpeta in ["ejemplos", "bench", "compilador"] {
        buscar(&raiz().join(carpeta), &mut todos);
    }
    todos.sort();
    assert!(todos.len() > 30, "faltan programas: {}", todos.len());
    todos
}

/// Los ejemplos que llaman a DLL de Windows (`docs/NATIVO.md`): no corren en WebAssembly ni en ARM64, y la ventana no
/// acaba sola. Sus pruebas son `el_codigo_maquina_llama_a_bibliotecas_de_windows` y las que le siguen.
fn solo_windows_x64(ruta: &Path) -> bool {
    let ruta = ruta.to_string_lossy().replace('\\', "/");
    ruta.contains("ejemplos/nativo/") || ruta.ends_with("ejemplos/ventana_triangulo.rau") || ruta.ends_with("ejemplos/ventana_cubo.rau")
}

/// Escribe cada caso en un archivo temporal y devuelve sus rutas.
fn casos_en_archivos(nombre: &str, casos: &[&str]) -> (PathBuf, Vec<PathBuf>) {
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_{nombre}_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let rutas = casos
        .iter()
        .enumerate()
        .map(|(i, texto)| {
            let ruta = carpeta.join(format!("caso{i}.rau"));
            std::fs::write(&ruta, texto).unwrap();
            ruta
        })
        .collect();
    (carpeta, rutas)
}

fn volcar_error(d: &Diagnostico) -> String {
    format!("error {}..{} {:?} {:?} {:?}\n", d.span.start, d.span.end, d.mensaje.as_bytes(), d.etiqueta.as_bytes(), d.nota.as_deref().unwrap_or("").as_bytes())
}

/// `ParenIzq` → `paren_izq`: así se llaman en Rau las clases de token y de nodo.
fn con_guiones(nombre: &str) -> String {
    let mut s = String::new();
    for c in nombre.chars() {
        if c.is_uppercase() && !s.is_empty() {
            s.push('_');
        }
        s.extend(c.to_lowercase());
    }
    s
}

/// Falla enseñando la primera línea en la que lo de Rau y lo de Rust no coinciden.
fn comparar(que: &str, ruta: &Path, texto: &str, rau: &str, rust: &str) {
    if rau == rust {
        return;
    }
    let (mut a, mut r) = (rau.lines(), rust.lines());
    let mut linea = 1;
    loop {
        match (a.next(), r.next()) {
            (x, y) if x != y => {
                let principio: String = texto.chars().take(300).collect();
                panic!("{que} distintos en {} (línea {linea} del volcado):\n  Rau:  {}\n  Rust: {}\nprograma: {principio:?}", ruta.display(), x.unwrap_or("<nada>"), y.unwrap_or("<nada>"));
            }
            _ => linea += 1,
        }
    }
}

// ---------- Tokens ----------

fn volcar_tokens(toks: &[Token], sangria: &str, s: &mut String) {
    for t in toks {
        let debug = format!("{:?}", t.tok);
        let nombre = debug.split(['(', ' ']).next().unwrap();
        write!(s, "{sangria}{}..{} Tok.t_{}", t.span.start, t.span.end, con_guiones(nombre)).unwrap();
        match &t.tok {
            Tok::Entero(n) => writeln!(s, " {n}").unwrap(),
            Tok::Decimal(x) => writeln!(s, " {}", rau_runtime::formatear_decimal(*x)).unwrap(),
            Tok::Texto(x) | Tok::Ident(x) => writeln!(s, " {:?}", x.as_bytes()).unwrap(),
            Tok::Interpolado(partes) => {
                s.push('\n');
                for p in partes {
                    match p {
                        Parte::Lit(x) => writeln!(s, "{sangria}  literal {:?}", x.as_bytes()).unwrap(),
                        Parte::Expr(ts) => {
                            writeln!(s, "{sangria}  expresion").unwrap();
                            volcar_tokens(ts, &format!("{sangria}    "), s);
                        }
                    }
                }
            }
            _ => s.push('\n'),
        }
    }
}

fn tokens_en_rust(texto: &str) -> String {
    match rau_sintaxis::lexer::tokenizar(texto) {
        Ok(toks) => {
            let mut s = String::new();
            volcar_tokens(&toks, "", &mut s);
            s
        }
        Err(d) => volcar_error(&d),
    }
}

/// Casos que ponen a prueba cada rincón del analizador léxico, con y sin errores.
const CASOS_LEXICOS: &[&str] = &[
    "",
    "x",
    "\n\n",
    "si x:\n    y_1 = 1\n\n    # comentario\nz = 2\n",
    "año_número = 3\nñandú = \"¡olé!\" + 'ж€𝄞'\n",
    "f(1,\n  2)\nl = [\n    1,\n    2,\n]\nd = {\n  \"a\": 1}\n",
    "1e3 2.5E-2 4e+1 2e 1_000_000 1_0.5_0 0.5 10. 3.x 7e+ 9223372036854775807\n",
    "9223372036854775808\n",
    "1e999\n",
    "\"{{a}}\" '{{}}' \"a{ x + 1 }b\" \"{x}{y}\" \"{ f(\"z\\\"}{\") }!\" \"{ {1: 2}[1] }\"\n",
    "\"a\\n\\t\\r\\\\\\\"\\'\\0b\" 'c\\'d'\n",
    "\"{\"",
    "\"}\"",
    "\"{}\"",
    "\"{ }\"",
    "\"{\u{a0} x}\"",
    "\"{\u{a0}\u{2003}}\"",
    "\"{x\"",
    "\"abc\\\n\"",
    "\"abc",
    "'abc\n'",
    "\"a\\qb\"",
    "\"a\\ñb\"",
    "\"{ 'a\\\nb' }\"",
    "si x:\n        a = 1\n    b = 2\n",
    "si x:\n\ta = 1\n        b = 2\n  \t  c = 3\n",
    "a = 1\r\nsi a:\r\n    b = 2\r\n",
    "a = 1 # final\n   # solo comentario\n\n  \nb = 2",
    "a ¿ b\n",
    "a ! b\n",
    "a $ b\n",
    "a -> b == c != d <= e >= f += g -= h *= i /= j // k / l % m < n > o = p . q : r , s\n",
    "a = (1 +\n     2) * [3,\n  4][0]\nb = )]}\nc = 5\n",
    "importar const global func estructura enumeracion externa clase extiende cuando exportar segun caso devolver si sino mientras para en romper continuar pasar verdadero falso y o no paralelo\n",
    "x = \"{a}\n",
    "    x = 1\n",
    "si a:\n    si b:\n        c = 1\n",
    "\"{ \"{ 'x{1}' }\" }\"\n",
    "ⅷ = ⅷ2\n",
    "x²\n",
];

#[test]
fn el_analizador_lexico_en_rau_da_los_mismos_tokens() {
    let (carpeta, casos) = casos_en_archivos("lexico", CASOS_LEXICOS);
    let rutas: Vec<PathBuf> = programas().into_iter().chain(casos).collect();
    let ordenes: Vec<String> = rutas.iter().map(|r| format!("tokens {}", r.display())).collect();
    let respuestas = compilador_en_rau(&ordenes);
    for (ruta, respuesta) in rutas.iter().zip(&respuestas) {
        let texto = std::fs::read_to_string(ruta).unwrap();
        let esperado = tokens_en_rust(&texto);
        comparar("tokens", ruta, &texto, respuesta, &esperado);
    }
    std::fs::remove_dir_all(carpeta).unwrap();
}

// ---------- Árbol de sintaxis ----------
// El mismo volcado que escribe `compilador/volcar.rau`, a partir del árbol de `rau_sintaxis`.

fn tramo(s: &Span) -> String {
    format!("{}..{}", s.start, s.end)
}

fn v_nombre(nombre: &str, span: &Span) -> String {
    format!("\"{nombre}\"@{}", tramo(span))
}

fn v_tipo(t: Option<&TipoAnot>) -> String {
    t.map_or("-".into(), |t| format!("(tipo \"{}\" {})", t.nombre, tramo(&t.span)))
}

fn v_lista<T>(xs: &[T], f: impl Fn(&T) -> String) -> String {
    format!("[{}]", xs.iter().map(f).collect::<Vec<_>>().join(" "))
}

fn v_params(ps: &[Param]) -> String {
    v_lista(ps, |p| format!("(param \"{}\" {} {})", p.nombre, tramo(&p.span), v_tipo(Some(&p.tipo))))
}

fn v_op(op: Option<OpBin>) -> i64 {
    op.map_or(-1, |o| o as i64)
}

fn v_expr(e: &Expr) -> String {
    let cuerpo = match &e.kind {
        ExprK::Entero(n) => format!("entero {n}"),
        ExprK::Decimal(x) => format!("decimal {}", rau_runtime::formatear_decimal(*x)),
        ExprK::Texto(s) => format!("texto {:?}", s.as_bytes()),
        ExprK::Bool(b) => format!("bool {}", *b as i64),
        ExprK::Var(n) => format!("var \"{n}\""),
        ExprK::Llamada { nombre, nombre_span, args } => format!("llamada {} {}", v_nombre(nombre, nombre_span), v_lista(args, v_expr)),
        ExprK::Campo(o, nombre, span) => format!("campo {} {}", v_expr(o), v_nombre(nombre, span)),
        ExprK::Metodo { objeto, nombre, nombre_span, args } => format!("metodo {} {} {}", v_expr(objeto), v_nombre(nombre, nombre_span), v_lista(args, v_expr)),
        ExprK::Lista(xs) => format!("lista {}", v_lista(xs, v_expr)),
        ExprK::Dic(pares) => format!("dic [{}]", pares.iter().map(|(k, v)| format!("{} {}", v_expr(k), v_expr(v))).collect::<Vec<_>>().join(" ")),
        ExprK::Indice(a, b) => format!("indice {} {}", v_expr(a), v_expr(b)),
        ExprK::Binaria(op, a, b) => format!("binaria {} {} {}", *op as i64, v_expr(a), v_expr(b)),
        ExprK::Unaria(op, a) => format!("unaria {} {}", *op as i64, v_expr(a)),
    };
    format!("({cuerpo} {})", tramo(&e.span))
}

fn v_bloque(b: Option<&Vec<Sentencia>>) -> String {
    b.map_or("-".into(), |b| v_lista(b, v_sent))
}

fn v_sent(s: &Sentencia) -> String {
    let cuerpo = match &s.kind {
        SentenciaK::AsignarCampo { destino, op, valor } => format!("asignar_campo {} {} {}", v_op(*op), v_expr(destino), v_expr(valor)),
        SentenciaK::AsignarIndice { destino, op, valor } => format!("asignar_indice {} {} {}", v_op(*op), v_expr(destino), v_expr(valor)),
        SentenciaK::Asignar { nombre, nombre_span, tipo, op, valor } => {
            format!("asignar {} {} {} {}", v_nombre(nombre, nombre_span), v_tipo(tipo.as_ref()), v_op(*op), v_expr(valor))
        }
        SentenciaK::Expr(e) => format!("expr {}", v_expr(e)),
        SentenciaK::Si { ramas, sino } => {
            let ramas: Vec<String> = ramas.iter().map(|(c, b)| format!("{} {}", v_expr(c), v_bloque(Some(b)))).collect();
            format!("si [{}] {}", ramas.join(" "), v_bloque(sino.as_ref()))
        }
        SentenciaK::Segun { sujeto, casos, sino } => {
            let casos: Vec<String> = casos.iter().map(|c| format!("{} {}", v_lista(&c.patrones, v_expr), v_bloque(Some(&c.cuerpo)))).collect();
            format!("segun {} [{}] {}", v_expr(sujeto), casos.join(" "), v_bloque(sino.as_ref()))
        }
        SentenciaK::Mientras { cond, cuerpo } => format!("mientras {} {}", v_expr(cond), v_bloque(Some(cuerpo))),
        SentenciaK::Para { var, var_span, iter, cuerpo, paralelo } => {
            format!("para {} {} {} {}", v_nombre(var, var_span), v_expr(iter), v_bloque(Some(cuerpo)), *paralelo as i64)
        }
        SentenciaK::Devolver(e) => format!("devolver {}", e.as_ref().map_or("-".into(), v_expr)),
        SentenciaK::Romper => "romper".into(),
        SentenciaK::Continuar => "continuar".into(),
        SentenciaK::Pasar => "pasar".into(),
    };
    format!("({cuerpo} {})", tramo(&s.span))
}

fn v_func(f: &Funcion) -> String {
    format!("(func {} {} {} {})", v_nombre(&f.nombre, &f.nombre_span), v_params(&f.params), v_tipo(f.retorno.as_ref()), v_bloque(Some(&f.cuerpo)))
}

fn v_opcional(n: &Option<(String, Span)>) -> String {
    n.as_ref().map_or("-".into(), |(n, s)| v_nombre(n, s))
}

fn arbol_en_rust(texto: &str) -> String {
    let p = match rau_sintaxis::analizar(texto) {
        Ok(p) => p,
        Err(d) => return volcar_error(&d),
    };
    let mut s = String::new();
    for i in &p.importaciones {
        writeln!(s, "(importar \"{}\" \"{}\" {})", i.nombre, i.ruta, tramo(&i.span)).unwrap();
    }
    for (titulo, lista) in [("", &p.constantes), ("global ", &p.globales)] {
        for c in lista {
            writeln!(s, "{titulo}(const {} {} {})", v_nombre(&c.nombre, &c.nombre_span), v_tipo(c.tipo.as_ref()), v_expr(&c.valor)).unwrap();
        }
    }
    for e in &p.estructuras {
        writeln!(s, "(estructura {} {} {})", v_nombre(&e.nombre, &e.nombre_span), v_params(&e.campos), v_lista(&e.metodos, v_func)).unwrap();
    }
    for e in &p.enumeraciones {
        let variantes: Vec<String> = e.variantes.iter().zip(&e.datos).map(|((n, span), datos)| format!("{} {}", v_nombre(n, span), v_params(datos))).collect();
        writeln!(s, "(enumeracion {} [{}])", v_nombre(&e.nombre, &e.nombre_span), variantes.join(" ")).unwrap();
    }
    for f in &p.funciones {
        writeln!(s, "{}", v_func(f)).unwrap();
    }
    for e in &p.externas {
        let (que, resto) = match &e.kind {
            ExternaK::Tipo { base } => (0, v_opcional(base)),
            ExternaK::Func { params, retorno, biblioteca, cuerpo } => {
                (1, format!("{} {}{}{}", v_params(params), v_tipo(retorno.as_ref()), biblioteca.as_ref().map_or(String::new(), |b| format!(" \"{b}\"")), cuerpo.as_ref().map_or(String::new(), |c| format!(" {}", v_bloque(Some(c))))))
            }
            ExternaK::Propiedad(t) => (2, v_tipo(Some(t))),
            ExternaK::Evento(params) => (3, v_params(params)),
        };
        writeln!(s, "(externa {} {que} {resto})", v_nombre(&e.nombre, &e.nombre_span)).unwrap();
    }
    for c in &p.clases {
        let campos = v_lista(&c.campos, |k| format!("(campo_clase \"{}\" {} {} {} {})", k.nombre, tramo(&k.span), k.exportar as i64, v_tipo(k.tipo.as_ref()), v_expr(&k.valor)));
        let eventos = v_lista(&c.eventos, |e| format!("(cuando {} {} {})", v_nombre(&e.evento, &e.evento_span), v_lista(&e.params, v_expr), v_bloque(Some(&e.cuerpo))));
        writeln!(s, "(clase {} {} {campos} {eventos} {})", v_nombre(&c.nombre, &c.nombre_span), v_opcional(&c.base), v_lista(&c.metodos, v_func)).unwrap();
    }
    for x in &p.sentencias {
        writeln!(s, "{}", v_sent(x)).unwrap();
    }
    s
}

/// Programas pequeños que usan cada construcción del lenguaje, y uno por cada error que da el analizador.
const CASOS_SINTACTICOS: &[&str] = &[
    "importar a\nimportar util.mates.extra\nconst A = 1\nconst B: decimal = A * 2\nglobal g = [1, 2]\nglobal h: lista[lista[entero]] = []\n",
    "estructura P:\n    x: entero\n    y: decimal\n    o: lista[mod.Tipo]\n    d: diccionario[texto, lista[entero]]\n\n    func mover(este, dx: entero) -> P:\n        este.x += dx\n        devolver este\n    func nada(este):\n        pasar\n    func libre(a: entero, este: P):\n        pasar\n",
    "estructura Vacia:\n    pasar\n",
    "enumeracion Color:\n    rojo\n    verde\n\n    azul\nenumeracion Forma:\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal,)\n    vacia\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func Nodo.mover(este, vx: decimal, y: decimal)\nexterna func Nodo.y(este) -> decimal\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.o: lista[entero]\nexterna evento toca(otro: Nodo, y: entero)\nexterna evento empieza()\n",
    "clase Jugador extiende Personaje:\n    exportar velocidad: decimal = 220\n    vida = 3\n    nombre: texto = \"a{vida}\"\n\n    cuando empieza():\n        vida = 5\n    cuando se_pulsa(\"saltar\", fuerza):\n        este.saltar(fuerza)\n    func curar(n: entero) -> entero:\n        vida += n\n        devolver vida\n    pasar\nclase Vacia:\n    pasar\n",
    "x = 1\ny2: decimal = 2\nx += 1\nx -= 2\nx *= 3\nx /= 4\nl[0] = 1\nl[i + 1] *= 2\np.x = 3\np.q.r /= 2\nf(1)[2].z -= 1\n(l[0]) = 5\nf()\np.m(1, 2,).n()\n",
    "si a:\n    b = 1\nsino si c:\n    b = 2\nsino si d:\n    b = 3\nsino:\n    b = 4\nsi a:\n    pasar\nmientras a < 3:\n    a += 1\n    si a == 2:\n        continuar\n    romper\npara i en rango(3):\n    pasar\npara x en lista:\n    pasar\nparalelo para i en rango(n):\n    r[i] = i\nparalelo = 3\nparalelo += 1\n",
    "func f(a: entero, b: lista[texto]) -> entero:\n    devolver a\nfunc g():\n    devolver\nfunc h(x: mod.T,) -> diccionario[entero, mod.T]:\n    devolver {}\n",
    "segun x:\n    caso 1:\n        pasar\n\n    caso 2, 3, a + b:\n        y = 1\n    sino:\n        y = 2\nsegun f(x):\n    caso Color.rojo:\n        pasar\n    caso Forma.circulo(r):\n        pasar\n",
    "x = a o b y no c == d + e * -f // g % h - i / j\nx = no no a\nx = - - a\nx = (a o b) y c\nx = a < b y b <= c o c > d y d >= e o e != f\nx = ((a))\nx = -(a + b) * c\n",
    "x = [1, 2.5, \"a\", verdadero, falso, [], [[1]], {}, {1: 2}, {\"a\": [1], \"b\": {2: 3},},]\nx = a[0][1].b.c(1)[2].d\nx = f(g(h()), 1 + 2)\nx = a.y + a.o + a.b.y\nx = 1e3 + 1_000 + 0.5\n",
    "x = \"a{b}c\"\nx = \"{a + 1}{b.c[0]}\"\nx = '{f(\"{g('h')}\")} fin'\nx = \"{ {1: 2}[1] }\"\nimprimir(\"total: {a * (b + c)} y {\"dentro {d}\"}\")\n",
    "x = 1 # comentario\n# otro\n\ny2 = 2\n",
    "x = (1 +\n     2)\ny2 = f(1,\n       2)\n",
    "",
    "\n\n# solo comentarios\n",
    // --- errores ---
    "x = \n",
    "x = (1 + \n",
    "x = (1 + 2\ny2 = 3\n",
    "f(1 2)\n",
    "f(1 2.0)\n",
    "f(1 2.5)\n",
    "f(1 \"a\")\n",
    "si x\n    y2 = 1\n",
    "si x:\ny2 = 1\n",
    "si x: y2 = 1\n",
    "si x:\n    y2 = 1\nsino\n    z = 1\n",
    "func f(a):\n    pasar\n",
    "func (x: entero):\n    pasar\n",
    "func si():\n    pasar\n",
    "func f(x: entero) ->:\n    pasar\n",
    "func f(x: entero\n    pasar\n",
    "func f(x: entero)\n    pasar\n",
    "estructura P:\n    x\n",
    "estructura P:\n    si: entero\n",
    "estructura P:\n    1\n",
    "estructura P\n",
    "estructura P:\nx: entero\n",
    "estructura P:\n    func m(este, a):\n        pasar\n",
    "enumeracion E:\n",
    "enumeracion E:\n    a()\n",
    "enumeracion E:\n    a(x)\n",
    "enumeracion E:\nx = 1\n",
    "enumeracion E:\n    a b\n",
    "enumeracion:\n    a\n",
    "segun x:\n    caso 1:\n        pasar\n    sino:\n        pasar\n    caso 2:\n        pasar\n",
    "segun x:\n    y2 = 1\n",
    "segun x:\n    sino:\n        pasar\n",
    "segun x:\ny2\n",
    "segun x\n",
    "const A\n",
    "global b: entero\n",
    "const = 3\n",
    "const A = \n",
    "externa cosa X\n",
    "externa propiedad x: decimal\n",
    "externa propiedad N.x\n",
    "externa func f(a)\n",
    "externa tipo A extiende\n",
    "externa func N.m(este, a)\n",
    "externa evento e\n",
    "externa\n",
    // Funciones de bibliotecas (`docs/NATIVO.md`).
    "externa \"user32.dll\" func MessageBoxW(v: entero, t: entero, c: entero, b: entero) -> entero\nexterna \"\" func f()\n",
    "externa \"a.dll\" tipo X\n",
    "externa \"a.dll\" func N.m(este)\n",
    "clase C:\n    x\n",
    "clase C:\n    si = 1\n",
    "clase C:\n    1\n",
    "clase C\n",
    "clase C:\nx = 1\n",
    "clase C extiende:\n    pasar\n",
    "clase C:\n    cuando ():\n        pasar\n",
    "clase C:\n    cuando e(1, 2\n        pasar\n",
    "clase C:\n    func m(a):\n        pasar\n",
    "cuando x():\n    pasar\n",
    "exportar x = 1\n",
    "si x:\n    func f():\n        pasar\n",
    "si x:\n    importar a\n",
    "si x:\n    const A = 1\n",
    "si x:\n    global A = 1\n",
    "    x = 1\n",
    "x = 1\n    y2 = 2\n",
    "x: entero += 1\n",
    "x: = 1\n",
    "x: lista[ = 1\n",
    "x: lista[entero = 1\n",
    "x: diccionario[texto = 1\n",
    "x: diccionario[texto, = 1\n",
    "x: a. = 1\n",
    "x: 3 = 1\n",
    "x: entero\n",
    "1 = 2\n",
    "f() = 2\n",
    "a + b = 2\n",
    "a += \n",
    "a < b < c\n",
    "x = \"{a b}\"\n",
    "x = \"{1 +}\"\n",
    "x = \"{si}\"\n",
    "x = \"{a} {b c}\"\n",
    "x = [1, 2\n",
    "x = {1: 2, 3}\n",
    "x = {1 2}\n",
    "x = {1: 2\n",
    "x = a[1\n",
    "x = a.\n",
    "x = a.1\n",
    "x = a.m(1\n",
    "x = f(1,\n",
    "x = y2 z\n",
    "x = en\n",
    "y = 3\n",
    "o.x = 3\n",
    "x = no\n",
    "x = -\n",
    "x = 1 +\n",
    "x = 1 *\n",
    "x = a y\n",
    "x = a o\n",
    "x = a ==\n",
    "para en rango(3):\n    pasar\n",
    "para i rango(3):\n    pasar\n",
    "para i en:\n    pasar\n",
    "paralelo para:\n    pasar\n",
    "mientras:\n    pasar\n",
    "devolver 1 2\n",
    "romper 1\n",
    "importar\n",
    "importar a.\n",
    "importar a b\n",
    "x = 1\n  y2 = 2\n z = 3\n",
    "x = \"abc\n",
    "x = 9223372036854775808\n",
    "x = \"{f(\"{1 +}\")}\"\n",
    "x = \"{\"{a b}\"}\"\n",
    "externa tipo Nodo\nexterna func Nodo.mover(este, vx: decimal)\nexterna func Nodo.mover(este, vx: decimal):\n    imprimir(vx)\nexterna func f(x: entero) -> entero:\n    devolver x + 1\n",
    "externa \"a.dll\" func f():\n    pasar\n",
];

#[test]
fn el_analizador_sintactico_en_rau_da_el_mismo_arbol() {
    let (carpeta, casos) = casos_en_archivos("sintaxis", CASOS_SINTACTICOS);
    let rutas: Vec<PathBuf> = programas().into_iter().chain(casos).collect();
    let ordenes: Vec<String> = rutas.iter().map(|r| format!("arbol {}", r.display())).collect();
    let respuestas = compilador_en_rau(&ordenes);
    let mut errores = 0;
    for (ruta, respuesta) in rutas.iter().zip(&respuestas) {
        let texto = std::fs::read_to_string(ruta).unwrap();
        let esperado = arbol_en_rust(&texto);
        errores += esperado.starts_with("error ") as usize;
        comparar("árboles", ruta, &texto, respuesta, &esperado);
    }
    // Los casos de error lo son de verdad (y los programas del repositorio, salvo el ejemplo de errores, no).
    assert!(errores > 100, "solo {errores} casos dieron error");
    std::fs::remove_dir_all(carpeta).unwrap();
}

// ---------- HIR ----------

fn h_pos(p: &Pos) -> String {
    format!("{}..{}", p.ini, p.fin)
}

fn h_expr(e: &HExpr) -> String {
    match e {
        HExpr::Entero(n) => format!("(entero {n})"),
        HExpr::Decimal(x) => format!("(decimal {})", rau_runtime::formatear_decimal(*x)),
        HExpr::Texto(t) => format!("(texto {:?})", t.as_bytes()),
        HExpr::Bool(b) => format!("(bool {})", *b as i64),
        HExpr::Local(r) => format!("(local {r})"),
        HExpr::Llamar(f, xs) => format!("(llamar {f} {})", v_lista(xs, h_expr)),
        HExpr::Imprimir(xs) => format!("(imprimir {})", v_lista(xs, h_expr)),
        HExpr::ATexto(x) => format!("(a_texto {})", h_expr(x)),
        HExpr::Mat(m, xs, p) => format!("(mat {} {} {})", *m as i64, v_lista(xs, h_expr), h_pos(p)),
        HExpr::Lib(l, xs, t, p) => format!("(lib {} {} {t} {})", *l as i64, v_lista(xs, h_expr), h_pos(p)),
        HExpr::Leer(x, p) => format!("(leer {} {})", h_expr(x), h_pos(p)),
        HExpr::AEntero(x, t, p) => format!("(a_entero {} {t} {})", h_expr(x), h_pos(p)),
        HExpr::ADecimal(x, t, p) => format!("(a_decimal {} {t} {})", h_expr(x), h_pos(p)),
        HExpr::Binaria(Op::CmpProfundo(c, t), a, b, p) => format!("(cmp_profundo {} {t} {} {} {})", *c as i64, h_expr(a), h_expr(b), h_pos(p)),
        HExpr::Binaria(Op::ConcatLista(t), a, b, p) => format!("(concat_lista {t} {} {} {})", h_expr(a), h_expr(b), h_pos(p)),
        HExpr::Binaria(op, a, b, p) => {
            // El grupo de la operación y cuál es dentro de él: los `G_…`, `A_…` y `C_…` de `compilador/hir.rau`.
            let (grupo, cual) = match op {
                Op::AritEntero(a) => (0, *a as i64),
                Op::AritDecimal(a) => (1, *a as i64),
                Op::CmpEntero(c) => (2, *c as i64),
                Op::CmpDecimal(c) => (3, *c as i64),
                Op::CmpTexto(c) => (4, *c as i64),
                Op::CmpBooleano(c) => (5, *c as i64),
                Op::Concatenar => (7, 0),
                Op::CmpProfundo(..) | Op::ConcatLista(_) => unreachable!("tratadas arriba"),
            };
            format!("(binaria {grupo} {cual} {} {} {})", h_expr(a), h_expr(b), h_pos(p))
        }
        HExpr::NegEntero(x, p) => format!("(neg_entero {} {})", h_expr(x), h_pos(p)),
        HExpr::NegDecimal(x) => format!("(neg_decimal {})", h_expr(x)),
        HExpr::No(x) => format!("(no {})", h_expr(x)),
        HExpr::Y(a, b) => format!("(y {} {})", h_expr(a), h_expr(b)),
        HExpr::O(a, b) => format!("(o {} {})", h_expr(a), h_expr(b)),
        HExpr::Lista(xs, t) => format!("(lista {} {t})", v_lista(xs, h_expr)),
        HExpr::Indice(l, i, t, p) => format!("(indice {} {} {t} {})", h_expr(l), h_expr(i), h_pos(p)),
        HExpr::Largo(l) => format!("(largo {})", h_expr(l)),
        HExpr::Agregar(l, v) => format!("(agregar {} {})", h_expr(l), h_expr(v)),
        HExpr::Extender(a, b) => format!("(extender {} {})", h_expr(a), h_expr(b)),
        HExpr::Externa(i, xs, t, p) => format!("(externa {i} {} {t} {})", v_lista(xs, h_expr), h_pos(p)),
        HExpr::Global(i, t) => format!("(global {i} {t})"),
        HExpr::Nueva(i, xs, t) => format!("(nueva {i} {} {t})", v_lista(xs, h_expr)),
        HExpr::Campo(o, i, t, p) => format!("(campo {} {i} {t} {})", h_expr(o), h_pos(p)),
        HExpr::EnumATexto(x, i) => format!("(enum_a_texto {} {i})", h_expr(x)),
        HExpr::Dic(pares, t) => format!("(dic [{}] {t})", pares.iter().map(|(k, v)| format!("{} {}", h_expr(k), h_expr(v))).collect::<Vec<_>>().join(" ")),
        _ => "(?)".into(),
    }
}

fn h_sent(s: &HSent) -> String {
    match s {
        HSent::Asignar(r, e) => format!("(asignar {r} {})", h_expr(e)),
        HSent::Expr(e) => format!("(expr {})", h_expr(e)),
        HSent::Si(c, a, b) => format!("(si {} {} {})", h_expr(c), v_lista(a, h_sent), v_lista(b, h_sent)),
        HSent::Mientras(c, b) => format!("(mientras {} {})", h_expr(c), v_lista(b, h_sent)),
        HSent::ParaRango { var, desde, hasta, cuerpo } => format!("(para_rango {var} {} {} {})", h_expr(desde), h_expr(hasta), v_lista(cuerpo, h_sent)),
        HSent::Bloque(b) => format!("(bloque {})", v_lista(b, h_sent)),
        HSent::Devolver(None) => "(devolver -)".into(),
        HSent::Devolver(Some(e)) => format!("(devolver {})", h_expr(e)),
        HSent::ParaLista { var, oculta, cuerpo } => format!("(para_lista {var} {oculta} {})", v_lista(cuerpo, h_sent)),
        HSent::AsignarIndice { lista, indice, valor, pos } => format!("(asignar_indice {} {} {} {})", h_expr(lista), h_expr(indice), h_expr(valor), h_pos(pos)),
        HSent::AsignarCampo { objeto, indice, tipo, valor, pos } => format!("(asignar_campo {} {} {indice} {tipo} {})", h_expr(objeto), h_expr(valor), h_pos(pos)),
        HSent::AsignarGlobal(i, t, e, inicial) => format!("(asignar_global {i} {t} {} {})", h_expr(e), *inicial as i64),
        HSent::SoltarGlobal(i, t) => format!("(soltar_global {i} {t})"),
        HSent::Paralelo { var, desde, hasta, cuerpo, escritas, leidas } => {
            format!("(paralelo {var} {} {} {} {escritas:?} {leidas:?})", h_expr(desde), h_expr(hasta), v_lista(cuerpo, h_sent))
        }
        HSent::Romper => "(romper)".into(),
        HSent::Continuar => "(continuar)".into(),
        _ => "(?)".into(),
    }
}

/// La HIR sin optimizar del programa de `ruta` (con los módulos que importa, que se buscan junto a él), o todos
/// los errores del comprobador: lo mismo que vuelca `volcar_comprobado` en Rau.
fn hir_en_rust(ruta: &Path) -> String {
    hir_de(ruta, false)
}

/// Como `hir_en_rust`, pero con la HIR optimizada si se pide (lo que vuelca la orden `hiro`).
fn hir_de(ruta: &Path, optimizada: bool) -> String {
    let carpeta = ruta.parent().unwrap();
    let leer = |k: &str| std::fs::read_to_string(carpeta.join(k)).ok().map(|t| (k.to_string(), t));
    let clave = ruta.file_name().unwrap().to_str().unwrap();
    let p = match rau_sintaxis::modulos::cargar(clave, clave, std::fs::read_to_string(ruta).unwrap(), &leer).1 {
        Ok(p) => p,
        Err(d) => return volcar_error(&d),
    };
    let hir = match if optimizada { rau_semantica::comprobar(&p) } else { rau_semantica::comprobar_sin_optimizar(&p) } {
        Ok(hir) => hir,
        Err(errores) => return errores.iter().map(volcar_error).collect(),
    };
    let mut s = String::new();
    for e in &hir.estructuras {
        let campos: Vec<String> = e.campos.iter().map(|(n, t)| format!("{n}:{t}")).collect();
        let variantes: Vec<String> = e.variantes.iter().map(|(v, usados)| format!("{v}:{usados:?}")).collect();
        writeln!(s, "estructura \"{}\" [{}] [{}]", e.nombre, campos.join(" "), variantes.join(" ")).unwrap();
    }
    for e in &hir.enumeraciones {
        writeln!(s, "enumeracion \"{}\" [{}]", e.nombre, e.variantes.join(" ")).unwrap();
    }
    let globales: Vec<String> = hir.globales.iter().map(|t| t.to_string()).collect();
    writeln!(s, "globales [{}]", globales.join(" ")).unwrap();
    for x in &hir.externas {
        let params: Vec<String> = x.params.iter().map(|t| t.to_string()).collect();
        let biblioteca = x.biblioteca.as_ref().map_or(String::new(), |b| format!(" \"{b}\""));
        let frontera = if x.frontera.iter().all(|f| f.is_empty()) { String::new() } else { format!(" [{}]", x.frontera.iter().map(|f| if f.is_empty() { "-" } else { f }).collect::<Vec<_>>().join(" ")) };
        let implementada = x.implementada.map_or(String::new(), |f| format!(" = {f}"));
        writeln!(s, "externa \"{}\" [{}] {}{biblioteca}{frontera}{implementada}", x.nombre, params.join(" "), x.retorno).unwrap();
    }
    for c in &hir.clases {
        let campos: Vec<String> = c.campos.iter().map(|k| format!("{}:{}:{}:{}:{}", k.nombre, k.tipo, k.exportar as i64, k.leer, k.poner.map_or(-1, i64::from))).collect();
        let eventos: Vec<String> = c.eventos.iter().map(|e| format!("{}:{}:{}", e.evento, e.filtro.as_ref().map_or("-".to_string(), |f| format!("{:?}", f.as_bytes())), e.funcion)).collect();
        let llamables: Vec<String> = c.funciones.iter().map(|f| format!("{}:{}", f.nombre, f.funcion)).collect();
        writeln!(s, "clase \"{}\" \"{}\" {} {} [{}] [{}] [{}]", c.nombre, c.base, c.estructura, c.crear, campos.join(" "), eventos.join(" "), llamables.join(" ")).unwrap();
    }
    for f in &hir.funciones {
        let locales: Vec<String> = f.tipos_locales.iter().map(|t| t.to_string()).collect();
        writeln!(s, "func \"{}\" {} {} [{}] {}", f.nombre, h_pos(&f.pos), f.n_params, locales.join(" "), f.retorno).unwrap();
        for x in &f.cuerpo {
            writeln!(s, "  {}", h_sent(x)).unwrap();
        }
    }
    writeln!(s, "principal {}", hir.principal).unwrap();
    s
}

/// Programas correctos que solo usan lo que `compilador/comprobar.rau` ya comprueba: cada construcción y cada
/// conversión automática.
const CASOS_SEMANTICOS: &[&str] = &[
    "x = 1\nz = x + 2.5\nimprimir(x, z)\n",
    "a = 7\nb = 2\nimprimir(a + b, a - b, a * b, a / b, a // b, a % b)\nimprimir(a == b, a != b, a < b, a <= b, a > b, a >= b)\n",
    "a = 7.5\nb = 2\nimprimir(a + b, b - a, a * b, b / a, a // b, b % a)\nimprimir(a == b, b != a, a < b, b <= a, a > b, b >= a)\n",
    "a = \"x\"\nb = \"y\"\nimprimir(a + b, a == b, a != b, a < b, a <= b, a > b, a >= b)\n",
    "a = verdadero\nb = falso\nimprimir(a == b, a != b, a y b, a o b, no a, no (a y no b))\n",
    "x = -3\nw = -2.5\nz = - -x\nimprimir(x, w, z, -(x + 1))\n",
    "func doble(x: entero) -> entero:\n    devolver x * 2\n\nfunc media(a: decimal, b: decimal) -> decimal:\n    devolver (a + b) / 2\n\nimprimir(doble(4), media(1, 2), media(doble(1), 0.5))\n",
    "func par(n: entero) -> booleano:\n    si n == 0:\n        devolver verdadero\n    devolver impar(n - 1)\n\nfunc impar(n: entero) -> booleano:\n    si n == 0:\n        devolver falso\n    devolver par(n - 1)\n\nimprimir(par(10))\n",
    "func fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    sino:\n        devolver fib(n - 1) + fib(n - 2)\n\nimprimir(fib(20))\n",
    "func saludar(nombre: texto):\n    imprimir(\"hola {nombre}\")\n    devolver\n\nsaludar(\"Rau\")\n",
    "func uno() -> decimal:\n    devolver 1\n\nfunc signo(x: decimal) -> entero:\n    si x > 0:\n        devolver 1\n    sino si x < 0:\n        devolver -1\n    sino:\n        devolver 0\n\nimprimir(uno(), signo(-2))\n",
    "const N = 3\nconst MITAD: decimal = N\nconst DOBLE = N * 2 + 1\nconst NOMBRE = \"n{N}\"\nconst SI = no falso\nconst NEG = -N\nimprimir(N, MITAD, DOBLE, NOMBRE, SI, NEG)\n",
    "const RADIO = 2\nimprimir(PI * RADIO * RADIO, E)\n",
    "x = 5\nsi x > 3:\n    imprimir(\"a\")\nsino si x > 2:\n    imprimir(\"b\")\nsino si x > 1:\n    imprimir(\"c\")\nsino:\n    imprimir(\"d\")\nsi x == 5:\n    pasar\n",
    "i = 0\nmientras verdadero:\n    i += 1\n    si i % 2 == 0:\n        continuar\n    si i > 9:\n        romper\n    imprimir(i)\n",
    "t = 0\npara i en rango(10):\n    para j en rango(i, 10):\n        t += i * j\nimprimir(t)\n",
    "i = 100\npara i en rango(3):\n    pasar\nimprimir(i)\n",
    "x: decimal = 1\nx = 2\nx += 1\nx -= 0.5\nx *= 2\nx /= 4\nimprimir(x)\n",
    "s = \"a\"\ns += \"b\"\nn = 7\nn -= 2\nn *= 2\nimprimir(s, n)\n",
    "si verdadero:\n    dentro = 1\nimprimir(dentro)\n",
    "func f(n: entero) -> entero:\n    n = n + 1\n    total = 0\n    mientras n > 0:\n        total += n\n        n -= 1\n    devolver total\n\nimprimir(f(3))\n",
    "imprimir(texto(1) + texto(2.5) + texto(verdadero) + texto(\"a\"))\nimprimir(entero(\"12\") + entero(2.9) + entero(3), decimal(\"1.5\") + decimal(2) + decimal(0.5))\n",
    "imprimir(largo(\"hola\"), largo(\"ñ\" + \"u\"))\n",
    "nombre = leer(\"¿nombre? \")\notro = leer()\nimprimir(nombre + otro)\n",
    "b = leer_entrada(4)\nimprimir(b, largo(leer_entrada(0)))\n",
    "imprimir_error(\"fallo {1 + 1}\")\nt = \"x\"\nimprimir_error(t)\n",
    "func cos(x: decimal) -> decimal:\n    devolver x\n",
    "func largo(x: entero) -> entero:\n    devolver x\n",
    "func largo(x: lista[entero]) -> entero:\n    devolver 42\n\nfunc abs(n: entero) -> entero:\n    devolver n * 2\n\nimprimir(largo([1, 2, 3]), abs(-4), maximo(1, 2))\n",
    "imprimir(abs(-3), abs(-2.5), raiz(16), raiz(2.0), potencia(2, 10), potencia(2.0, 3), potencia(2, 0.5))\n",
    "imprimir(minimo(1, 2), maximo(1, 2), minimo(1.5, 2), maximo(1, 2.5), piso(2.7), techo(2.1), redondear(2.5), piso(3), techo(3), redondear(3))\n",
    "x = 2\nimprimir(sen(1), cos(x), tan(3.5), asen(0.5), acos(1), atan(x), atan2(1, -2), atan2(x, 0.5), sen(PI / 6) + cos(0.5))\n",
    "x = 2\nimprimir(\"{x} al cuadrado es {x * x}, y {x > 1}\")\n",
    "PI = 3\nimprimir(PI)\n",
    "texto = 1\nimprimir(texto)\n",
    "imprimir()\nimprimir(1 + 2 * 3 - 4 / 2, (1 + 2) * 3, 1 < 2 y 2 < 3 o falso)\n",
    // Listas.
    "xs = [1, 2, 3]\nimprimir(xs, largo(xs), xs[0], xs[-1], texto(xs), \"{[1, 2]}\")\n",
    "xs: lista[decimal] = [1, 2]\nxs[0] = 3\nxs[1] += 1\nagregar(xs, 4)\nimprimir(xs)\n",
    "m = [1, 2.5]\nt = [\"a\", \"b\"]\nb = [verdadero]\nimprimir(m, t, b)\n",
    "v: lista[entero] = []\nagregar(v, 1)\nv += [2, 3]\nw = v + []\nimprimir(v == w, v != [], [] == v, [] + v)\n",
    "g = [[1, 2], []]\ng[0][1] += 5\ng[1] += [7]\nagregar(g, [])\nimprimir(g, g[0][1])\n",
    "xs = [1, 2]\ni = 0\nxs[i] += 1\nxs[0] -= 1\nxs[i + 1] *= 2\nds = [1.5]\nds[0] /= 2\nds[largo(ds) - 1] += 1\n",
    "para x en [\"a\", \"b\"]:\n    imprimir(x)\nx = \"c\"\npara x en dividir(\"a,b\", \",\"):\n    imprimir(x)\n",
    "para fila en [[1, 2], [3]]:\n    para x en fila:\n        si x == 2:\n            continuar\n        imprimir(x)\n",
    "func suma(xs: lista[entero]) -> entero:\n    t = 0\n    para x en xs:\n        t += x\n    devolver t\n\nfunc vacia() -> lista[lista[decimal]]:\n    devolver []\n\nimprimir(suma([1, 2]), suma([]), vacia())\n",
    "func primera(m: lista[lista[entero]]) -> lista[entero]:\n    devolver m[0]\n\nimprimir(primera([[1]]), primera([[]]), primera([]))\n",
    "xs = [3, 1, 2]\nordenar(xs)\ninvertir(xs)\nu = sacar(xs)\nimprimir(xs, u, contiene(xs, 3), contiene(\"hola\", \"ol\"), contiene([1.5], 2), contiene([\"a\"], \"a\"))\n",
    "xs = [1]\nsi xs == [1] y xs != [2]:\n    imprimir([[1]] == [[1]], [1] + [2], [\"a\"] + [\"b\"], [1.5] == [1.5])\n",
    // La biblioteca.
    "s = mayusculas(\"a\") + minusculas(\"B\") + recortar(\" c \") + reemplazar(\"abc\", \"b\", \"x\") + unir([\"a\", \"b\"], \"-\")\nimprimir(s, dividir(s, \"-\"), bytes(\"añ\"), texto_de_bytes([104, 105], 0, 2), es_letra(97), es_alfanumerico(48))\n",
    "semilla(1)\nx = aleatorio() + ahora()\nn = aleatorio_entre(1, 6)\nesperar(0)\nimprimir(existe_archivo(\"x\"), entorno(\"HOME\"), crear_fecha(2026, 1, 2, 3, 4, 5), formatear_fecha(0, \"%Y\"), formatear_fecha_en(0, \"%Y\", 60))\n",
    "a = argumentos_del_programa()\nimprimir(largo(a), a)\npara x en argumentos_del_programa():\n    imprimir(x)\n",
    "func f(n: entero) -> entero:\n    si n > 2:\n        salir(n)\n    devolver n\n\nimprimir(f(1))\nsalir(f(3))\n",
    "c = ejecutar_programa(\"x\", [\"a\", \"b\"])\nimprimir(c + ejecutar_programa(\"y\", argumentos_del_programa()))\n",
    "crear_carpeta(\"a/b\")\nborrar_archivo(\"a/b/c\")\n",
    "escribir_archivo(\"a\", \"b\")\nagregar_archivo(\"a\", \"c\")\nimprimir(leer_archivo(\"a\"), tamano_archivo(\"a\"), modificado_archivo(\"a\"), unir([], \",\"))\nescribir_bytes(\"a\", [])\nimprimir(leer_bytes(\"a\"))\n",
    // Enumeraciones y `segun`.
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Color.verde\nimprimir(c, texto(c), \"{c}\", entero(c), c == Color.rojo, c != Color.azul)\ncs = [Color.rojo, c]\nimprimir(cs, contiene(cs, Color.azul))\nconst FAVORITO = Color.azul\nimprimir(FAVORITO)\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Color.verde\nsegun c:\n    caso Color.rojo:\n        imprimir(\"r\")\n    caso Color.verde, Color.azul:\n        imprimir(\"va\")\nsegun c:\n    caso Color.rojo:\n        imprimir(\"r\")\n    sino:\n        imprimir(\"otro\")\n",
    "x = 3\nsegun x:\n    caso 1, 2:\n        imprimir(\"poco\")\n    caso 3:\n        imprimir(\"tres\")\n    sino:\n        imprimir(\"mucho\")\ns = \"a\"\nsegun s + \"b\":\n    caso \"ab\":\n        imprimir(1)\nsegun 2.5:\n    caso 2:\n        pasar\n",
    "enumeracion Dir:\n    norte\n    sur\n\nfunc dx(d: Dir) -> entero:\n    segun d:\n        caso Dir.norte:\n            devolver 1\n        caso Dir.sur:\n            devolver -1\n\nfunc dy(d: Dir) -> entero:\n    segun d:\n        caso Dir.norte:\n            devolver 1\n        sino:\n            devolver 0\n\nimprimir(dx(Dir.sur), dy(Dir.norte))\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nfunc area(f: Forma) -> decimal:\n    segun f:\n        caso Forma.punto:\n            devolver 0\n        caso Forma.circulo(r):\n            devolver PI * r * r\n        caso Forma.rect(a, _):\n            devolver a\n\nfs = [Forma.punto, Forma.circulo(1), Forma.rect(2, 3.5)]\npara f en fs:\n    imprimir(f, area(f))\nimprimir(fs[0] == Forma.punto, fs[1] != fs[2])\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.circulo(2)\nr = 1.5\nsegun f:\n    caso Forma.punto, Forma.rect:\n        imprimir(\"no\")\n    caso Forma.circulo(r):\n        imprimir(r)\nsegun f:\n    caso Forma.circulo:\n        imprimir(\"sí\")\n    sino:\n        pasar\n",
    "enumeracion Arbol:\n    hoja(valor: entero)\n    rama(hijos: lista[Arbol], nombre: texto, marca: Marca)\n\nenumeracion Marca:\n    si_\n    no_\n\nestructura Caja:\n    dentro: Arbol\n    n: entero\n\na = Arbol.rama([Arbol.hoja(1)], \"raíz\", Marca.si_)\nb = Arbol.hoja(2)\nimprimir(a, b)\n",
    // Estructuras.
    "estructura Punto:\n    x: decimal\n    y: decimal\n\n    func norma2(este) -> decimal:\n        devolver este.x * este.x + este.y * este.y\n\n    func mover(este, dx: decimal, dy: decimal):\n        este.x += dx\n        este.y = este.y + dy\n\np = Punto(1, 2.5)\np.mover(1, 1)\np.x = 3\np.y -= 1\nimprimir(p, p.x, p.norma2(), p == Punto(3, 2.5), p != p)\nps = [p, Punto(0, 0)]\nps[1].x += 1\nimprimir(ps[0].norma2(), largo(ps))\n",
    "estructura Cuadrado:\n    lado: entero\n    area: entero\n    nombres: lista[texto]\n    centro: Punto\n    color: Color\n    notas: diccionario[texto, decimal]\n    ok: booleano\n    peso: decimal\n    titulo: texto\n\n    func crear(este, lado: entero, peso: decimal):\n        este.lado = lado\n        este.area = lado * lado\n        este.peso = peso\n\nestructura Punto:\n    x: entero\n\nenumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Cuadrado(4, 2)\nc.nombres += [\"a\"]\nc.centro = Punto(1)\nimprimir(c.area, c)\n",
    "estructura Nodo:\n    valor: entero\n    hijos: lista[Nodo]\n\n    func suma(este) -> entero:\n        t = este.valor\n        para h en este.hijos:\n            t += h.suma()\n        devolver t\n\nn = Nodo(1, [Nodo(2, []), Nodo(3, [])])\nagregar(n.hijos, Nodo(4, []))\nn.hijos[0].valor += 10\nn.hijos[0].hijos += [Nodo(5, [])]\nimprimir(n.suma(), n == n)\n",
    "estructura Linea:\n    inicio: Punto\n    fin: Punto\n\nestructura Punto:\n    x: entero\n\nfunc mas(p: Punto) -> Punto:\n    devolver Punto(p.x + 1)\n\nl = Linea(Punto(0), Punto(1))\nl.fin.x = 10\nmas(l.inicio).x += 1\nl.fin = mas(l.fin)\nimprimir(l, mas(l.fin).x)\n",
    // Diccionarios.
    "d = {\"a\": 1, \"b\": 2}\nd[\"c\"] = 3\nd[\"a\"] += 1\nimprimir(d, d[\"a\"], largo(d), claves(d), valores(d), tiene(d, \"z\"))\nquitar(d, \"b\")\npara k en d:\n    imprimir(k, d[k])\n",
    "e: diccionario[entero, decimal] = {}\ne[1] = 2\ne[2] += 1\nf = {1: 2, 2: 3.5}\ng = {\"x\": [1], \"y\": [2]}\ng[\"x\"] += [2]\nh = {1: {\"a\": verdadero}}\nimprimir(e, f, g, h[1][\"a\"])\n",
    "func contar(palabras: lista[texto]) -> diccionario[texto, entero]:\n    veces: diccionario[texto, entero] = {}\n    para p en palabras:\n        si tiene(veces, p):\n            veces[p] += 1\n        sino:\n            veces[p] = 1\n    devolver veces\n\nfunc vacio() -> diccionario[entero, lista[texto]]:\n    devolver {}\n\nimprimir(contar([\"a\", \"a\"]), vacio(), contar([]))\n",
    // Variables globales.
    "global visitas = 0\nglobal ultimo = \"nadie\"\nglobal registro: lista[texto] = []\nglobal media: decimal = 1\nglobal tabla: diccionario[texto, entero] = {}\n\nfunc saludar(nombre: texto):\n    visitas += 1\n    ultimo = nombre\n    agregar(registro, \"Hola, {nombre}\")\n    tabla[nombre] = visitas\n\nsaludar(\"Ana\")\nvisitas = visitas + 1\nimprimir(visitas, ultimo, registro, media, tabla)\n",
    "segun [1]:\n    caso [1]:\n        pasar\n    caso []:\n        pasar\n",
    "d: diccionario[texto, lista[entero]] = {}\nd[\"a\"] = []\nxs = [[1]]\nxs[0] = []\nm = {1: {\"a\": 2}}\nm[2] = {}\n",
    // Decimales en los extremos (el generador de WebAssembly escribe sus 64 bits) y enteros que ocupan varios bytes.
    "imprimir(5e-324, 1e-310, 2.2250738585072014e-308, 0.1, 123456789.125, 1e22, 1e308, 1.7976931348623157e308, 0.0)\n",
    "imprimir(63, 64, -64, -65, 127, 128, 8191, 8192, -8193, 9223372036854775807, -9223372036854775807, 4294967296)\n",
    "x = 7\nimprimir(x // 2, x % 2, x // -1, x % x, -x // 3, 7.5 // 2, 7.5 % 2, x * x, x - 1, potencia(x, 2), minimo(x, 2), maximo(1.5, x), abs(-x), redondear(2.5))\n",
    // Para el optimizador: constantes que se pliegan (y las que no, porque fallarían), código muerto, llamadas a
    // funciones pequeñas y objetos que no salen de su función.
    "imprimir(2 * 3 + 1, 7 // 2, -7 // 2, 7 % -2, 7 // -2, -7 % 2, 1 / 0.5, 2.0 * 3, 1.5 - 2, 1 < 2, 2 <= 1, 1.5 >= 1.5, 2.5 != 2.5, verdadero == falso, falso != falso)\nimprimir(\"a\" + \"b\" + \"c\", -(3), -(2.5), -0.0, no falso, verdadero y falso, falso o verdadero, texto(5) + texto(verdadero) + texto(\"x\"), decimal(3), \"n{1 + 1}\")\nx = 1\nimprimir(verdadero y x > 0, falso o x > 0, falso y x > 0, verdadero o x > 0, x > 0 y verdadero, \"a\" < \"b\", texto(2.5), entero(2.5))\n",
    "a = 9223372036854775807 + 1\nb = 1 // 0\nc = 1 % 0\nd = 1.0 / 0.0\ne = -9223372036854775807 - 1\nf = (-9223372036854775807 - 1) // -1\ng = (-9223372036854775807 - 1) % -1\nh = -9223372036854775807 - 2\ni = 9223372036854775807 - -1\nj = -(-9223372036854775807 - 1)\nk = 1.0 // 0.0\nl = 9223372036854775806 + 1\nm = -9223372036854775807 + -1\nn = 0 - (-9223372036854775807 - 1)\n",
    "a = 4611686018427387904 * 2\nb = 4611686018427387903 * 2\nc = -4611686018427387904 * 2\nd = -4611686018427387905 * 2\ne = (-9223372036854775807 - 1) * -1\nf = -1 * (-9223372036854775807 - 1)\ng = 9223372036854775807 * -1\nh = -3 * -3074457345618258603\ni = -3 * -3074457345618258602\nj = 3037000500 * 3037000500\nk = -3037000500 * 3037000499\nl = 2 * -4611686018427387904\nm = 2 * -4611686018427387905\nn = 0 * (-9223372036854775807 - 1)\np = -2 * -4611686018427387904\nq = 3 * 3074457345618258602\nr = 3 * 3074457345618258603\n",
    "func f(n: entero) -> entero:\n    si verdadero:\n        n += 1\n    sino:\n        n += 2\n    si 1 > 2:\n        n += 3\n    sino si n > 0:\n        n += 4\n    mientras falso:\n        n += 5\n    mientras verdadero:\n        si n > 10:\n            romper\n            n += 6\n        n += 1\n        continuar\n        n += 7\n    si falso:\n        devolver 0\n    devolver n\n    n += 8\n\nimprimir(f(1))\npara i en rango(2 + 1):\n    si no verdadero:\n        imprimir(i)\n",
    "func cuadrado(x: entero) -> entero:\n    devolver x * x\n\nfunc suma(a: entero, b: entero) -> entero:\n    devolver a + b\n\nfunc tres() -> entero:\n    devolver 3\n\nfunc grande(n: entero) -> entero:\n    devolver cuadrado(n) + suma(n, 1)\n\nfunc mismo(t: texto) -> texto:\n    devolver t\n\nfunc mitad(x: decimal) -> decimal:\n    devolver x / 2\n\na = 5\nimprimir(cuadrado(3), cuadrado(a), suma(a, tres()), cuadrado(a + 1), mismo(\"z\"), mitad(a), mitad(3))\nb = cuadrado(a + 1)\nc = suma(cuadrado(a + 2), grande(a))\nsi b > c:\n    d = suma(b + 1, suma(c + 1, tres()))\n    imprimir(d)\n",
    "estructura Vector:\n    x: decimal\n    y: decimal\n\nfunc restar(a: Vector, b: Vector) -> Vector:\n    devolver Vector(a.x - b.x, a.y - b.y)\n\nfunc largo2(v: Vector) -> decimal:\n    devolver v.x * v.x + v.y * v.y\n\nfunc f(n: entero) -> decimal:\n    total = 0.0\n    para i en rango(n):\n        p = Vector(decimal(i), 1.0)\n        q = Vector(2.0, 3.0)\n        d = restar(p, q)\n        total += largo2(d)\n        p.x += 1\n        p = Vector(p.y, p.x)\n        total += p.x\n    devolver total\n\nimprimir(f(10))\nv = Vector(1, 2)\nimprimir(v)\nw = Vector(1, 2)\nsi w.x > 0:\n    w = Vector(3, 4)\nimprimir(w.x)\nu = Vector(5, 6)\nu.y = u.x\nimprimir(u.x + u.y)\n",
    "estructura Vector:\n    x: decimal\n    y: decimal\n\nfunc restar(a: Vector, b: Vector) -> Vector:\n    devolver Vector(a.x - b.x, a.y - b.y)\n\nfunc largo2(v: Vector) -> decimal:\n    devolver v.x * v.x + v.y * v.y\n\nestructura Par:\n    a: Vector\n    n: entero\n\nfunc g(k: entero) -> decimal:\n    par = Par(Vector(1, 2), k)\n    par.n += 1\n    centro = par.a\n    si k > 0:\n        t = Vector(0, 0)\n        t.x = centro.x\n        devolver t.x + par.n\n    z = Vector(1, 1)\n    devolver largo2(z)\n\nimprimir(g(1), g(0))\n",
    // Bucles paralelos.
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nfactor = 2.0\ni = 77\nparalelo para i en rango(1, n):\n    es[i] = collatz(i) + fib(i % 15) - i * 3\n    si i % 3 == 0:\n        continuar\n    suma = 0.0\n    para j en rango(i - 2, i + 3):\n        si j >= 0 y j < largo(xs):\n            suma += xs[j] * factor\n    ys[i] = suma\n    ys[i] += xs[n - 1 - i]\n    j = i\n    mientras j > 0:\n        j = j // 2\n        ys[i] += 1\n        si j == 3:\n            romper\n    bs[i] = es[i] % 2 == 0 o no (xs[i] > 10.0)\n    si verdadero:\n        v = decimal(i)\n    sino:\n        v = raiz(4.0)\n    ys[i] = v + abs(-1) + entero(2.5)\nimprimir(i, es, ys, bs)\nparalelo para i en rango(0):\n    es[i] = 1 // 0\nparalelo para suma en rango(2):\n    es[suma] = -1\nimprimir(es[0], es[1], i)\n\nfunc dentro(datos: lista[entero], m: entero):\n    paralelo para i en rango(m):\n        datos[i] = datos[i] * 2 + m\n\ndentro(es, 3)\n",
    "paralelo = 3\nimprimir(paralelo + 1)\n",
    // Funciones de bibliotecas (`docs/NATIVO.md`): se importan del módulo de su biblioteca.
    "externa \"kernel32.dll\" func MulDiv(a: entero, b: entero, c: entero) -> entero\nexterna \"msvcrt.dll\" func pow(x: decimal, y: decimal) -> decimal\nexterna \"kernel32.dll\" func IsBadReadPtr(p: entero, n: entero) -> booleano\nexterna func del_anfitrion()\nimprimir(MulDiv(10, 6, 4), pow(2.0, 10.0), IsBadReadPtr(0, 1))\ndel_anfitrion()\n",
    // Los tipos de la frontera (`f32`, `i32`, `u32`): solo en las externas.
    "externa \"msvcrt.dll\" func sqrtf(x: f32) -> f32\nexterna \"kernel32.dll\" func MulDiv(a: i32, b: i32, c: i32) -> i32\nexterna \"msvcrt.dll\" func _rotl(v: u32, n: i32) -> u32\nexterna func del_anfitrion(x: f32, b: booleano, n: entero) -> u32\nexterna func Nodo_y(x: entero) -> f32\nx = 2\nimprimir(sqrtf(x), sqrtf(0.5) + 1, MulDiv(-10, 6, x), _rotl(1, 31), del_anfitrion(1, verdadero, 3), Nodo_y(1))\n",
    // `retrollamada(f)`: una externa de `rau:retrollamada` y la envoltura de `f`, exportada.
    "externa \"msvcrt.dll\" func qsort(b: entero, n: entero, t: entero, f: entero)\nfunc comparar(a: entero, b: entero) -> entero:\n    devolver a - b\n\nfunc sin_nada(x: decimal, b: booleano):\n    pasar\n\nqsort(0, 0, 4, retrollamada(comparar))\nimprimir(retrollamada(comparar), retrollamada(sin_nada))\n",
    // Juegos: externas y clases de script.
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase Jugador extiende Personaje:\n    exportar velocidad = 2.5\n    monedas = 0\n    nombre_corto: texto = \"j\"\n    amigos: lista[Nodo] = []\n    notas: diccionario[texto, entero] = {}\n    otro_nodo: Nodo = yo\n\n    cuando empieza():\n        imprimir(\"empieza\", nombre, velocidad, monedas)\n\n    cuando se_actualiza(delta):\n        x += velocidad * delta\n        si se_pulsa(\"saltar\"):\n            saltar()\n            saltar(3)\n\n    cuando toca(otro):\n        si otro.es(\"moneda\"):\n            monedas += 1\n            otro.eliminar()\n            sumar(10)\n        si otro == yo o otro != otro_nodo:\n            agregar(amigos, otro)\n\n    cuando pulsa(\"menu\"):\n        imprimir(\"menú\")\n\n    cuando pulsa(_):\n        pasar\n\n    cuando cuenta(3, activo):\n        monedas = monedas + 1\n\n    cuando cuenta(n):\n        notas[\"n\"] = n\n\n    func sumar(k: entero):\n        puntos(k * monedas)\n        imprimir(\"total\", monedas, yo.x)\n\n    func doble(n: decimal, quien: Nodo, t: texto, b: booleano) -> decimal:\n        devolver n * 2 + quien.x\n\n    func nombre_largo() -> texto:\n        devolver nombre + nombre_corto\n\n    func lista_de_amigos() -> lista[Nodo]:\n        devolver amigos\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase Contador extiende Nodo:\n    cuando empieza():\n        n = 0\n        para e en grupo(\"enemigos\"):\n            n += 1\n            e.x = e.x + 1\n            e.x += 2\n            grupo(\"a\")[0].x -= 1\n        imprimir(\"enemigos\", n)\n        nombre = nombre + \"!\"\n        imprimir(nombre)\n        imprimir(falla())\n\nclase Reloj:\n    vueltas = 0\n\n    cuando empieza():\n        imprimir(\"a\", nombre)\n        esperar(1)\n        pausa(2)\n\n    cuando se_actualiza(delta):\n        vueltas += 1\n\n    func pausa(s: decimal):\n        esperar(s)\n        imprimir(\"tras la pausa\", vueltas)\n\nclase Vacia extiende Nodo:\n    pasar\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nestructura Par:\n    a: Nodo\n    b: lista[Personaje]\n\nfunc primero(ns: lista[Nodo]) -> Nodo:\n    devolver ns[0]\n\nfunc mover(n: Nodo, cuanto: decimal):\n    n.x += cuanto\n\nns = grupo(\"todos\")\nsi largo(ns) > 0 y se_pulsa(\"a\"):\n    mover(primero(ns), 1)\n    p = Par(ns[0], [])\n    puntos(3)\n    imprimir(p.a.nombre, ns[0] == p.a, falla())\n",
    "externa tipo Nodo\nexterna tipo Personaje2D extiende Nodo\nexterna evento empieza()\nexterna evento toca(otro: Nodo)\nexterna propiedad Nodo.y: decimal\nexterna func Nodo.mover(este, vx: decimal)\nexterna func Nodo.mover(este, vx: decimal, vy: decimal)\nexterna func nodo(nombre: texto) -> Nodo\nexterna func puntos() -> entero\nexterna func sin_cuerpo(x: decimal) -> texto\n\nclase Jugador extiende Personaje2D:\n    n = 0\n    cuando empieza():\n        mover(1.5)\n        yo.y = yo.y + 2.0\n        yo.y += 1.0\n        n += puntos()\n    cuando toca(otro):\n        si otro.y > 0.0:\n            n += 10\n        esperar(0.5)\n        n += 100\n    cuando toca(otro):\n        n += 1000\n\nclase Moneda extiende Nodo:\n    cuando empieza():\n        imprimir(sin_cuerpo(1.0))\n\nglobal ys: lista[decimal] = [0.0, 3.0]\nglobal vx = 0.0\n\nexterna func Nodo.mover(este, vx_: decimal):\n    vx = vx_\nexterna func Nodo.y(este) -> decimal:\n    devolver ys[entero(este)]\nexterna func Nodo.y(este, v: decimal):\n    ys[entero(este)] = v\nexterna func nodo(nombre: texto) -> Nodo:\n    devolver Nodo(largo(nombre) - 1)\nexterna func puntos() -> entero:\n    devolver 7\nexterna func esperar(s: decimal):\n    imprimir(\"espera {s}\")\n\nfunc probar():\n    j = Jugador(Personaje2D(0))\n    avisar(j, \"empieza\")\n    imprimir(j.n, vx, ys[0])\n    avisar(j, \"toca\", nodo(\"xy\"))\n    avisar(j, \"toca\", nodo(\"x\"))\n    imprimir(j.n)\n    m = Moneda(nodo(\"x\"))\n    avisar(m, \"toca\", nodo(\"x\"))\n\nprobar()\n",
];

/// Uno por cada error del comprobador (y varios a la vez: se informa de todos, en su orden).
const CASOS_SEMANTICOS_CON_ERROR: &[&str] = &[
    "func rango(n: entero) -> entero:\n    devolver n\n",
    "func imprimir(n: entero):\n    pasar\n",
    // Nombres.
    "imprimir(x)\n",
    "x = z\nz = 1\n",
    "func f():\n    imprimir(x)\n\nx = 1\nf()\n",
    "func f():\n    pasar\n\nimprimir(f)\n",
    "func f(x: f32) -> u32:\n    devolver 1\n\nz: i32 = 1\n",
    "func f(t: texto) -> entero:\n    devolver 1\n\nfunc retrollamada():\n    pasar\n\nx = 1\nretrollamada(f)\nretrollamada(x)\nretrollamada(1)\nretrollamada()\nretrollamada(imprimir)\n",
    "g()\n",
    "x = 1\nx()\n",
    "x += 1\n",
    // Llamadas.
    "func f(a: entero):\n    pasar\n\nf()\n",
    "func f(a: entero):\n    pasar\n\nf(1, 2)\n",
    "func f(a: entero, b: texto):\n    pasar\n\nf(\"a\", 1)\n",
    "func f(a: entero):\n    pasar\n\nf(1.5)\n",
    "func f(a: entero):\n    pasar\n\nf(z)\n",
    "imprimir(imprimir(1))\n",
    "x = texto()\n",
    "x = texto(1, 2)\n",
    "func f():\n    pasar\n\nx = texto(f())\n",
    "x = entero()\nz = decimal(1, 2)\n",
    "x = entero(q)\n",
    "x = entero([1])\n",
    "x = decimal([\"a\"])\nz = entero(imprimir())\n",
    "x = largo(1)\n",
    "x = largo()\n",
    "x = largo(q)\n",
    "x = leer(1, 2)\n",
    "x = leer(1)\n",
    "x = abs(\"a\")\n",
    "x = potencia(1)\n",
    "x = minimo(1, \"a\")\n",
    "x = maximo(verdadero, q)\n",
    "x = raiz(verdadero)\n",
    "x = atan2(1)\n",
    "x = sen(\"a\")\n",
    "x = piso(1, 2)\n",
    "x = rango(3)\n",
    // Operadores.
    "x = -\"a\"\n",
    "x = no 1\n",
    "x = -verdadero\n",
    "x = 1 + \"a\"\n",
    "x = \"a\" + 1.5\n",
    "x = \"a\" - \"b\"\n",
    "x = verdadero < falso\n",
    "x = 1 == \"a\"\n",
    "x = verdadero + 1\n",
    "x = (1 + \"a\") + (2 - verdadero)\n",
    "x = 1 y verdadero\n",
    "x = verdadero o \"a\"\n",
    "si 1:\n    pasar\n",
    "mientras \"a\":\n    pasar\n",
    "si verdadero:\n    pasar\nsino si 2.5:\n    pasar\n",
    // Variables.
    "const A = 1\nA = 2\n",
    "const A = 1\nA += 2\n",
    "x = 1\nx: entero = 2\n",
    "x = 1\nx = \"a\"\n",
    "x = 1\nx = 2.5\n",
    "x = 1\nx += \"a\"\n",
    "x = 1\nx /= 2\n",
    "x: entero = \"a\"\n",
    "x: cosa = 1\n",
    "x: nada = 1\n",
    "func f():\n    pasar\n\nx = f()\n",
    // Bucles.
    "para i en rango(1.5):\n    pasar\n",
    "para i en rango(1, \"a\"):\n    pasar\n",
    "para i en rango():\n    pasar\n",
    "para i en rango(1, 2, 3):\n    romper\n",
    "para i en 5:\n    continuar\n",
    "para i en q:\n    pasar\n",
    "s = \"a\"\npara s en rango(3):\n    pasar\n",
    "romper\n",
    "continuar\n",
    "func f():\n    si verdadero:\n        romper\n    mientras verdadero:\n        romper\n    continuar\n",
    // Funciones.
    "devolver 1\n",
    "devolver\n",
    "func f() -> entero:\n    devolver\n",
    "func f():\n    devolver 1\n",
    "func f() -> entero:\n    devolver \"a\"\n",
    "func f() -> entero:\n    devolver 1.5\n",
    "func f(a: entero, a: texto):\n    imprimir(a)\n",
    "func f() -> entero:\n    si verdadero:\n        devolver 1\n",
    "func f() -> entero:\n    si verdadero:\n        devolver 1\n    sino si falso:\n        devolver 2\n",
    "func f() -> entero:\n    mientras verdadero:\n        devolver 1\n",
    "func f() -> entero:\n    pasar\n",
    "func f(a: cosa) -> otra:\n    pasar\n\nf(1)\nx = f(2)\n",
    "func f(a: cosa) -> entero:\n    devolver a\n",
    "func imprimir():\n    pasar\n",
    "const A = 1\n\nfunc A():\n    pasar\n",
    "func f():\n    pasar\n\nfunc f(a: entero) -> entero:\n    devolver a + \"x\"\n\nf()\n",
    // Constantes.
    "const imprimir = 1\n",
    "const lista = 1\n",
    "const A = 1\nconst A = 2\n",
    "const B = abs(1)\n",
    "const B = \"a{largo(\"b\")}\"\n",
    "const B = C + 1\nconst C = 1\n",
    "const C: texto = 1\n",
    "const C: cosa = 1\n",
    "const D = 1 + \"a\"\n",
    "const D = -\"a\"\nimprimir(D)\n",
    // Listas.
    "x = []\n",
    "x = [[], []]\n",
    "x = [] + []\n",
    "x = [] == []\n",
    "x = largo([])\n",
    "x = [1, \"a\"]\n",
    "x = [1.5, 2, verdadero]\n",
    "x = [imprimir(1)]\n",
    "x = [q, 1]\n",
    "x: lista[entero] = [1.5]\n",
    "x: lista[texto] = [1, \"a\", 2]\n",
    "x: lista[cosa] = []\n",
    "x: lista[nada] = [1]\n",
    "x: entero = []\n",
    "x = 5\nimprimir(x[0])\n",
    "s = \"abc\"\nimprimir(s[0])\n",
    "xs = [1]\nimprimir(xs[\"a\"])\n",
    "xs = [1]\nimprimir(xs[q])\n",
    "xs = [1]\nxs[0] = \"a\"\n",
    "xs = [1]\nxs[0] += \"a\"\n",
    "xs = [1]\nxs[0] /= 2\n",
    "xs = [1]\nxs[1.5] = 2\n",
    "x = 1\nx[0] = 2\n",
    "xs = [1]\nxs[0] = q\n",
    "xs = [1]\nxs[q] = 1\n",
    "xs = [[1]]\nxs[0] += [\"a\"]\n",
    "xs = [1]\nxs += [\"a\"]\n",
    "xs = [1]\nxs = [1.5]\n",
    "agregar(1, 2)\n",
    "agregar([1])\n",
    "xs = [1]\nagregar(xs, \"a\")\n",
    "agregar(q, 1)\n",
    "x = agregar([1], 2)\n",
    "ordenar(1)\n",
    "ordenar([[1]])\n",
    "x = sacar()\n",
    "invertir(q)\n",
    "sacar(imprimir())\n",
    "contiene(1)\n",
    "contiene(5, 1)\n",
    "contiene([1], \"a\")\n",
    "contiene(q, [])\n",
    "contiene([[1]], [1])\n",
    "contiene(\"a\", 1)\n",
    "para x en [1]:\n    pasar\nx = \"a\"\n",
    "s = \"a\"\npara s en [1, 2]:\n    pasar\n",
    "para x en []:\n    pasar\n",
    "x = [1] + [1.5]\n",
    "x = [1] < [2]\n",
    "x = [1] == [\"a\"]\n",
    "x = [1] - [1]\n",
    "x = [1] + 1\n",
    "func f() -> lista[entero]:\n    devolver [1.5]\n",
    "func f(xs: lista[entero]):\n    pasar\n\nf([\"a\"])\nf([1.5])\nf(1)\n",
    "const L = [1]\n",
    // La biblioteca.
    "x = mayusculas(1)\n",
    "x = dividir(\"a\")\n",
    "x = unir([1], \",\")\n",
    "x = texto_de_bytes(\"a\", 0, 1.5)\n",
    "esperar(\"a\")\n",
    "x = semilla(1)\n",
    "x = aleatorio(1)\n",
    "x = reemplazar(q, 1, \"a\")\n",
    // Enumeraciones.
    "enumeracion texto:\n    a\n",
    "enumeracion A:\n    x\n\nenumeracion A:\n    w\n",
    "enumeracion A:\n    x\n    x\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Color.negro\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Color\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Color.rojo\nimprimir(c.rojo)\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Color.rojo + 1\nd = Color.rojo < Color.azul\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nenumeracion Otro:\n    a\n\nc = Color.rojo == Otro.a\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = decimal(Color.rojo)\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Color.rojo\nc = 1\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nx = Color.rojo()\ny2 = Color.rojo(1)\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nordenar([Color.rojo])\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nconst Color = 1\nconst B = Color.rojo + q\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nfunc Color():\n    pasar\n",
    // `segun`.
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Color.rojo\nsegun c:\n    caso Color.rojo:\n        pasar\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Color.rojo\nsegun c:\n    caso Color.rojo, Color.rojo:\n        pasar\n    caso Color.verde:\n        pasar\n    caso Color.azul:\n        pasar\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nc = Color.rojo\nsegun c:\n    caso 1:\n        pasar\n    caso Color.nada_:\n        pasar\n    sino:\n        pasar\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nfunc f(c: Color) -> entero:\n    segun c:\n        caso Color.rojo:\n            devolver 1\n        caso Color.verde:\n            devolver 2\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nfunc f(c: Color) -> entero:\n    segun c:\n        caso Color.rojo:\n            devolver 1\n        caso Color.verde, Color.azul:\n            pasar\n",
    "x = 1\nsegun x:\n    caso \"a\":\n        pasar\n    caso 2.5:\n        pasar\n",
    "segun q:\n    caso 1:\n        z = w\n    sino:\n        romper\n",
    "func f(x: entero) -> entero:\n    segun x:\n        caso 1:\n            devolver 1\n",
    // Enumeraciones con datos.
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.triangulo\ng = Forma.triangulo(q)\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.punto()\ng = Forma.punto(1)\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.circulo\ng = Forma.rect(1)\nh = Forma.rect(1, 2, w)\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.circulo(\"a\")\ng = Forma.rect(1, verdadero)\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma(1)\ng = Forma\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.punto\nimprimir(f.radio)\nf.radio = 1\nf.area()\nf.area(q)\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.punto\nsegun f:\n    caso Forma.punto:\n        pasar\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.punto\nsegun f:\n    caso 1:\n        pasar\n    caso Forma.nada_:\n        pasar\n    caso Color.rojo:\n        pasar\n    sino:\n        pasar\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.punto\nsegun f:\n    caso Forma.punto, Forma.punto:\n        pasar\n    caso Forma.circulo(r), Forma.rect(a, b):\n        pasar\n    sino:\n        pasar\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.punto\nsegun f:\n    caso Forma.punto():\n        pasar\n    caso Forma.circulo(a, b):\n        pasar\n    caso Forma.rect(1, x + 1):\n        pasar\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nf = Forma.punto\nr = \"a\"\nsegun f:\n    caso Forma.circulo(r):\n        pasar\n    sino:\n        pasar\n",
    "enumeracion Forma:\n    punto\n    circulo(radio: decimal)\n    rect(ancho: decimal, alto: decimal)\n\nfunc area(f: Forma) -> decimal:\n    segun f:\n        caso Forma.punto:\n            devolver 0\n        caso Forma.circulo(r):\n            devolver r\n",
    "enumeracion A:\n    x(n: entero)\n\nenumeracion A:\n    w(n: entero)\n\nenumeracion B:\n    v(n: entero)\n\nenumeracion B:\n    u\n",
    "estructura A:\n    n: entero\n\nenumeracion A:\n    x(n: entero)\n",
    "enumeracion A:\n    x(n: entero, n: texto)\n    x(m: cosa)\n    w(m: nada)\n",
    "enumeracion A:\n    x(otro: A)\n\nenumeracion B:\n    x(c: C)\n\nestructura C:\n    b: B\n",
    // Estructuras.
    "estructura lista:\n    x: entero\n",
    "estructura A:\n    x: entero\n\nestructura A:\n    w: entero\n",
    "enumeracion Color:\n    rojo\n    verde\n    azul\n\nestructura Color:\n    x: entero\n",
    "estructura A:\n    x: entero\n    x: texto\n    w: cosa\n",
    "estructura A:\n    yo: A\n\nestructura B:\n    c: C\n\nestructura C:\n    b: B\n    bs: lista[B]\n",
    "estructura Punto:\n    x: decimal\n    y: decimal\n\n    func norma2(este) -> decimal:\n        devolver este.x * este.x + este.y * este.y\n\n    func mover(este, dx: decimal, dy: decimal):\n        este.x += dx\n        este.y = este.y + dy\n\np = Punto(1)\nq = Punto(1, 2, w)\nr = Punto(\"a\", verdadero)\n",
    "estructura Punto:\n    x: decimal\n    y: decimal\n\n    func norma2(este) -> decimal:\n        devolver este.x * este.x + este.y * este.y\n\n    func mover(este, dx: decimal, dy: decimal):\n        este.x += dx\n        este.y = este.y + dy\n\np = Punto(1, 2)\nimprimir(p.w)\np.w = 1\np.x = \"a\"\np.x += \"a\"\np.q = z\n",
    "estructura Punto:\n    x: decimal\n    y: decimal\n\n    func norma2(este) -> decimal:\n        devolver este.x * este.x + este.y * este.y\n\n    func mover(este, dx: decimal, dy: decimal):\n        este.x += dx\n        este.y = este.y + dy\n\np = Punto(1, 2)\np.salta()\np.x()\np.mover(1)\np.mover(\"a\", verdadero)\np.mover(q, 1, 2)\n",
    "estructura Punto:\n    x: decimal\n    y: decimal\n\n    func norma2(este) -> decimal:\n        devolver este.x * este.x + este.y * este.y\n\n    func mover(este, dx: decimal, dy: decimal):\n        este.x += dx\n        este.y = este.y + dy\n\nx = 5\nimprimir(x.y)\nx.y = 1\nx.f()\nz = q.campo\nq.campo = w\nq.f(v)\n",
    "estructura Punto:\n    x: decimal\n    y: decimal\n\n    func norma2(este) -> decimal:\n        devolver este.x * este.x + este.y * este.y\n\n    func mover(este, dx: decimal, dy: decimal):\n        este.x += dx\n        este.y = este.y + dy\n\np = Punto(1, 2)\nimprimir(Punto)\nsi p == 1:\n    pasar\nsi p < p:\n    pasar\n",
    "estructura A:\n    d: diccionario[texto, entero]\n\na = A({})\nimprimir(a == a, [a] == [a], {\"x\": 1} == {\"x\": 1})\n",
    "estructura A:\n    x: entero\n\n    func crear(este, x: entero) -> entero:\n        este.x = x\n        devolver 1\n\na = A()\nb = A(1, 2)\nc = A(\"a\")\n",
    "estructura A:\n    x: entero\n\n    func crear():\n        pasar\n\n    func suelto(n: entero) -> entero:\n        devolver n\n\na = A(1)\nimprimir(a.suelto())\n",
    "estructura A:\n    x: entero\n\n    func m(este):\n        pasar\n\n    func m(este):\n        pasar\n\nfunc A():\n    pasar\n",
    // Diccionarios.
    "d = {}\n",
    "d = {1.5: 1}\ne = {\"a\": imprimir()}\n",
    "d = {\"a\": 1, 2: 3}\ne = {\"a\": 1, \"b\": \"c\"}\nf = {q: 1}\n",
    "d: diccionario[texto, entero] = {1: 1}\ne: diccionario[decimal, entero] = {}\n",
    "d = {\"a\": 1}\nimprimir(d[1])\nd[2] = 3\nd[\"a\"] = \"b\"\nd[\"a\"] += \"b\"\nd[\"a\"] /= 2\n",
    "x = claves(1)\nw = valores()\nz = claves(q)\nv = valores({\"a\": {\"b\": 1}})\n",
    "tiene(1, 2)\nquitar({\"a\": 1})\nx = quitar({\"a\": 1}, 1)\nw = tiene(q, 1)\n",
    "d = {\"a\": 1}\nk = 5\npara k en d:\n    pasar\nordenar(d)\nx = [d]\n",
    "x = largo(5)\nw = entero({\"a\": 1})\n",
    // Variables globales.
    "global imprimir = 1\nglobal lista = 2\n",
    "const A = 1\nglobal A = 2\nglobal b = 1\nglobal b = 2\n\nfunc f():\n    pasar\n\nglobal f = 3\n",
    "global a: entero = \"x\"\nglobal b = imprimir()\nglobal c: cosa = 1\nglobal d = q\nglobal e = []\n",
    "global a = 1\na: decimal = 2\na = \"x\"\n\nfunc f():\n    a = verdadero\n    imprimir(b)\n",
    // Bucles paralelos: lo que no se puede repartir entre hilos.
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    ys[0] = xs[i]\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    ys[i] = ys[i - 1] + 1.0\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    n = n + 1\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    imprimir(i)\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    agregar(es, i)\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    t = texto(i)\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    si i > 3:\n        romper\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    i = 3\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    para k en rango(3):\n        ys[i] = 1.0\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    para x en xs:\n        ys[i] = x\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    si xs[i] > 3.0:\n        v = 2.0\n    ys[i] = v\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    mientras ys[i] < 3.0:\n        w = 1.0\n        ys[i] += w\n    ys[i] = w\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    paralelo para j en rango(3):\n        ys[j] = 1.0\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    es[i] = ruidosa(i)\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    es[i] = indirecta(i)\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    es[i] = cuenta_global\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    es[i] = largo(ts) + largo(\"a\")\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    es[i] = ms[i][0]\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    ms[i] = [i]\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    es[i] = es[xs[i]]\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    es[i] = q + 1\n    ys[i] = es[i - 1]\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    es[i] = collatz(i) + ruidosa(i) + indirecta(i)\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    cuenta_global = i\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    es[i] = entero(\"3\")\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    bs[i] = \"a\" < \"b\"\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    si i > 1:\n        w = 1\n    sino:\n        z = 2\n    es[i] = w\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    para j en rango(2):\n        u = j\n    es[i] = u + j\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    es[i + 1] = 1\n    ys[i] = xs[i + 1] + ys[i]\n    xs[i] += ys[0]\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para x en xs:\n    ys[0] = x\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(n):\n    ys[i] = 1.0\nimprimir(i)\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nparalelo para i en rango(1.5, \"a\"):\n    ys[i] = 1.0\nparalelo para i en rango():\n    pasar\nparalelo para i en rango(1, 2, 3):\n    pasar\nparalelo para i en 5:\n    pasar\n",
    "global cuenta_global = 0\n\nfunc ruidosa(a: entero) -> entero:\n    imprimir(a)\n    devolver a\n\nfunc indirecta(a: entero) -> entero:\n    devolver ruidosa(a) + 1\n\nfunc collatz(n: entero) -> entero:\n    pasos = 0\n    mientras n != 1:\n        si n % 2 == 0:\n            n = n // 2\n        sino:\n            n = 3 * n + 1\n        pasos += 1\n    devolver pasos\n\nfunc fib(n: entero) -> entero:\n    si n < 2:\n        devolver n\n    devolver fib(n - 1) + fib(n - 2)\n\nn = 30\nxs: lista[decimal] = []\nys: lista[decimal] = []\nes: lista[entero] = []\nbs: lista[booleano] = []\nts: lista[texto] = []\nms: lista[lista[entero]] = []\npara k en rango(n):\n    agregar(xs, k * 0.5)\n    agregar(ys, 0.0)\n    agregar(es, 0)\n    agregar(bs, falso)\nfunc f(m: entero) -> entero:\n    paralelo para i en rango(m):\n        devolver i\n    devolver 0\n",
    // Juegos: externas y clases de script.
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    cuando salta():\n        pasar\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    cuando toca(a, b):\n        pasar\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    exportar l = [1]\n    exportar n: Nodo = yo\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    cuando empieza():\n        yo = yo\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Texto:\n    x2 = 1\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    cuando empieza():\n        imprimir(yo)\n        t = texto(yo) + \"{yo}\"\n        imprimir([yo], {\"a\": yo})\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nexterna func se_pulsa(a: texto) -> booleano\nexterna func Nodo.eliminar(este)\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nexterna propiedad Cosa.x: decimal\nexterna propiedad Nodo.x: entero\nexterna evento empieza()\nexterna func Cosa.f(este)\nexterna func imprimir(a: entero)\nexterna func Nodo.g()\nexterna func h(a: cosa) -> otra\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    cuando empieza():\n        yo.volar()\n        yo.volar(q)\n        z = yo.peso\n        w = yo.es\n        yo.peso = 1\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    cuando empieza():\n        saltar()\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    cuando empieza():\n        x = \"a\"\n        x += \"a\"\n        yo.x = \"b\"\n        yo.x += verdadero\n        nombre = 1\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    v = 1\n\nx = A(1)\nw = A(q)\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nx = se_pulsa(1)\nw = se_pulsa()\nz = grupo(\"a\", \"b\")\nv = puntos(1)\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Personaje:\n    cuando empieza():\n        saltar(1, 2)\n        saltar(\"a\")\n        yo.saltar(1, 2, 3)\n        yo.es()\n        es(1)\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nexterna tipo Nodo\nexterna tipo lista\nexterna tipo B extiende C\nexterna tipo D extiende E\nexterna tipo E extiende D\nexterna tipo F extiende F\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nenumeracion Color:\n    rojo\n\nexterna tipo Color\nestructura P:\n    x: entero\n\nclase P extiende Nodo:\n    pasar\n\nclase Color extiende Nodo:\n    pasar\n\nclase Nodo:\n    pasar\n\nclase texto:\n    pasar\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    v = 1\n    v = 2\n    yo = 3\n    w: cosa = 1\n    z: texto = 1\n    n = imprimir()\n    u = q\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    cuando pulsa(a, b):\n        pasar\n\n    cuando pulsa(1):\n        pasar\n\n    cuando pulsa(a + 1):\n        pasar\n\n    cuando cuenta(n, n):\n        pasar\n\n    cuando cuenta(n, verdadero):\n        pasar\n\n    cuando toca(\"a\"):\n        pasar\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\nclase A extiende Nodo:\n    v = 1\n\n    func f(a: entero) -> entero:\n        devolver a + v\n\n    cuando empieza():\n        f()\n        f(\"a\")\n        v = \"b\"\n        yo.eliminar(1)\n\nfunc suelta():\n    imprimir(v)\n    f(1)\n",
    "externa tipo Nodo\nexterna tipo Personaje extiende Nodo\nexterna propiedad Nodo.x: decimal\nexterna propiedad Nodo.nombre: texto\nexterna func Nodo.es(este, que: texto) -> booleano\nexterna func Nodo.eliminar(este)\nexterna func Personaje.saltar(este)\nexterna func Personaje.saltar(este, fuerza: decimal)\nexterna func se_pulsa(accion: texto) -> booleano\nexterna func grupo(nombre: texto) -> lista[Nodo]\nexterna func puntos(cuantos: entero)\nexterna func falla() -> entero\nexterna evento empieza()\nexterna evento se_actualiza(delta: decimal)\nexterna evento toca(otro: Nodo)\nexterna evento pulsa(accion: texto)\nexterna evento cuenta(n: entero, activo: booleano)\n\np = grupo(\"a\")[0]\nq: Personaje = p\nr: Nodo = q\ns = p < p\nt = p == 1\nu = [p] == [q]\nimprimir(p)\nentero(p)\nordenar(grupo(\"a\"))\nw = contiene(grupo(\"a\"), p)\n",
    "clase A:\n    pasar\n",
    "clase A extiende Nodo:\n    pasar\n",
    "externa tipo Nodo\nexterna \"a.dll\" func f(t: texto)\nexterna \"a.dll\" func g() -> Nodo\nexterna \"a.dll\" func h(n: entero, x: decimal, b: booleano) -> entero\n",
    // Varios errores a la vez, en su orden.
    "const A = z\n\nfunc f(a: cosa):\n    imprimir(b)\n\nfunc g() -> entero:\n    romper\n\nx = 1 + \"a\"\nz = g(1)\nsi z:\n    devolver\n",
    "externa tipo Nodo\nexterna tipo Personaje2D extiende Nodo\nexterna evento empieza()\nexterna evento toca(otro: Nodo)\nexterna propiedad Nodo.y: decimal\nexterna func Nodo.mover(este, vx: decimal)\nexterna func Nodo.mover(este, vx: decimal, vy: decimal)\nexterna func nodo(nombre: texto) -> Nodo\nexterna func puntos() -> entero\nexterna func sin_cuerpo(x: decimal) -> texto\n\nclase A extiende Nodo:\n    x = A(yo)\n    cuando empieza():\n        avisar(A(yo), \"empieza\")\n\nglobal g = A(Nodo(0))\n\nexterna func Nodo.mover(este, vx: entero):\n    pasar\nexterna func Nodo.mover(este, vx: decimal, vy: decimal):\n    pasar\nexterna func Nodo.mover(este, vx: decimal, vy: decimal):\n    pasar\nexterna func Cosa.m(este):\n    pasar\nexterna func otra():\n    pasar\nexterna func Nodo.y(este, a: decimal, b: decimal):\n    pasar\nexterna func esperar(s: entero):\n    pasar\n\nfunc f():\n    a = A(Nodo(1))\n    avisar(a)\n    avisar(a, 3)\n    avisar(1, \"empieza\")\n    avisar(a, \"salta\")\n    avisar(a, \"toca\")\n    avisar(a, \"toca\", 2)\n    b = A(1)\n    c = A()\n    d = Nodo(\"x\")\n    e = entero(nodo(\"a\")) + 1\n",
];

/// Programas de varios archivos: el primero es el principal y los demás, los módulos que importa.
const CASOS_CON_MODULOS: &[&[(&str, &str)]] = &[
    &[("p.rau", "importar util\n\nx = util.doble(2) + util.DOBLE + util.contador\nutil.contador = 5\nutil.contador += 1\nc = util.Color.verde\np: util.Punto = util.Punto(1)\nps: lista[util.Punto] = []\nf = util.Forma.circulo(2)\nsegun f:\n    caso util.Forma.punto:\n        pasar\n    caso util.Forma.circulo(r):\n        imprimir(r)\nsegun c:\n    caso util.Color.rojo:\n        pasar\n    caso util.Color.verde:\n        pasar\nimprimir(x, c, p.mas(1), ps, doble(1), Color.rojo, otro.tres(), DOBLE)\n"), ("util.rau", "importar otro\n\nconst DOBLE = 2\nglobal contador = 0\n\nenumeracion Color:\n    rojo\n    verde\n\nenumeracion Forma:\n    punto\n    circulo(radio: decimal)\n\nestructura Punto:\n    x: entero\n\n    func mas(este, n: entero) -> entero:\n        devolver este.x + n\n\nfunc doble(n: entero) -> entero:\n    contador += 1\n    devolver n * DOBLE + otro.tres()\n"), ("otro.rau", "importar util\n\nfunc tres() -> entero:\n    devolver 3\n")],
    &[("p.rau", "importar util.mates\nimportar util.mates\n\nimprimir(mates.cubo(2))\n"), ("util/mates.rau", "func cubo(n: entero) -> entero:\n    devolver n * n * n\n")],
    &[("p.rau", "importar util\n\na = util.nada_\nb = util.nada_()\nutil.doble = 1\nutil.nada_ = 2\nx = util\np: util.Cosa = 1\nq: nada_.Punto = 1\nd: diccionario[texto, util.Nada] = {}\nutil = 3\n"), ("util.rau", "importar otro\n\nconst DOBLE = 2\nglobal contador = 0\n\nenumeracion Color:\n    rojo\n    verde\n\nenumeracion Forma:\n    punto\n    circulo(radio: decimal)\n\nestructura Punto:\n    x: entero\n\n    func mas(este, n: entero) -> entero:\n        devolver este.x + n\n\nfunc doble(n: entero) -> entero:\n    contador += 1\n    devolver n * DOBLE + otro.tres()\n"), ("otro.rau", "importar util\n\nfunc tres() -> entero:\n    devolver 3\n")],
    &[("p.rau", "importar suelto\n"), ("suelto.rau", "func f():\n    pasar\n\nx = 1\n")],
    &[("p.rau", "x = 1\nimportar no_existe\n")],
    &[("p.rau", "importar roto\n\nx = 1\n"), ("roto.rau", "func f(:\n    pasar\n")],
    &[("p.rau", "importar feo\n\nx = 1\n"), ("feo.rau", "const A = \"sin cerrar\n")],
    &[("p.rau", "importar malo\n\nimprimir(malo.f(), \"ñ\")\nw = 1 + \"a\"\n"), ("malo.rau", "# ñandú\nfunc f() -> entero:\n    devolver \"a\"\n")],
    &[("p.rau", "importar otro\n\nfunc tres():\n    pasar\n"), ("otro.rau", "func tres() -> entero:\n    devolver 3\n")],
];

#[test]
fn el_comprobador_en_rau_da_la_misma_hir() {
    let todos: Vec<&str> = CASOS_SEMANTICOS.iter().chain(CASOS_SEMANTICOS_CON_ERROR).copied().collect();
    let (carpeta, casos) = casos_en_archivos("hir", &todos);
    // Cada programa de varios archivos va en su carpeta.
    let con_modulos = CASOS_CON_MODULOS.iter().enumerate().map(|(i, archivos)| {
        for (nombre, texto) in *archivos {
            let ruta = carpeta.join(format!("modulos{i}")).join(nombre);
            std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            std::fs::write(ruta, texto).unwrap();
        }
        carpeta.join(format!("modulos{i}")).join(archivos[0].0)
    });
    let del_repositorio = programas();
    let rutas: Vec<PathBuf> = del_repositorio.iter().cloned().chain(casos).chain(con_modulos).collect();
    let ordenes: Vec<String> = rutas.iter().map(|r| format!("hir {}", r.display())).collect();
    let respuestas = compilador_en_rau(&ordenes);
    let (mut cubiertos, mut modulos_con_error) = (0, 0);
    for (i, (ruta, respuesta)) in rutas.iter().zip(&respuestas).enumerate() {
        let texto = std::fs::read_to_string(ruta).unwrap();
        // Lo que el comprobador en Rau aún no sabe comprobar lo dice; de los casos de aquí lo sabe todo.
        if respuesta.starts_with("pendiente ") {
            assert!(i < del_repositorio.len(), "el comprobador en Rau no cubre este caso ({}): {texto:?}", respuesta.trim());
            continue;
        }
        let esperado = hir_en_rust(ruta);
        comparar("HIR distintas", ruta, &texto, respuesta, &esperado);
        match i.checked_sub(del_repositorio.len()) {
            None => cubiertos += 1,
            Some(caso) if caso >= todos.len() => modulos_con_error += esperado.starts_with("error ") as usize,
            // Los casos prueban el comprobador: se leen bien, y dan error justo los que deben darlo.
            Some(caso) => {
                assert!(rau_sintaxis::analizar(&texto).is_ok(), "este caso no llega al comprobador: {texto:?}");
                assert_eq!(esperado.starts_with("error "), caso >= CASOS_SEMANTICOS.len(), "{texto:?} da:\n{esperado}");
            }
        }
    }
    assert_eq!(modulos_con_error, CASOS_CON_MODULOS.len() - 2, "de los programas con módulos, los dos primeros son correctos");
    // Pasan todos los programas del repositorio. También el propio compilador: el comprobador escrito en Rau se
    // comprueba a sí mismo y saca la misma HIR que el de Rust.
    assert_eq!(cubiertos, del_repositorio.len(), "programas del repositorio que pasan por el comprobador en Rau");
    std::fs::remove_dir_all(carpeta).unwrap();
}

// ---------- WebAssembly ----------

/// Lee un entero sin signo en LEB128 de `b` a partir de `pos`, que avanza.
fn leb(b: &[u8], pos: &mut usize) -> usize {
    let (mut n, mut peso) = (0usize, 0);
    loop {
        let byte = b[*pos];
        *pos += 1;
        n |= ((byte & 0x7f) as usize) << peso;
        peso += 7;
        if byte < 0x80 {
            return n;
        }
    }
}

/// Dónde está el primer byte en el que dos módulos no coinciden: en qué sección y, si es en el código, en qué
/// función, con los bytes de alrededor.
fn primera_diferencia(rau: &[u8], rust: &[u8], funciones: &[String]) -> String {
    let d = rau.iter().zip(rust).position(|(a, b)| a != b).unwrap_or(rau.len().min(rust.len()));
    let mut donde = String::from("la cabecera");
    let mut pos = 8;
    while pos < rust.len() {
        let id = rust[pos];
        pos += 1;
        let tam = leb(rust, &mut pos);
        if d < pos + tam {
            donde = format!("la sección {id} (byte {} de {tam})", d.saturating_sub(pos));
            if id == 10 {
                let mut p = pos;
                let n = leb(rust, &mut p);
                for i in 0..n {
                    let largo = leb(rust, &mut p);
                    if d < p + largo {
                        let nombre = funciones.get(i).map_or("iniciar", String::as_str);
                        donde = format!("la función {i} (`{nombre}`), byte {} de {largo}", d.saturating_sub(p));
                        break;
                    }
                    p += largo;
                }
            }
            break;
        }
        pos += tam;
    }
    let trozo = |b: &[u8]| format!("{:02x?}", &b[d.saturating_sub(12).min(b.len())..(d + 12).min(b.len())]);
    format!("difieren en {donde} (byte {d}; miden {} y {}):\n  Rau:  {}\n  Rust: {}", rau.len(), rust.len(), trozo(rau), trozo(rust))
}

#[test]
fn el_generador_en_rau_da_el_mismo_webassembly() {
    let (carpeta, casos) = casos_en_archivos("wasm", CASOS_SEMANTICOS);
    let con_modulos = CASOS_CON_MODULOS.iter().take(2).enumerate().map(|(i, archivos)| {
        for (nombre, texto) in *archivos {
            let ruta = carpeta.join(format!("modulos{i}")).join(nombre);
            std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            std::fs::write(ruta, texto).unwrap();
        }
        carpeta.join(format!("modulos{i}")).join(archivos[0].0)
    });
    let rutas: Vec<PathBuf> = programas().into_iter().chain(casos).chain(con_modulos).collect();
    let salida = |i: usize| carpeta.join(format!("salida{i}.wasm"));
    let mut ordenes = vec![format!("runtime {}", raiz().join("crates/rau_wasm/runtime/rau_runtime.wasm").display())];
    ordenes.extend(rutas.iter().enumerate().map(|(i, r)| format!("wasm {} {}", r.display(), salida(i).display())));
    let respuestas = compilador_en_rau(&ordenes);
    let mut iguales = 0;
    for (i, ruta) in rutas.iter().enumerate() {
        let respuesta = &respuestas[i + 1];
        // Los programas con errores no se compilan.
        if respuesta.starts_with("pendiente ") || respuesta.starts_with("error ") {
            continue;
        }
        assert_eq!(respuesta, "hecho\n", "{}", ruta.display());
        let carpeta_del_programa = ruta.parent().unwrap();
        let leer = |k: &str| std::fs::read_to_string(carpeta_del_programa.join(k)).ok().map(|t| (k.to_string(), t));
        let clave = ruta.file_name().unwrap().to_str().unwrap();
        let ast = rau_sintaxis::modulos::cargar(clave, clave, std::fs::read_to_string(ruta).unwrap(), &leer).1.unwrap();
        let hir = rau_semantica::comprobar(&ast).unwrap_or_else(|_| panic!("{} tiene errores", ruta.display()));
        let rust = rau_wasm::compilar(&hir).unwrap();
        let rau = std::fs::read(salida(i)).unwrap();
        if rau != rust {
            let funciones: Vec<String> = hir.funciones.iter().map(|f| f.nombre.clone()).collect();
            panic!("los módulos de {} {}", ruta.display(), primera_diferencia(&rau, &rust, &funciones));
        }
        iguales += 1;
    }
    eprintln!("módulos idénticos: {iguales} de {}", rutas.len());
    // Todos menos los que tienen errores (el ejemplo de errores).
    assert!(iguales >= rutas.len() - 2, "solo {iguales} programas de {} se compilan con el generador en Rau", rutas.len());
    std::fs::remove_dir_all(carpeta).unwrap();
}

/// La prueba de que Rau se compila a sí mismo: el compilador, ejecutado con el JIT, se compila a WebAssembly; ese
/// módulo, ejecutado con Node (con el runtime de consola, que le da archivos y entrada), vuelve a compilar el
/// compilador y tiene que salir el mismo módulo, byte a byte. Y, de paso, tiene que contestar lo mismo a todo.
#[test]
fn el_compilador_compilado_por_si_mismo_se_compila_igual() {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    if std::env::var_os("RAU_SIN_WASM").is_some() || Command::new("node").arg("--version").output().is_err() {
        eprintln!("sin Node no se puede ejecutar el compilador compilado a WebAssembly: no se prueba");
        return;
    }
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_arranque_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let runtime = raiz().join("crates/rau_wasm/runtime");
    let ordenes = |modulo: &Path| -> Vec<String> {
        let mut o = vec![
            format!("runtime {}", runtime.join("rau_runtime.wasm").display()),
            format!("wasm {} {}", raiz().join("compilador/rau.rau").display(), modulo.display()),
        ];
        // Y un poco de todo lo demás: tokens, árboles, HIR y errores de los ejemplos.
        for ruta in programas().iter().filter(|r| r.to_string_lossy().contains("ejemplos")) {
            o.extend(["tokens", "arbol", "hir"].map(|que| format!("{que} {}", ruta.display())));
        }
        o
    };
    let (primero, segundo) = (carpeta.join("primero.wasm"), carpeta.join("segundo.wasm"));
    let con_jit = compilador_en_rau(&ordenes(&primero));

    let mut node = Command::new("node")
        .arg("--stack-size=7800")
        .arg(raiz().join("crates/rau_wasm/js/rau.mjs"))
        .arg(&primero)
        .arg(runtime.join("rau_runtime_sistema.wasm"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node");
    let entrada = ordenes(&segundo).join("\n") + "\n";
    // Las órdenes caben en la tubería: se escriben enteras y se cierra la entrada.
    node.stdin.take().unwrap().write_all(entrada.as_bytes()).unwrap();
    let salida = node.wait_with_output().unwrap();
    assert!(salida.status.success(), "el compilador compilado por sí mismo falló:\n{}", String::from_utf8_lossy(&salida.stderr));
    let salida = String::from_utf8(salida.stdout).unwrap();
    let con_wasm: Vec<&str> = salida.split("=== fin\n").collect();
    assert_eq!(con_wasm.len(), con_jit.len() + 1, "una respuesta por orden");
    for (i, (wasm, jit)) in con_wasm.iter().zip(&con_jit).enumerate() {
        assert!(wasm == jit, "la orden {i} no da lo mismo con el compilador compilado a WebAssembly que con el JIT");
    }
    let (primero, segundo) = (std::fs::read(primero).unwrap(), std::fs::read(segundo).unwrap());
    assert!(primero.len() > 500_000, "el compilador ocupa {} bytes", primero.len());
    assert!(primero == segundo, "el compilador compilado por sí mismo no se compila igual: {} y {} bytes", primero.len(), segundo.len());
    std::fs::remove_dir_all(carpeta).unwrap();
}

/// El runtime escrito en Rau, compilado por el compilador escrito en Rau, hace lo mismo que el de Rust: los
/// programas del repositorio y los de `runtime/pruebas` escriben lo mismo, acaban con el mismo error y dejan los
/// mismos objetos vivos. Y el compilador, compilado por sí mismo y ejecutado sobre ese runtime, se vuelve a
/// compilar igual a sí mismo y al runtime.
#[test]
fn el_runtime_en_rau_hace_lo_mismo_que_el_de_rust() {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    if std::env::var_os("RAU_SIN_WASM").is_some() || Command::new("node").arg("--version").output().is_err() {
        eprintln!("sin Node no se pueden ejecutar los programas compilados a WebAssembly: no se prueba");
        return;
    }
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_runtime_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let de_rust = raiz().join("crates/rau_wasm/runtime/rust");
    let (sin_sistema, con_sistema) = (de_rust.join("rau_runtime.wasm"), de_rust.join("rau_runtime_sistema.wasm"));
    let mut fuentes: Vec<PathBuf> = programas().into_iter().filter(|r| !r.to_string_lossy().contains("compilador") && !solo_windows_x64(r)).collect();
    let mut pruebas: Vec<PathBuf> = std::fs::read_dir(raiz().join("runtime/pruebas")).unwrap().map(|e| e.unwrap().path()).collect();
    pruebas.sort();
    assert!(pruebas.len() > 20, "faltan las pruebas del runtime: {}", pruebas.len());
    fuentes.extend(pruebas);

    // Con el compilador en Rau (bajo el JIT): los dos runtimes, el propio compilador y cada programa.
    let en_rau = |nombre: &str| carpeta.join(nombre);
    let ordenes_de_runtimes = |runtime: &Path, sistema: &Path, compilador: &Path| {
        vec![
            format!("runtime {}", con_sistema.display()),
            format!("nucleo {} {}", raiz().join("runtime/runtime_sistema.rau").display(), sistema.display()),
            format!("wasm {} {}", raiz().join("compilador/rau.rau").display(), compilador.display()),
            format!("runtime {}", sin_sistema.display()),
            format!("nucleo {} {}", raiz().join("runtime/runtime.rau").display(), runtime.display()),
        ]
    };
    let mut ordenes = ordenes_de_runtimes(&en_rau("runtime.wasm"), &en_rau("runtime_sistema.wasm"), &en_rau("compilador.wasm"));
    ordenes.extend(fuentes.iter().enumerate().map(|(i, f)| format!("wasm {} {}", f.display(), en_rau(&format!("p{i}.wasm")).display())));
    let respuestas = compilador_en_rau(&ordenes);
    for i in [1, 4] {
        assert_eq!(respuestas[i].trim(), "hecho, faltan 0:", "al runtime en Rau le faltan funciones del de Rust");
    }

    // Los que van con los programas (`crates/rau_wasm/runtime/`) son estos mismos.
    for nombre in ["rau_runtime", "rau_runtime_sistema"] {
        let guardado = std::fs::read(raiz().join("crates/rau_wasm/runtime").join(format!("{nombre}.wasm"))).unwrap();
        let nuevo = std::fs::read(en_rau(&format!("{}.wasm", nombre.trim_start_matches("rau_")))).unwrap();
        assert!(guardado == nuevo, "`{nombre}.wasm` no está al día: vuelve a compilarlo con `herramientas/runtime-rau.sh`");
    }

    // Cada programa que compila (algunos ejemplos tienen errores a propósito), con los dos runtimes.
    let compilados: Vec<usize> = (0..fuentes.len()).filter(|i| respuestas[5 + i].trim() == "hecho").collect();
    assert!(compilados.len() > 50, "se compilaron {} programas", compilados.len());
    let comparacion = Command::new("node")
        .arg("--stack-size=7800")
        .arg(raiz().join("herramientas/comparar_runtimes.mjs"))
        .arg(&sin_sistema)
        .arg(en_rau("runtime.wasm"))
        .args(compilados.iter().map(|i| en_rau(&format!("p{i}.wasm"))))
        .output()
        .expect("node");
    let comparacion = String::from_utf8_lossy(&comparacion.stdout).into_owned() + &String::from_utf8_lossy(&comparacion.stderr);
    let distintos = comparacion.lines().find_map(|l| l.strip_prefix("distintos:")).unwrap_or_else(|| panic!("la comparación falló:\n{comparacion}"));
    let mut distintos: Vec<String> = distintos
        .split_whitespace()
        .map(|p| fuentes[p.trim_start_matches('p').trim_end_matches(".wasm").parse::<usize>().unwrap()].strip_prefix(raiz()).unwrap().to_string_lossy().replace('\\', "/"))
        .collect();
    distintos.sort();
    assert!(distintos.is_empty(), "programas que no hacen lo mismo con el runtime en Rau: {distintos:?}\n{comparacion}");

    // El compilador compilado por sí mismo, sobre el runtime en Rau: vuelve a salir él, y vuelve a salir el runtime.
    let mut node = Command::new("node")
        .arg("--stack-size=7800")
        .arg(raiz().join("crates/rau_wasm/js/rau.mjs"))
        .arg(en_rau("compilador.wasm"))
        .arg(en_rau("runtime_sistema.wasm"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node");
    let entrada = ordenes_de_runtimes(&en_rau("runtime2.wasm"), &en_rau("runtime_sistema2.wasm"), &en_rau("compilador2.wasm")).join("\n") + "\n";
    node.stdin.take().unwrap().write_all(entrada.as_bytes()).unwrap();
    let salida = node.wait_with_output().unwrap();
    assert!(salida.status.success(), "el compilador falló sobre el runtime en Rau:\n{}", String::from_utf8_lossy(&salida.stderr));
    for nombre in ["compilador", "runtime", "runtime_sistema"] {
        let (uno, otro) = (std::fs::read(en_rau(&format!("{nombre}.wasm"))).unwrap(), std::fs::read(en_rau(&format!("{nombre}2.wasm"))).unwrap());
        assert!(uno == otro, "sobre el runtime en Rau, `{nombre}` no se compila igual: {} y {} bytes", uno.len(), otro.len());
    }
    std::fs::remove_dir_all(carpeta).unwrap();
}

/// El código máquina propio (`compilador/nativo.rau`): cada programa del repositorio y de `runtime/pruebas`,
/// traducido a un ejecutable para x86-64 (de Linux, o de Windows si las pruebas corren en Windows; con el runtime
/// escrito en Rau dentro), escribe lo mismo y acaba igual que su WebAssembly en Node con el runtime de Rust.
#[test]
#[cfg(any(all(target_os = "linux", target_arch = "x86_64"), windows))]
fn el_codigo_maquina_propio_hace_lo_mismo_que_webassembly() {
    use std::process::Command;
    if std::env::var_os("RAU_SIN_WASM").is_some() || Command::new("node").arg("--version").output().is_err() {
        eprintln!("sin Node no hay con qué comparar los ejecutables: no se prueba");
        return;
    }
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_nativo_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let runtimes = raiz().join("crates/rau_wasm/runtime");
    let runtime = runtimes.join("rau_runtime.wasm");
    let mut fuentes: Vec<PathBuf> = programas().into_iter().filter(|r| !r.to_string_lossy().contains("compilador") && !solo_windows_x64(r)).collect();
    let mut pruebas: Vec<PathBuf> = std::fs::read_dir(raiz().join("runtime/pruebas")).unwrap().map(|e| e.unwrap().path()).collect();
    pruebas.sort();
    fuentes.extend(pruebas);
    let en = |i: usize, extension: &str| carpeta.join(format!("p{i}{extension}"));
    let exe = std::env::consts::EXE_SUFFIX;

    // Primero a WebAssembly (algunos ejemplos tienen errores a propósito) y después a código máquina.
    let mut ordenes = vec![format!("runtime {}", runtime.display())];
    ordenes.extend(fuentes.iter().enumerate().map(|(i, f)| format!("wasm {} {}", f.display(), en(i, ".wasm").display())));
    let respuestas = compilador_en_rau(&ordenes);
    let compilados: Vec<usize> = (0..fuentes.len()).filter(|i| respuestas[1 + i].trim() == "hecho").collect();
    assert!(compilados.len() > 70, "se compilaron {} programas", compilados.len());
    let ordenes: Vec<String> = compilados.iter().map(|&i| format!("nativo {} {} {}", en(i, ".wasm").display(), runtime.display(), en(i, exe).display())).collect();
    let respuestas = compilador_en_rau(&ordenes);
    let nombre = |i: usize| fuentes[i].strip_prefix(raiz()).unwrap().to_string_lossy().replace('\\', "/");
    // Todos se traducen: también el que usa `esperar`, que en un ejecutable hace el runtime.
    let sin_traducir: Vec<String> = compilados.iter().zip(&respuestas).filter(|(_, r)| r.trim() != "hecho").map(|(&i, _)| nombre(i)).collect();
    assert_eq!(sin_traducir, Vec::<String>::new(), "programas que no se pudieron traducir a código máquina");

    for (&i, _) in compilados.iter().zip(&respuestas).filter(|(_, r)| r.trim() == "hecho") {
        #[cfg(unix)]
        std::fs::set_permissions(en(i, exe), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let nativo = Command::new(en(i, exe)).output().unwrap();
        let en_node = Command::new("node")
            .arg("--stack-size=7800")
            .arg(raiz().join("crates/rau_wasm/js/rau.mjs"))
            .arg(en(i, ".wasm"))
            .arg(runtimes.join("rust/rau_runtime.wasm"))
            .output()
            .unwrap();
        assert!(
            nativo.stdout == en_node.stdout,
            "`{}` no escribe lo mismo como ejecutable ({}) que en WebAssembly:\n--- ejecutable\n{}\n--- WebAssembly\n{}",
            nombre(i),
            nativo.status,
            String::from_utf8_lossy(&nativo.stdout),
            String::from_utf8_lossy(&en_node.stdout)
        );
        assert_eq!(nativo.status.code(), en_node.status.code(), "`{}` no acaba igual", nombre(i));
        // Node dice además en qué bytes del código está el error.
        let error = String::from_utf8_lossy(&en_node.stderr).into_owned();
        let error = error.trim_end().rsplit_once(" (bytes ").map_or(error.trim_end(), |(antes, _)| antes);
        assert_eq!(String::from_utf8_lossy(&nativo.stderr).trim_end(), error, "`{}` no da el mismo error", nombre(i));
    }
    let _ = std::fs::remove_dir_all(carpeta);
}

/// Un ejecutable de Windows x64 llama a funciones de DLL (`externa "kernel32.dll" func ...`, `docs/NATIVO.md`) con la
/// convención de Windows: enteros en rcx, rdx, r8 y r9, decimales en xmm0 a xmm3, del quinto en adelante en la pila
/// tras la sombra, y el resultado en rax o xmm0. En ARM64 y en Linux no se traduce.
#[test]
#[cfg(all(windows, target_arch = "x86_64"))]
fn el_codigo_maquina_llama_a_bibliotecas_de_windows() {
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_bibliotecas_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let fuente = carpeta.join("bibliotecas.rau");
    std::fs::write(
        &fuente,
        "externa \"kernel32.dll\" func GetTickCount64() -> entero\n\
         externa \"kernel32.dll\" func MulDiv(a: entero, b: entero, c: entero) -> entero\n\
         externa \"msvcrt.dll\" func pow(x: decimal, y: decimal) -> decimal\n\
         externa \"kernel32.dll\" func IsBadReadPtr(p: entero, n: entero) -> booleano\n\
         externa \"kernel32.dll\" func CompareStringOrdinal(a: entero, na: entero, b: entero, nb: entero, mayusculas: booleano) -> entero\n\
         externa \"kernel32.dll\" func GetModuleHandleW(nombre: entero) -> entero\n\
         externa \"kernel32.dll\" func GetCurrentProcessId() -> entero\n\
         externa \"kernel32.dll\" func OpenProcess(acceso: entero, heredar: booleano, id: entero) -> entero\n\
         externa \"kernel32.dll\" func CloseHandle(h: entero) -> booleano\n\
         externa \"msvcrt.dll\" func sqrtf(x: f32) -> f32\n\
         externa \"msvcrt.dll\" func powf(x: f32, e: f32) -> f32\n\
         externa \"msvcrt.dll\" func labs(x: i32) -> i32\n\
         externa \"msvcrt.dll\" func _rotl(v: u32, n: i32) -> u32\n\
         externa \"msvcrt.dll\" func _rotr(v: i32, n: i32) -> i32\n\
         t = GetTickCount64()\n\
         x = 1.5\n\
         imprimir(t > 0, MulDiv(10, 6, 4) % 4294967296, MulDiv(-10, 6, 4) % 4294967296, pow(2.0, 10.0), pow(x, 2.0) + x)\n\
         base = GetModuleHandleW(0)\n\
         imprimir(IsBadReadPtr(0, 1), IsBadReadPtr(base, 2), CompareStringOrdinal(base, 1, base, 1, verdadero), CompareStringOrdinal(base, 1, base + 64, 1, falso))\n\
         h = OpenProcess(4096, falso, GetCurrentProcessId())\n\
         imprimir(h != 0, CloseHandle(h), CloseHandle(0))\n\
         imprimir(sqrtf(2), powf(x, 2) + x, labs(-5), _rotl(1, 31), _rotr(1, 1), _rotr(-8, 1))\n",
    )
    .unwrap();
    let runtime = raiz().join("crates/rau_wasm/runtime/rau_runtime.wasm");
    let (wasm, exe) = (carpeta.join("bibliotecas.wasm"), carpeta.join("bibliotecas.exe"));
    let ordenes = [
        format!("runtime {}", runtime.display()),
        format!("wasm {} {}", fuente.display(), wasm.display()),
        format!("nativo {} {} {}", wasm.display(), runtime.display(), exe.display()),
        format!("arm64 {} {} {}", wasm.display(), runtime.display(), carpeta.join("arm64.exe").display()),
    ];
    let respuestas = compilador_en_rau(&ordenes);
    assert_eq!(respuestas[1].trim(), "hecho");
    assert_eq!(respuestas[2].trim(), "hecho");
    assert_eq!(respuestas[3].trim(), "error el programa usa `kernel32.dll`: las funciones de bibliotecas (`externa \"kernel32.dll\" func ...`) solo están en los ejecutables de Windows x64");
    let salida = std::process::Command::new(&exe).output().unwrap();
    assert!(salida.status.success(), "{}", String::from_utf8_lossy(&salida.stderr));
    // MulDiv(-10, 6, 4) = -15, en 32 bits. CompareStringOrdinal (5 argumentos, el quinto en la pila) compara el
    // primer carácter UTF-16 de «MZ» (al principio de la imagen) consigo mismo (2, iguales) y con el de «PE» (3, mayor).
    // Con los tipos de la frontera: sqrtf(2) en 32 bits; labs(-5) recibe un i32; _rotl(1, 31) devuelve un u32 (sin
    // signo) y _rotr, un i32 (con signo): -2147483648 y, de -8 (0xFFFFFFF8), 0x7FFFFFFC.
    assert_eq!(String::from_utf8_lossy(&salida.stdout), "verdadero 15 4294967281 1024.0 3.75\nverdadero falso 2 3\nverdadero verdadero falso\n1.4142135381698608 3.75 5 2147483648 -2147483648 2147483644\n");
    let _ = std::fs::remove_dir_all(carpeta);
}

/// El búfer de `ejemplos/nativo/bufer.rau` (con `rau:memoria`, `docs/NATIVO.md`): enteros de 8, 16, 32 y 64 bits,
/// decimales de 32 bits y textos en UTF-16 y UTF-8, que leen y escriben funciones de kernel32.dll; y su comprobación
/// de que cada escritura cabe.
#[test]
#[cfg(all(windows, target_arch = "x86_64"))]
fn el_codigo_maquina_usa_un_bufer_de_bytes() {
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_bufer_{}", std::process::id()));
    std::fs::create_dir_all(carpeta.join("nativo")).unwrap();
    std::fs::copy(raiz().join("ejemplos/nativo/bufer.rau"), carpeta.join("nativo/bufer.rau")).unwrap();
    let fuente = carpeta.join("prueba.rau");
    std::fs::write(
        &fuente,
        "importar nativo.bufer\n\
         \n\
         externa \"kernel32.dll\" func lstrlenW(t: entero) -> entero\n\
         externa \"kernel32.dll\" func QueryPerformanceFrequency(salida: entero) -> booleano\n\
         externa \"kernel32.dll\" func MultiByteToWideChar(pagina: entero, opciones: entero, origen: entero, n: entero, destino: entero, cabe: entero) -> entero\n\
         \n\
         b = bufer(64)\n\
         poner_u8(b, 0, 200)\n\
         poner_i32(b, 4, -5)\n\
         poner_f32(b, 8, 0.1)\n\
         poner_i64(b, 16, -1234567890123)\n\
         imprimir(leer_u8(b, 0), leer_i32(b, 4), leer_f32(b, 8), leer_i64(b, 16), leer_u8(b, 4), leer_u16(b, 6))\n\
         n = poner_texto_ancho(b, 24, \"ñandú 🐦\")\n\
         imprimir(n, lstrlenW(direccion(b, 24)), leer_u16(b, 24), leer_u16(b, 36), leer_u16(b, 38))\n\
         imprimir(QueryPerformanceFrequency(direccion(b, 0)), leer_i64(b, 0) > 0)\n\
         # Del UTF-8 de `poner_texto` al UTF-16 de Windows, en el mismo búfer.\n\
         m = poner_texto(b, 0, \"año\")\n\
         imprimir(m, MultiByteToWideChar(65001, 0, direccion(b, 0), -1, direccion(b, 8), 8), leer_u16(b, 10), lstrlenW(direccion(b, 8)))\n\
         soltar_bufer(b)\n\
         imprimir(b.dir, b.largo)\n\
         c = bufer(4)\n\
         poner_i32(c, 2, 1)\n",
    )
    .unwrap();
    let runtime = raiz().join("crates/rau_wasm/runtime/rau_runtime.wasm");
    let (wasm, exe) = (carpeta.join("prueba.wasm"), carpeta.join("prueba.exe"));
    let ordenes = [
        format!("runtime {}", runtime.display()),
        format!("wasm {} {}", fuente.display(), wasm.display()),
        format!("nativo {} {} {}", wasm.display(), runtime.display(), exe.display()),
    ];
    let respuestas = compilador_en_rau(&ordenes);
    assert_eq!(respuestas[1].trim(), "hecho");
    assert_eq!(respuestas[2].trim(), "hecho");
    let salida = std::process::Command::new(&exe).output().unwrap();
    // «ñandú 🐦»: 8 unidades de UTF-16 (el pájaro, dos: D83D DC26) más el 0.
    assert_eq!(
        String::from_utf8_lossy(&salida.stdout),
        "200 -5 0.10000000149011612 -1234567890123 251 65535\n18 8 241 55357 56358\nverdadero verdadero\n5 4 241 3\n0 0\n"
    );
    assert_eq!(salida.status.code(), Some(1));
    let error = String::from_utf8_lossy(&salida.stderr);
    assert!(error.contains("búfer: los bytes 2 a 5 no caben en 4"), "{error}");
    let _ = std::fs::remove_dir_all(carpeta);
}

/// Una llamada indirecta (`externa "rau:indirecta" func ...`, `docs/NATIVO.md`): a la dirección que da
/// GetProcAddress, con la convención de Windows x64, igual que la llamada directa. Con enteros de 32 bits, `f32`,
/// decimales y seis argumentos (dos en la pila).
#[test]
#[cfg(all(windows, target_arch = "x86_64"))]
fn el_codigo_maquina_llama_a_una_direccion() {
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_indirecta_{}", std::process::id()));
    std::fs::create_dir_all(carpeta.join("nativo")).unwrap();
    std::fs::copy(raiz().join("ejemplos/nativo/bufer.rau"), carpeta.join("nativo/bufer.rau")).unwrap();
    let fuente = carpeta.join("prueba.rau");
    std::fs::write(
        &fuente,
        "importar nativo.bufer\n\
         \n\
         externa \"kernel32.dll\" func GetModuleHandleA(nombre: entero) -> entero\n\
         externa \"kernel32.dll\" func GetProcAddress(modulo: entero, nombre: entero) -> entero\n\
         externa \"kernel32.dll\" func MulDiv(a: i32, b: i32, c: i32) -> i32\n\
         externa \"kernel32.dll\" func MultiByteToWideChar(pagina: u32, opciones: u32, origen: entero, n: i32, destino: entero, cabe: i32) -> i32\n\
         externa \"msvcrt.dll\" func powf(x: f32, e: f32) -> f32\n\
         externa \"msvcrt.dll\" func pow(x: decimal, e: decimal) -> decimal\n\
         externa \"rau:indirecta\" func llamar_3i(f: entero, a: i32, b: i32, c: i32) -> i32\n\
         externa \"rau:indirecta\" func llamar_ff(f: entero, x: f32, e: f32) -> f32\n\
         externa \"rau:indirecta\" func llamar_dd(f: entero, x: decimal, e: decimal) -> decimal\n\
         externa \"rau:indirecta\" func llamar_6(f: entero, a: u32, b: u32, c: entero, d: i32, e: entero, g: i32) -> i32\n\
         \n\
         b = bufer(128)\n\
         func funcion(b: Bufer, modulo: texto, nombre: texto) -> entero:\n\
         \x20   poner_texto(b, 0, modulo)\n\
         \x20   poner_texto(b, 32, nombre)\n\
         \x20   devolver GetProcAddress(GetModuleHandleA(direccion(b, 0)), direccion(b, 32))\n\
         \n\
         muldiv = funcion(b, \"kernel32.dll\", \"MulDiv\")\n\
         imprimir(muldiv != 0, llamar_3i(muldiv, -10, 6, 4), MulDiv(-10, 6, 4))\n\
         imprimir(llamar_ff(funcion(b, \"msvcrt.dll\", \"powf\"), 1.5, 2), powf(1.5, 2), llamar_dd(funcion(b, \"msvcrt.dll\", \"pow\"), 2, 0.5) == pow(2, 0.5))\n\
         m = funcion(b, \"kernel32.dll\", \"MultiByteToWideChar\")\n\
         poner_texto(b, 0, \"año\")\n\
         imprimir(llamar_6(m, 65001, 0, direccion(b, 0), -1, direccion(b, 64), 8), leer_u16(b, 66), MultiByteToWideChar(65001, 0, direccion(b, 0), -1, direccion(b, 96), 8))\n",
    )
    .unwrap();
    let runtime = raiz().join("crates/rau_wasm/runtime/rau_runtime.wasm");
    let (wasm, exe) = (carpeta.join("prueba.wasm"), carpeta.join("prueba.exe"));
    let ordenes = [
        format!("runtime {}", runtime.display()),
        format!("wasm {} {}", fuente.display(), wasm.display()),
        format!("nativo {} {} {}", wasm.display(), runtime.display(), exe.display()),
    ];
    let respuestas = compilador_en_rau(&ordenes);
    assert_eq!(respuestas[1].trim(), "hecho");
    assert_eq!(respuestas[2].trim(), "hecho");
    let salida = std::process::Command::new(&exe).output().unwrap();
    assert!(salida.status.success(), "{}", String::from_utf8_lossy(&salida.stderr));
    assert_eq!(String::from_utf8_lossy(&salida.stdout), "verdadero -15 -15\n2.25 2.25 verdadero\n4 241 4\n");
    let _ = std::fs::remove_dir_all(carpeta);
}

/// Funciones de Rau que llama una DLL (`retrollamada(f)`, `docs/NATIVO.md`): el orden de qsort de msvcrt.dll, la
/// función de EnumWindows de user32.dll y, a través de `rau:indirecta`, una con seis argumentos (decimales en xmm,
/// dos en la pila) que a su vez llama a una DLL.
#[test]
#[cfg(all(windows, target_arch = "x86_64"))]
fn el_codigo_maquina_da_funciones_a_una_dll() {
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_retrollamada_{}", std::process::id()));
    std::fs::create_dir_all(carpeta.join("nativo")).unwrap();
    std::fs::copy(raiz().join("ejemplos/nativo/bufer.rau"), carpeta.join("nativo/bufer.rau")).unwrap();
    let fuente = carpeta.join("prueba.rau");
    std::fs::write(&fuente, r#"importar nativo.bufer

externa "msvcrt.dll" func qsort(base: entero, n: entero, ancho: entero, comparar: entero)
externa "user32.dll" func EnumWindows(funcion: entero, dato: entero) -> booleano
externa "kernel32.dll" func MulDiv(a: i32, b: i32, c: i32) -> i32
externa "rau:indirecta" func llamar_mezcla(f: entero, a: entero, x: decimal, b: booleano, w: decimal, c: entero, z: decimal) -> decimal

global ventanas = 0
global dato_visto = 0

# El orden de qsort: con la convención de Windows, desde msvcrt.dll.
func comparar(a: entero, b: entero) -> entero:
    devolver leer_i32(Bufer(a, 4), 0) - leer_i32(Bufer(b, 4), 0)

func contar(ventana: entero, dato: entero) -> booleano:
    ventanas += 1
    dato_visto = dato
    devolver ventanas < 3

# Seis argumentos (dos en la pila), decimales en xmm, y una llamada a una DLL dentro.
func mezcla(a: entero, x: decimal, b: booleano, w: decimal, c: entero, z: decimal) -> decimal:
    si b:
        devolver a * x + w * MulDiv(c, 2, 1) + z
    devolver -1.0

b = bufer(40)
numeros = [5, -3, 9, 0, 7, -100, 42, 1, 1, 8]
para i en rango(10):
    poner_i32(b, 4 * i, numeros[i])
qsort(direccion(b, 0), 10, 4, retrollamada(comparar))
ordenados: lista[entero] = []
para i en rango(10):
    agregar(ordenados, leer_i32(b, 4 * i))
imprimir(ordenados)
imprimir(EnumWindows(retrollamada(contar), 77), ventanas, dato_visto)
imprimir(llamar_mezcla(retrollamada(mezcla), 3, 0.5, verdadero, 2.0, 10, 0.25), llamar_mezcla(retrollamada(mezcla), 1, 1, falso, 1, 1, 1), retrollamada(mezcla) == retrollamada(mezcla))
"#).unwrap();
    let runtime = raiz().join("crates/rau_wasm/runtime/rau_runtime.wasm");
    let (wasm, exe) = (carpeta.join("prueba.wasm"), carpeta.join("prueba.exe"));
    let ordenes = [
        format!("runtime {}", runtime.display()),
        format!("wasm {} {}", fuente.display(), wasm.display()),
        format!("nativo {} {} {}", wasm.display(), runtime.display(), exe.display()),
        format!("arm64 {} {} {}", wasm.display(), runtime.display(), carpeta.join("arm64.exe").display()),
    ];
    let respuestas = compilador_en_rau(&ordenes);
    assert_eq!(respuestas[1].trim(), "hecho");
    assert_eq!(respuestas[2].trim(), "hecho");
    assert!(respuestas[3].contains("solo están en los ejecutables de Windows x64"), "{}", respuestas[3]);
    let salida = std::process::Command::new(&exe).output().unwrap();
    assert!(salida.status.success(), "{}", String::from_utf8_lossy(&salida.stderr));
    // EnumWindows para cuando la función devuelve falso (a la tercera ventana) y devuelve falso.
    assert_eq!(String::from_utf8_lossy(&salida.stdout), "[-100, -3, 0, 1, 1, 5, 7, 8, 9, 42]\nfalso 3 77\n41.75 -1.0 verdadero\n");
    let _ = std::fs::remove_dir_all(carpeta);
}

/// Un anfitrión escrito en Rau (`docs/NATIVO.md`): las externas que implementa el programa (`externa func ...:` con
/// cuerpo, también propiedades y `esperar`) y los objetos de una clase de script que crea y avisa (`Clase(yo)`,
/// `avisar`) funcionan en un ejecutable, sin anfitrión de JavaScript. Una externa sin cuerpo que se usa no se puede
/// traducir, y el error lo dice.
#[test]
#[cfg(all(windows, target_arch = "x86_64"))]
fn el_codigo_maquina_usa_un_anfitrion_en_rau() {
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_anfitrion_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let api = "externa tipo Nodo\nexterna tipo Personaje2D extiende Nodo\nexterna evento empieza()\nexterna evento toca(otro: Nodo)\nexterna propiedad Nodo.y: decimal\nexterna func Nodo.mover(este, vx: decimal)\nexterna func Nodo.mover(este, vx: decimal, vy: decimal)\nexterna func nodo(nombre: texto) -> Nodo\nexterna func puntos() -> entero\nexterna func sin_cuerpo() -> entero\n";
    let juego = r#"
clase Jugador extiende Personaje2D:
    n = 0
    cuando empieza():
        mover(1.5)
        yo.y = yo.y + 2.0
        yo.y += 1.0
        n += puntos()
    cuando toca(otro):
        si otro.y > 0.0:
            n += 10
        esperar(0.5)
        n += 100
    cuando toca(otro):
        n += 1000

global ys: lista[decimal] = [0.0, 3.0]
global vx = 0.0

externa func Nodo.mover(este, vx_: decimal):
    vx = vx_
externa func Nodo.y(este) -> decimal:
    devolver ys[entero(este)]
externa func Nodo.y(este, v: decimal):
    ys[entero(este)] = v
externa func nodo(nombre: texto) -> Nodo:
    devolver Nodo(largo(nombre) - 1)
externa func puntos() -> entero:
    devolver 7
externa func esperar(s: decimal):
    imprimir("espera {s}")

j = Jugador(Personaje2D(0))
avisar(j, "empieza")
imprimir(j.n, vx, ys[0])
avisar(j, "toca", nodo("x"))
avisar(j, "toca", nodo("xy"))
imprimir(j.n)
"#;
    std::fs::write(carpeta.join("bien.rau"), format!("{api}{juego}")).unwrap();
    std::fs::write(carpeta.join("mal.rau"), format!("{api}{juego}imprimir(sin_cuerpo())\n")).unwrap();
    // Un error en una función que llama una DLL acaba el programa con su mensaje, también si la llamó una fibra (al
    // volver de ella se cerraría el hilo sin decir nada).
    std::fs::write(carpeta.join("fibra.rau"), r#"externa "kernel32.dll" func ConvertThreadToFiber(dato: entero) -> entero
externa "kernel32.dll" func CreateFiber(pila: entero, inicio: entero, dato: entero) -> entero
externa "kernel32.dll" func SwitchToFiber(fibra: entero)

global principal = 0

func trabajo(dato: entero):
    l = [1, 2]
    imprimir(l[dato])
    SwitchToFiber(principal)

principal = ConvertThreadToFiber(0)
SwitchToFiber(CreateFiber(0, retrollamada(trabajo), 1))
SwitchToFiber(CreateFiber(0, retrollamada(trabajo), 5))
imprimir("no llega")
"#).unwrap();
    let runtime = raiz().join("crates/rau_wasm/runtime/rau_runtime.wasm");
    let en = |n: &str| carpeta.join(n).display().to_string();
    let ordenes = [
        format!("runtime {}", runtime.display()),
        format!("wasm {} {}", en("bien.rau"), en("bien.wasm")),
        format!("nativo {} {} {}", en("bien.wasm"), runtime.display(), en("bien.exe")),
        format!("wasm {} {}", en("mal.rau"), en("mal.wasm")),
        format!("nativo {} {} {}", en("mal.wasm"), runtime.display(), en("mal.exe")),
        format!("wasm {} {}", en("fibra.rau"), en("fibra.wasm")),
        format!("nativo {} {} {}", en("fibra.wasm"), runtime.display(), en("fibra.exe")),
    ];
    let respuestas = compilador_en_rau(&ordenes);
    assert_eq!(respuestas[1].trim(), "hecho");
    assert_eq!(respuestas[2].trim(), "hecho");
    assert!(respuestas[4].contains("pide `sin_cuerpo` al anfitrión") && respuestas[4].contains("impleméntala en Rau"), "{}", respuestas[4]);
    let salida = std::process::Command::new(en("bien.exe")).output().unwrap();
    assert!(salida.status.success(), "{}", String::from_utf8_lossy(&salida.stderr));
    // `toca` con el nodo 0 (y = 3) y con el 1 (y = 3): 7 + 2 × (10 + 100 + 1000).
    assert_eq!(String::from_utf8_lossy(&salida.stdout), "7 1.5 3.0\nespera 0.5\nespera 0.5\n2227\n");
    assert_eq!((respuestas[5].trim(), respuestas[6].trim()), ("hecho", "hecho"));
    let salida = std::process::Command::new(en("fibra.exe")).output().unwrap();
    assert_eq!(salida.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&salida.stdout), "2\n");
    assert!(String::from_utf8_lossy(&salida.stderr).contains("índice 5 fuera de rango"), "{}", String::from_utf8_lossy(&salida.stderr));
    let _ = std::fs::remove_dir_all(carpeta);
}

/// El código máquina propio para ARM64 (`compilador/arm64.rau`): lo mismo, con ejecutables de Windows ARM64. Solo
/// donde se pueden ejecutar (si no, avisa y no prueba nada). Cada programa del repositorio y de `runtime/pruebas`,
/// traducido a un ejecutable para x86-64 (de Linux, o de Windows si las pruebas corren en Windows; con el runtime
/// escrito en Rau dentro), escribe lo mismo y acaba igual que su WebAssembly en Node con el runtime de Rust.
#[test]
#[cfg(windows)]
fn el_codigo_arm64_hace_lo_mismo_que_webassembly() {
    use std::process::Command;
    if std::env::var_os("RAU_SIN_WASM").is_some() || Command::new("node").arg("--version").output().is_err() {
        eprintln!("sin Node no hay con qué comparar los ejecutables: no se prueba");
        return;
    }
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_arm64_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let runtimes = raiz().join("crates/rau_wasm/runtime");
    let runtime = runtimes.join("rau_runtime.wasm");
    let mut fuentes: Vec<PathBuf> = programas().into_iter().filter(|r| !r.to_string_lossy().contains("compilador") && !solo_windows_x64(r)).collect();
    let mut pruebas: Vec<PathBuf> = std::fs::read_dir(raiz().join("runtime/pruebas")).unwrap().map(|e| e.unwrap().path()).collect();
    pruebas.sort();
    fuentes.extend(pruebas);
    let en = |i: usize, extension: &str| carpeta.join(format!("p{i}{extension}"));
    let exe = std::env::consts::EXE_SUFFIX;

    // Primero a WebAssembly (algunos ejemplos tienen errores a propósito) y después a código máquina.
    let mut ordenes = vec![format!("runtime {}", runtime.display())];
    ordenes.extend(fuentes.iter().enumerate().map(|(i, f)| format!("wasm {} {}", f.display(), en(i, ".wasm").display())));
    let respuestas = compilador_en_rau(&ordenes);
    let compilados: Vec<usize> = (0..fuentes.len()).filter(|i| respuestas[1 + i].trim() == "hecho").collect();
    assert!(compilados.len() > 70, "se compilaron {} programas", compilados.len());
    let ordenes: Vec<String> = compilados.iter().map(|&i| format!("arm64 {} {} {}", en(i, ".wasm").display(), runtime.display(), en(i, exe).display())).collect();
    let respuestas = compilador_en_rau(&ordenes);
    let nombre = |i: usize| fuentes[i].strip_prefix(raiz()).unwrap().to_string_lossy().replace('\\', "/");
    // Lo único que no se traduce: un programa que usa `esperar`, que es del anfitrión.
    let sin_traducir: Vec<String> = compilados.iter().zip(&respuestas).filter(|(_, r)| r.trim() != "hecho").map(|(&i, _)| nombre(i)).collect();
    assert_eq!(sin_traducir, ["ejemplos/biblioteca.rau"], "programas que no se pudieron traducir a código máquina");

    for (&i, _) in compilados.iter().zip(&respuestas).filter(|(_, r)| r.trim() == "hecho") {
        #[cfg(unix)]
        std::fs::set_permissions(en(i, exe), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let nativo = match Command::new(en(i, exe)).output() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("este equipo no ejecuta código ARM64 ({e}): no se prueba");
                return;
            }
        };
        let en_node = Command::new("node")
            .arg("--stack-size=7800")
            .arg(raiz().join("crates/rau_wasm/js/rau.mjs"))
            .arg(en(i, ".wasm"))
            .arg(runtimes.join("rust/rau_runtime.wasm"))
            .output()
            .unwrap();
        assert!(
            nativo.stdout == en_node.stdout,
            "`{}` no escribe lo mismo como ejecutable ({}) que en WebAssembly:\n--- ejecutable\n{}\n--- WebAssembly\n{}",
            nombre(i),
            nativo.status,
            String::from_utf8_lossy(&nativo.stdout),
            String::from_utf8_lossy(&en_node.stdout)
        );
        assert_eq!(nativo.status.code(), en_node.status.code(), "`{}` no acaba igual", nombre(i));
        // Node dice además en qué bytes del código está el error.
        let error = String::from_utf8_lossy(&en_node.stderr).into_owned();
        let error = error.trim_end().rsplit_once(" (bytes ").map_or(error.trim_end(), |(antes, _)| antes);
        assert_eq!(String::from_utf8_lossy(&nativo.stderr).trim_end(), error, "`{}` no da el mismo error", nombre(i));
    }
    let _ = std::fs::remove_dir_all(carpeta);
}

/// El compilador, traducido a código máquina por sí mismo (con el runtime de consola dentro, que lee y escribe
/// archivos con llamadas al sistema), hace lo mismo que con el JIT: compila el compilador y los runtimes igual byte a
/// byte, y vuelve a traducirse a sí mismo a código máquina igual (punto fijo).
#[test]
#[cfg(any(all(target_os = "linux", target_arch = "x86_64"), windows))]
fn el_compilador_en_codigo_maquina_se_compila_igual() {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_compilador_nativo_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let runtimes = raiz().join("crates/rau_wasm/runtime");
    let en = |nombre: &str| carpeta.join(nombre);
    let ordenes = |prefijo: &str| {
        vec![
            format!("runtime {}", runtimes.join("rau_runtime_sistema.wasm").display()),
            format!("wasm {} {}", raiz().join("compilador/rau.rau").display(), en(&format!("{prefijo}rau.wasm")).display()),
            format!("nucleo {} {}", raiz().join("runtime/runtime_sistema.rau").display(), en(&format!("{prefijo}rt_sistema.wasm")).display()),
            format!("nativo {} {} {}", en(&format!("{prefijo}rau.wasm")).display(), runtimes.join("rau_runtime_sistema.wasm").display(), en(&format!("{prefijo}rau{}", std::env::consts::EXE_SUFFIX)).display()),
            format!("tokens {}", raiz().join("ejemplos/hola.rau").display()),
            format!("hir {}", raiz().join("ejemplos/estructuras.rau").display()),
        ]
    };
    // Primero, con el JIT: el compilador a WebAssembly y a código máquina.
    let con_jit = compilador_en_rau(&ordenes("jit_"));
    let ejecutable = format!("rau{}", std::env::consts::EXE_SUFFIX);
    #[cfg(unix)]
    std::fs::set_permissions(en("jit_rau"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // Después, ese ejecutable hace lo mismo.
    let mut nativo = Command::new(en(&format!("jit_{ejecutable}"))).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let entrada = ordenes("nat_").join("\n") + "\n";
    nativo.stdin.take().unwrap().write_all(entrada.as_bytes()).unwrap();
    let salida = nativo.wait_with_output().unwrap();
    assert!(salida.status.success(), "el compilador en código máquina falló ({}):\n{}", salida.status, String::from_utf8_lossy(&salida.stderr));
    let salida = String::from_utf8(salida.stdout).unwrap();
    let con_nativo: Vec<&str> = salida.split("=== fin\n").collect();
    assert_eq!(con_nativo.len(), con_jit.len() + 1, "una respuesta por orden");
    for (i, (a, b)) in con_nativo.iter().zip(&con_jit).enumerate() {
        assert!(a == b, "la orden {i} no da lo mismo con el compilador en código máquina que con el JIT");
    }
    for nombre in ["rau.wasm", "rt_sistema.wasm", &ejecutable] {
        let (a, b) = (std::fs::read(en(&format!("jit_{nombre}"))).unwrap(), std::fs::read(en(&format!("nat_{nombre}"))).unwrap());
        assert!(a == b, "`{nombre}` no sale igual con el compilador en código máquina: {} y {} bytes", a.len(), b.len());
    }
    assert!(std::fs::read(en("jit_rt_sistema.wasm")).unwrap() == std::fs::read(runtimes.join("rau_runtime_sistema.wasm")).unwrap());
    // (En Windows el antivirus puede tener abierto un .exe recién escrito: si no se puede borrar, se queda.)
    let _ = std::fs::remove_dir_all(carpeta);
}

/// Lo mismo con ARM64 (`compilador/arm64.rau`), donde se puede ejecutar. El compilador, traducido a código máquina por sí mismo (con el runtime de consola dentro, que lee y escribe
/// archivos con llamadas al sistema), hace lo mismo que con el JIT: compila el compilador y los runtimes igual byte a
/// byte, y vuelve a traducirse a sí mismo a código máquina igual (punto fijo).
#[test]
#[cfg(windows)]
fn el_compilador_en_arm64_se_compila_igual() {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let carpeta = std::env::temp_dir().join(format!("rau_autoalojado_compilador_arm64_{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let runtimes = raiz().join("crates/rau_wasm/runtime");
    let en = |nombre: &str| carpeta.join(nombre);
    let ordenes = |prefijo: &str| {
        vec![
            format!("runtime {}", runtimes.join("rau_runtime_sistema.wasm").display()),
            format!("wasm {} {}", raiz().join("compilador/rau.rau").display(), en(&format!("{prefijo}rau.wasm")).display()),
            format!("nucleo {} {}", raiz().join("runtime/runtime_sistema.rau").display(), en(&format!("{prefijo}rt_sistema.wasm")).display()),
            format!("arm64 {} {} {}", en(&format!("{prefijo}rau.wasm")).display(), runtimes.join("rau_runtime_sistema.wasm").display(), en(&format!("{prefijo}rau{}", std::env::consts::EXE_SUFFIX)).display()),
            format!("tokens {}", raiz().join("ejemplos/hola.rau").display()),
            format!("hir {}", raiz().join("ejemplos/estructuras.rau").display()),
        ]
    };
    // Primero, con el JIT: el compilador a WebAssembly y a código máquina.
    let con_jit = compilador_en_rau(&ordenes("jit_"));
    let ejecutable = format!("rau{}", std::env::consts::EXE_SUFFIX);
    #[cfg(unix)]
    std::fs::set_permissions(en("jit_rau"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // Después, ese ejecutable hace lo mismo.
    let mut nativo = match Command::new(en(&format!("jit_{ejecutable}"))).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(n) => n,
        Err(e) => {
            eprintln!("este equipo no ejecuta código ARM64 ({e}): no se prueba");
            return;
        }
    };
    let entrada = ordenes("nat_").join("\n") + "\n";
    nativo.stdin.take().unwrap().write_all(entrada.as_bytes()).unwrap();
    let salida = nativo.wait_with_output().unwrap();
    assert!(salida.status.success(), "el compilador en código máquina falló ({}):\n{}", salida.status, String::from_utf8_lossy(&salida.stderr));
    let salida = String::from_utf8(salida.stdout).unwrap();
    let con_nativo: Vec<&str> = salida.split("=== fin\n").collect();
    assert_eq!(con_nativo.len(), con_jit.len() + 1, "una respuesta por orden");
    for (i, (a, b)) in con_nativo.iter().zip(&con_jit).enumerate() {
        assert!(a == b, "la orden {i} no da lo mismo con el compilador en código máquina que con el JIT");
    }
    for nombre in ["rau.wasm", "rt_sistema.wasm", &ejecutable] {
        let (a, b) = (std::fs::read(en(&format!("jit_{nombre}"))).unwrap(), std::fs::read(en(&format!("nat_{nombre}"))).unwrap());
        assert!(a == b, "`{nombre}` no sale igual con el compilador en código máquina: {} y {} bytes", a.len(), b.len());
    }
    assert!(std::fs::read(en("jit_rt_sistema.wasm")).unwrap() == std::fs::read(runtimes.join("rau_runtime_sistema.wasm")).unwrap());
    // (En Windows el antivirus puede tener abierto un .exe recién escrito: si no se puede borrar, se queda.)
    let _ = std::fs::remove_dir_all(carpeta);
}

#[test]
fn el_optimizador_en_rau_da_la_misma_hir() {
    let (carpeta, casos) = casos_en_archivos("optimizar", CASOS_SEMANTICOS);
    let con_modulos = CASOS_CON_MODULOS.iter().take(2).enumerate().map(|(i, archivos)| {
        for (nombre, texto) in *archivos {
            let ruta = carpeta.join(format!("modulos{i}")).join(nombre);
            std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            std::fs::write(ruta, texto).unwrap();
        }
        carpeta.join(format!("modulos{i}")).join(archivos[0].0)
    });
    let rutas: Vec<PathBuf> = programas().into_iter().chain(casos).chain(con_modulos).collect();
    let ordenes: Vec<String> = rutas.iter().map(|r| format!("hiro {}", r.display())).collect();
    let respuestas = compilador_en_rau(&ordenes);
    let mut iguales = 0;
    for (ruta, respuesta) in rutas.iter().zip(&respuestas) {
        if respuesta.starts_with("pendiente ") {
            continue;
        }
        let texto = std::fs::read_to_string(ruta).unwrap();
        comparar("HIR optimizadas distintas", ruta, &texto, respuesta, &hir_de(ruta, true));
        iguales += 1;
    }
    assert_eq!(iguales, rutas.len(), "programas que pasan por el optimizador en Rau");
    std::fs::remove_dir_all(carpeta).unwrap();
}
