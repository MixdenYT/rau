//! Compila un programa de Rau (su HIR) a un módulo de WebAssembly.
//!
//! El módulo no lleva el runtime dentro. Lo importa del runtime de Rau compilado para `wasm32`
//! (`rau_runtime.wasm`, ver `herramientas/runtime-wasm.sh`), igual que el JIT llama a esas funciones por su
//! dirección:
//!
//! - la memoria y las funciones `rau_*` llegan del módulo `rau`;
//! - el programa exporta `iniciar(ctx)`, que crea los literales de texto y los descriptores, y `principal(ctx)`,
//!   que ejecuta el código de nivel superior.
//!
//! El cargador `js/rau.mjs` monta las dos piezas en el navegador, Node o Electron.
//!
//! La traducción sigue a la del JIT (`rau_interprete/src/jit.rs`) paso a paso:
//! - los mismos valores (enteros, punteros y la «forma cruda» de 64 bits al cruzar funciones);
//! - el mismo conteo de referencias;
//! - las mismas comprobaciones (desbordamiento, división entre cero, índices, recursión), con su posición.
//!
//! Las pruebas comparan las dos salidas en los mismos programas.

use rau_runtime::soporte::{self, Fallo, ERROR_CON_MENSAJE};
use rau_runtime::LIMITE_RECURSION;
use rau_semantica::hir::{Arit, Cmp, Expr, Funcion, Lib, Mat, Op, Pos, Programa, Sent};
use rau_semantica::tipos::Tipo;
use std::collections::HashMap;
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, DataCountSection, DataSection, EntityType, ExportKind, ExportSection, Function,
    FunctionSection, GlobalSection, GlobalType, ImportSection, Instruction as I, MemArg, MemoryType, Module, TypeSection,
    ValType,
};

/// El runtime compilado para `wasm32`: hay que darlo junto a cada programa.
/// El runtime que va con cada programa: el escrito en Rau (`runtime/`), compilado con `herramientas/runtime-rau.sh`.
pub const RUNTIME: &[u8] = include_bytes!("../runtime/rau_runtime.wasm");
/// El cargador para JavaScript (navegador, Node o Electron).
pub const CARGADOR: &str = include_str!("../js/rau.mjs");

// Disposición de memoria del runtime en `wasm32` (punteros de 4 bytes). El cargador la comprueba al arrancar
// con `rau_wasm_disposicion` y no ejecuta nada si no coincide.
const OFF_LEN: u64 = 4;
const OFF_CAP: u64 = 8;
const OFF_DATOS: u64 = 12;
const OFF_CAMPOS: u64 = 8;
/// La cuenta de referencias (un `usize`: 4 bytes) va al principio de textos, listas, diccionarios y objetos.
const OFF_RC: u64 = soporte::OFF_RC as u64;
/// `OFF_LEN | OFF_CAP << 8 | OFF_DATOS << 16 | OFF_CAMPOS << 24`, igual que `rau_wasm_disposicion`.
pub const DISPOSICION: u32 = 4 | 8 << 8 | 12 << 16 | 8 << 24;

// Campos del contexto (`soporte::Ctx`, `repr(C)` con campos de 64 bits).
const CTX_ERROR: u64 = 0;
const CTX_PROF: u64 = 8;
const CTX_POS: u64 = 16;
const CTX_VACIA: u64 = 24;

const _: () = assert!(ERROR_CON_MENSAJE == 5);

fn mem(offset: u64, align: u32) -> MemArg {
    MemArg { offset, align, target: wasm_encoder::MemArgTarget::Memory(0), ordering: None }
}

/// Tipo de WebAssembly con el que vive un valor de Rau en una variable: los decimales en `f64`, los booleanos en
/// `i32` y el resto (enteros y punteros) en `i64`, como en el JIT.
fn tipo_w(t: Tipo) -> ValType {
    match t {
        Tipo::Decimal => ValType::F64,
        Tipo::Booleano => ValType::I32,
        _ => ValType::I64,
    }
}

/// Clase de ranura de un tipo (como `clase` en el JIT), salvo las enumeraciones, cuya clase es la dirección de su
/// descriptor y solo se conoce al ejecutar (ver `Funcion::clase`).
fn clase_fija(t: Tipo) -> i64 {
    match t {
        Tipo::Decimal => soporte::ELEM_DECIMAL,
        Tipo::Texto => soporte::ELEM_TEXTO,
        Tipo::Booleano => soporte::ELEM_BOOLEANO,
        Tipo::Estructura(_) => soporte::ELEM_ESTRUCTURA,
        t if t.es_lista() => soporte::ELEM_LISTA,
        Tipo::Diccionario(_) => soporte::ELEM_DICCIONARIO,
        _ => soporte::ELEM_ENTERO,
    }
}

/// Una función exportada por el runtime: su índice entre las importaciones del programa y su firma.
struct FnRt {
    indice: u32,
    params: Vec<ValType>,
    resultado: Option<ValType>,
}

/// Una función exportada por el runtime: nombre, parámetros y resultado.
type ExportadaRt = (String, Vec<ValType>, Option<ValType>);

/// Lee las funciones `rau_*` que exporta el runtime, con sus firmas.
fn funciones_runtime(runtime: &[u8]) -> Result<Vec<ExportadaRt>, String> {
    use wasmparser::{Parser, Payload, TypeRef};
    let a_val = |t: wasmparser::ValType| match t {
        wasmparser::ValType::I32 => Ok(ValType::I32),
        wasmparser::ValType::I64 => Ok(ValType::I64),
        wasmparser::ValType::F64 => Ok(ValType::F64),
        wasmparser::ValType::F32 => Ok(ValType::F32),
        otro => Err(format!("el runtime usa un tipo inesperado: {otro:?}")),
    };
    let (mut tipos, mut funcs, mut exportadas) = (Vec::new(), Vec::new(), Vec::new());
    let mut importadas = 0u32;
    for carga in Parser::new(0).parse_all(runtime) {
        match carga.map_err(|e| e.to_string())? {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    let f = t.map_err(|e| e.to_string())?;
                    let params = f.params().iter().map(|p| a_val(*p)).collect::<Result<Vec<_>, _>>()?;
                    let res = f.results().iter().map(|p| a_val(*p)).collect::<Result<Vec<_>, _>>()?;
                    tipos.push((params, res.first().copied()));
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    if matches!(i.map_err(|e| e.to_string())?.ty, TypeRef::Func(_)) {
                        importadas += 1;
                    }
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    funcs.push(f.map_err(|e| e.to_string())?);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.map_err(|e| e.to_string())?;
                    if e.kind == wasmparser::ExternalKind::Func && e.name.starts_with("rau_") {
                        exportadas.push((e.name.to_string(), e.index));
                    }
                }
            }
            _ => {}
        }
    }
    exportadas.sort();
    exportadas.into_iter().map(|(nombre, i)| {
        let t = funcs.get((i - importadas) as usize).ok_or("índice de función del runtime fuera de rango")?;
        let (p, r) = tipos[*t as usize].clone();
        Ok((nombre, p, r))
    }).collect()
}

/// Las integradas que no pueden funcionar en WebAssembly porque necesitan el sistema: archivos, red, variables
/// de entorno, leer del teclado y `esperar` (un programa de WebAssembly no puede pararse). Se compilan igual,
/// pero al ejecutarse fallan con un error que lo explica (o, `http_*` y `entorno`, devuelven un texto vacío).
pub fn integradas_del_sistema(p: &Programa) -> Vec<&'static str> {
    fn en_expr(e: &Expr, v: &mut Vec<&'static str>) {
        let mut hijos: Vec<&Expr> = Vec::new();
        match e {
            Expr::Lib(l, args, ..) => {
                let n = match l {
                    Lib::LeerArchivo => "leer_archivo",
                    Lib::EscribirArchivo => "escribir_archivo",
                    Lib::AgregarArchivo => "agregar_archivo",
                    Lib::ExisteArchivo => "existe_archivo",
                    Lib::TamanoArchivo => "tamano_archivo",
                    Lib::ModificadoArchivo => "modificado_archivo",
                    Lib::LeerBytes => "leer_bytes",
                    Lib::EscribirBytes => "escribir_bytes",
                    Lib::Esperar => "esperar",
                    Lib::Entorno => "entorno",
                    Lib::EjecutarPrograma => "ejecutar_programa",
                    Lib::CrearCarpeta => "crear_carpeta",
                    Lib::BorrarArchivo => "borrar_archivo",
                    Lib::LeerEntrada => "leer_entrada",
                    Lib::HttpObtener => "http_obtener",
                    Lib::HttpPedir => "http_pedir",
                    Lib::TcpEscuchar | Lib::TcpPuerto | Lib::TcpAceptar | Lib::TcpEsperar | Lib::TcpLeer | Lib::TcpEnviar
                    | Lib::TcpEnviarArchivo | Lib::TcpEnviarArchivoGzip | Lib::TcpCerrar => "tcp_*",
                    _ => "",
                };
                if !n.is_empty() && !v.contains(&n) {
                    v.push(n);
                }
                hijos.extend(args);
            }
            Expr::Leer(m, _) => {
                if !v.contains(&"leer") {
                    v.push("leer");
                }
                hijos.push(m);
            }
            Expr::Llamar(_, xs) | Expr::Imprimir(xs) | Expr::Lista(xs, _) | Expr::Mat(_, xs, _) | Expr::Nueva(_, xs, _) | Expr::Externa(_, xs, ..) => hijos.extend(xs),
            Expr::Dic(pares, _) => hijos.extend(pares.iter().flat_map(|(a, b)| [a, b])),
            Expr::Indice(a, b, ..) | Expr::Agregar(a, b) | Expr::Extender(a, b) | Expr::Binaria(_, a, b, _) | Expr::Y(a, b) | Expr::O(a, b) => {
                hijos.push(a);
                hijos.push(b);
            }
            Expr::Largo(a) | Expr::Campo(a, ..) | Expr::ATexto(a) | Expr::EnumATexto(a, _) | Expr::AEntero(a, ..) | Expr::ADecimal(a, ..)
            | Expr::NegEntero(a, _) | Expr::NegDecimal(a) | Expr::No(a) => hijos.push(a),
            Expr::Entero(_) | Expr::Decimal(_) | Expr::Texto(_) | Expr::Bool(_) | Expr::Local(_) | Expr::Global(..) => {}
        }
        for h in hijos {
            en_expr(h, v);
        }
    }
    fn en_sent(s: &Sent, v: &mut Vec<&'static str>) {
        match s {
            Sent::Asignar(_, e) | Sent::AsignarGlobal(_, _, e, _) | Sent::Expr(e) | Sent::Devolver(Some(e)) => en_expr(e, v),
            Sent::Si(c, a, b) => {
                en_expr(c, v);
                a.iter().chain(b).for_each(|s| en_sent(s, v));
            }
            Sent::Mientras(c, b) => {
                en_expr(c, v);
                b.iter().for_each(|s| en_sent(s, v));
            }
            Sent::ParaRango { desde, hasta, cuerpo, .. } | Sent::Paralelo { desde, hasta, cuerpo, .. } => {
                en_expr(desde, v);
                en_expr(hasta, v);
                cuerpo.iter().for_each(|s| en_sent(s, v));
            }
            Sent::ParaLista { cuerpo, .. } | Sent::Bloque(cuerpo) => cuerpo.iter().for_each(|s| en_sent(s, v)),
            Sent::AsignarCampo { objeto, valor, .. } => {
                en_expr(objeto, v);
                en_expr(valor, v);
            }
            Sent::AsignarIndice { lista, indice, valor, .. } => {
                en_expr(lista, v);
                en_expr(indice, v);
                en_expr(valor, v);
            }
            Sent::SoltarGlobal(..) | Sent::Devolver(None) | Sent::Romper | Sent::Continuar => {}
        }
    }
    let mut v = Vec::new();
    for f in &p.funciones {
        f.cuerpo.iter().for_each(|s| en_sent(s, &mut v));
    }
    v
}

/// Estado del módulo mientras se generan las funciones.
struct Emisor<'a> {
    p: &'a Programa,
    rt: HashMap<String, FnRt>,
    /// Índice de la primera función del programa (después de las importadas).
    base_funciones: u32,
    tipos: TypeSection,
    firmas: HashMap<(Vec<ValType>, Vec<ValType>), u32>,
    /// Segmentos de datos pasivos: textos y nombres que `iniciar` copia a la memoria.
    datos: Vec<Vec<u8>>,
    /// Literales de texto: su segmento y su global.
    literales: HashMap<String, (u32, u32)>,
    /// Globales del módulo: las del programa (`global`), los descriptores y los literales.
    globales: Vec<ValType>,
    desc_estructuras: Vec<u32>,
    desc_enums: Vec<u32>,
    /// Función importada del anfitrión para cada externa del programa, y la de `esperar` si se usa.
    anfitrion: Vec<u32>,
    esperar: Option<u32>,
    /// Global con el contexto, para las funciones que el anfitrión llama directamente (las de las clases).
    ctx: u32,
    /// De cada función, si puede quitar elementos de una lista o de un diccionario (ver `variables_prestadas`).
    quitan: Vec<bool>,
    /// De cada función, cuáles de sus parámetros son prestados (ver `parametros_prestados`).
    prestados: Vec<Vec<bool>>,
    /// De cada función, si puede cambiar un campo contado de un objeto (ver `funciones_que_cambian`).
    cambian: Vec<bool>,
}

/// Cómo cruza un valor de Rau la frontera con el anfitrión: `f64` los decimales, `i64` los enteros e `i32` el resto
/// (booleanos, objetos externos y punteros). `None` es `nada`.
fn tipo_frontera(t: Tipo) -> Option<ValType> {
    match t {
        Tipo::Nada => None,
        Tipo::Decimal => Some(ValType::F64),
        Tipo::Entero | Tipo::Enumeracion(_) => Some(ValType::I64),
        _ => Some(ValType::I32),
    }
}

/// Cómo cruza a una externa un valor de tipo `t` declarado con el tipo de la frontera `f` (`f32`, `i32`, `u32` o "").
fn tipo_cruce(t: Tipo, f: &str) -> Option<ValType> {
    match f {
        "f32" => Some(ValType::F32),
        "i32" | "u32" => Some(ValType::I32),
        _ => tipo_frontera(t),
    }
}

/// Texto para JSON (comillas y barras escapadas).
fn json_texto(s: &str) -> String {
    let mut r = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => r.push_str("\\\""),
            '\\' => r.push_str("\\\\"),
            '\n' => r.push_str("\\n"),
            c if (c as u32) < 0x20 => r.push_str(&format!("\\u{:04x}", c as u32)),
            c => r.push(c),
        }
    }
    r.push('"');
    r
}

/// Índices de las funciones que pueden llegar a llamar a `esperar` (directamente o a través de otras).
fn funciones_que_esperan(p: &Programa) -> Vec<bool> {
    fn mira(e: &Expr, llama: &mut Vec<u32>, espera: &mut bool) {
        let mut hijos: Vec<&Expr> = Vec::new();
        match e {
            Expr::Lib(Lib::Esperar, xs, ..) => {
                *espera = true;
                hijos.extend(xs);
            }
            Expr::Llamar(f, xs) => {
                llama.push(*f);
                hijos.extend(xs);
            }
            Expr::Lib(_, xs, ..) | Expr::Externa(_, xs, ..) | Expr::Imprimir(xs) | Expr::Lista(xs, _) | Expr::Mat(_, xs, _) | Expr::Nueva(_, xs, _) => hijos.extend(xs),
            Expr::Dic(pares, _) => hijos.extend(pares.iter().flat_map(|(a, b)| [a, b])),
            Expr::Indice(a, b, ..) | Expr::Agregar(a, b) | Expr::Extender(a, b) | Expr::Binaria(_, a, b, _) | Expr::Y(a, b) | Expr::O(a, b) => {
                hijos.push(a);
                hijos.push(b);
            }
            Expr::Largo(a) | Expr::Campo(a, ..) | Expr::ATexto(a) | Expr::EnumATexto(a, _) | Expr::AEntero(a, ..) | Expr::ADecimal(a, ..)
            | Expr::NegEntero(a, _) | Expr::NegDecimal(a) | Expr::No(a) | Expr::Leer(a, _) => hijos.push(a),
            Expr::Entero(_) | Expr::Decimal(_) | Expr::Texto(_) | Expr::Bool(_) | Expr::Local(_) | Expr::Global(..) => {}
        }
        for h in hijos {
            mira(h, llama, espera);
        }
    }
    fn sent(s: &Sent, llama: &mut Vec<u32>, espera: &mut bool) {
        let mut m = |e: &Expr| mira(e, llama, espera);
        match s {
            Sent::Asignar(_, e) | Sent::AsignarGlobal(_, _, e, _) | Sent::Expr(e) | Sent::Devolver(Some(e)) => m(e),
            Sent::AsignarCampo { objeto, valor, .. } => {
                m(objeto);
                m(valor);
            }
            Sent::AsignarIndice { lista, indice, valor, .. } => {
                m(lista);
                m(indice);
                m(valor);
            }
            Sent::Si(c, a, b) => {
                m(c);
                for s in a.iter().chain(b) {
                    sent(s, llama, espera);
                }
            }
            Sent::Mientras(c, b) => {
                m(c);
                for s in b {
                    sent(s, llama, espera);
                }
            }
            Sent::ParaRango { desde, hasta, cuerpo, .. } | Sent::Paralelo { desde, hasta, cuerpo, .. } => {
                m(desde);
                m(hasta);
                for s in cuerpo {
                    sent(s, llama, espera);
                }
            }
            Sent::ParaLista { cuerpo, .. } | Sent::Bloque(cuerpo) => {
                for s in cuerpo {
                    sent(s, llama, espera);
                }
            }
            Sent::SoltarGlobal(..) | Sent::Devolver(None) | Sent::Romper | Sent::Continuar => {}
        }
    }
    let mut llamadas = Vec::new();
    let mut espera = Vec::new();
    for f in &p.funciones {
        let (mut l, mut e) = (Vec::new(), false);
        for s in &f.cuerpo {
            sent(s, &mut l, &mut e);
        }
        llamadas.push(l);
        espera.push(e);
    }
    // Punto fijo: espera quien llama a alguien que espera.
    let mut cambia = true;
    while cambia {
        cambia = false;
        for i in 0..espera.len() {
            if !espera[i] && llamadas[i].iter().any(|&f| espera[f as usize]) {
                espera[i] = true;
                cambia = true;
            }
        }
    }
    espera
}

/// El tipo de la expresión `e` de la función `f`.
fn tipo_de(p: &Programa, f: &Funcion, e: &Expr) -> Tipo {
    match e {
        Expr::Entero(_) | Expr::AEntero(..) | Expr::NegEntero(..) => Tipo::Entero,
        Expr::Decimal(_) | Expr::ADecimal(..) | Expr::NegDecimal(_) => Tipo::Decimal,
        Expr::Texto(_) | Expr::ATexto(_) | Expr::EnumATexto(..) | Expr::Leer(..) => Tipo::Texto,
        Expr::Lib(_, _, t, _) | Expr::Externa(_, _, t, _) => *t,
        Expr::Mat(m, ..) => m.resultado(),
        Expr::Bool(_) | Expr::No(_) | Expr::Y(..) | Expr::O(..) => Tipo::Booleano,
        Expr::Local(r) => f.tipos_locales[*r as usize],
        Expr::Global(_, t) => *t,
        Expr::Llamar(g, _) => p.funciones[*g as usize].retorno,
        Expr::Imprimir(_) | Expr::Agregar(..) | Expr::Extender(..) => Tipo::Nada,
        Expr::Lista(_, t) | Expr::Dic(_, t) | Expr::Indice(_, _, t, _) | Expr::Nueva(_, _, t) | Expr::Campo(_, _, t, _) => *t,
        Expr::Largo(_) => Tipo::Entero,
        Expr::Binaria(op, ..) => match op {
            Op::AritEntero(_) => Tipo::Entero,
            Op::AritDecimal(_) => Tipo::Decimal,
            Op::Concatenar => Tipo::Texto,
            Op::ConcatLista(t) => *t,
            _ => Tipo::Booleano,
        },
    }
}

// ---------- Variables de bucle prestadas ----------
//
// En `para x en lista`, x no necesita su propia referencia al elemento mientras el elemento siga en la lista (la
// lista la sujeta el bucle, en su ranura oculta): se ahorra contar una referencia y soltar la anterior en cada
// vuelta. Vale si el cuerpo no puede quitar ni cambiar un elemento contado de ninguna lista ni diccionario (ni él
// ni las funciones a las que llama), y si x solo se escribe en bucles así y solo se lee dentro de ellos: entonces x
// nunca es dueña de nada, y tampoco se suelta al salir de la función.

/// ¿Puede la expresión quitar un elemento de una lista o de un diccionario (o ejecutar código de fuera, que podría)?
/// Apunta en `llama` las funciones del programa a las que llama.
fn expr_quita(e: &Expr, llama: &mut Vec<u32>) -> bool {
    let mut hijos: Vec<&Expr> = Vec::new();
    let mut quita = false;
    match e {
        Expr::Lib(l, xs, ..) => {
            quita = matches!(l, Lib::Sacar | Lib::SacarEn | Lib::Quitar | Lib::Esperar);
            hijos.extend(xs);
        }
        Expr::Externa(_, xs, ..) => {
            quita = true;
            hijos.extend(xs);
        }
        Expr::Llamar(f, xs) => {
            llama.push(*f);
            hijos.extend(xs);
        }
        Expr::Imprimir(xs) | Expr::Lista(xs, _) | Expr::Mat(_, xs, _) | Expr::Nueva(_, xs, _) => hijos.extend(xs),
        Expr::Dic(pares, _) => hijos.extend(pares.iter().flat_map(|(a, b)| [a, b])),
        Expr::Indice(a, b, ..) | Expr::Agregar(a, b) | Expr::Extender(a, b) | Expr::Binaria(_, a, b, _) | Expr::Y(a, b) | Expr::O(a, b) => {
            hijos.push(a);
            hijos.push(b);
        }
        Expr::Largo(a) | Expr::Campo(a, ..) | Expr::ATexto(a) | Expr::EnumATexto(a, _) | Expr::AEntero(a, ..) | Expr::ADecimal(a, ..)
        | Expr::NegEntero(a, _) | Expr::NegDecimal(a) | Expr::No(a) | Expr::Leer(a, _) => hijos.push(a),
        Expr::Entero(_) | Expr::Decimal(_) | Expr::Texto(_) | Expr::Bool(_) | Expr::Local(_) | Expr::Global(..) => {}
    }
    for h in hijos {
        quita |= expr_quita(h, llama);
    }
    quita
}

/// Lo mismo, de un bloque de la función `f`. `lista[i] = valor` cambia un elemento: quita el que había.
fn bloque_quita(p: &Programa, f: &Funcion, b: &[Sent], llama: &mut Vec<u32>) -> bool {
    let mut quita = false;
    for s in b {
        quita |= match s {
            Sent::Asignar(_, e) | Sent::AsignarGlobal(_, _, e, _) | Sent::Expr(e) | Sent::Devolver(Some(e)) => expr_quita(e, llama),
            Sent::AsignarCampo { objeto, valor, .. } => expr_quita(objeto, llama) | expr_quita(valor, llama),
            Sent::AsignarIndice { lista, indice, valor, .. } => {
                tipo_de(p, f, valor).es_contado() | expr_quita(lista, llama) | expr_quita(indice, llama) | expr_quita(valor, llama)
            }
            Sent::Si(c, a, otro) => expr_quita(c, llama) | bloque_quita(p, f, a, llama) | bloque_quita(p, f, otro, llama),
            Sent::Mientras(c, a) => expr_quita(c, llama) | bloque_quita(p, f, a, llama),
            Sent::ParaRango { desde, hasta, cuerpo, .. } | Sent::Paralelo { desde, hasta, cuerpo, .. } => {
                expr_quita(desde, llama) | expr_quita(hasta, llama) | bloque_quita(p, f, cuerpo, llama)
            }
            Sent::ParaLista { cuerpo, .. } | Sent::Bloque(cuerpo) => bloque_quita(p, f, cuerpo, llama),
            Sent::SoltarGlobal(..) | Sent::Devolver(None) | Sent::Romper | Sent::Continuar => false,
        };
    }
    quita
}

/// De cada función, si puede quitar un elemento de una lista o de un diccionario (ella o alguna a la que llame).
fn funciones_que_quitan(p: &Programa) -> Vec<bool> {
    let mut llamadas = Vec::new();
    let mut quitan = Vec::new();
    for f in &p.funciones {
        let mut l = Vec::new();
        quitan.push(bloque_quita(p, f, &f.cuerpo, &mut l));
        llamadas.push(l);
    }
    let mut cambia = true;
    while cambia {
        cambia = false;
        for i in 0..quitan.len() {
            if !quitan[i] && llamadas[i].iter().any(|&g| quitan[g as usize]) {
                quitan[i] = true;
                cambia = true;
            }
        }
    }
    quitan
}

// ---------- Variables prestadas de un campo o de un elemento ----------
//
// Una variable que solo se escribe con `v.campo…` o `lista[i]` (`raiz_prestable`) y solo se usa dentro de un bucle
// (escrita y leída) tampoco necesita su referencia, si mientras dura el bucle nada puede soltar lo que lee: el cuerpo
// no quita ni cambia elementos contados de listas o diccionarios, ni campos contados (ni él ni las funciones a las que
// llama), y la variable de donde sale (v o lista) no se escribe en el bucle (salvo que sea la del propio
// `para x en lista`, cuyos elementos sigue sujetando la lista, o que sea otra de estas, prestada en un bucle que
// contiene a este). Así `e = enemigos[i]; n = e.nombre` no cuentan ni sueltan nada en cada vuelta.
//
// Si se usa también fuera de todo bucle, vale lo mismo para la función entera: ni ella ni las funciones a las que
// llama quitan ni cambian nada contado, y de donde sale no cambia hasta el final: un parámetro que no se escribe, una
// variable que se escribe una sola vez fuera de todo bucle (y es suya, o es otra de estas), o la variable de unos
// `para x en lista` cuya lista (en su ranura oculta) es siempre una de esas, o se escribe una sola vez fuera de todo
// bucle. Un texto literal también vale (es del programa hasta el final). Así `n = ""; para p en ps: n = p.nombre` (y
// n leída después) tampoco cuenta.

/// ¿Cambia el bloque un campo contado de algún objeto? (Sin contar las funciones a las que llama.)
fn bloque_cambia(b: &[Sent]) -> bool {
    b.iter().any(|s| match s {
        Sent::AsignarCampo { tipo, .. } => tipo.es_contado(),
        Sent::Si(_, a, otro) => bloque_cambia(a) || bloque_cambia(otro),
        Sent::Mientras(_, a) | Sent::Bloque(a) => bloque_cambia(a),
        Sent::ParaRango { cuerpo, .. } | Sent::Paralelo { cuerpo, .. } | Sent::ParaLista { cuerpo, .. } => bloque_cambia(cuerpo),
        _ => false,
    })
}

/// De cada función, si puede cambiar un campo contado de un objeto (ella o alguna a la que llame).
fn funciones_que_cambian(p: &Programa) -> Vec<bool> {
    let mut llamadas = Vec::new();
    let mut cambian = Vec::new();
    for f in &p.funciones {
        let mut l = Vec::new();
        bloque_quita(p, f, &f.cuerpo, &mut l);
        cambian.push(bloque_cambia(&f.cuerpo));
        llamadas.push(l);
    }
    let mut cambia = true;
    while cambia {
        cambia = false;
        for i in 0..cambian.len() {
            if !cambian[i] && llamadas[i].iter().any(|&g| cambian[g as usize]) {
                cambian[i] = true;
                cambia = true;
            }
        }
    }
    cambian
}

/// La variable de donde sale `e` si se puede leer sin contar una referencia: `v.campo…` (al menos un campo, contado)
/// o `lista[i]` (de una lista, con `lista` una variable o `v.campo…` e `i` sin efectos). Si es un texto literal, -2.
fn raiz_prestable(p: &Programa, f: &Funcion, e: &Expr) -> Option<i64> {
    let mut x = match e {
        Expr::Texto(_) => return Some(-2),
        Expr::Campo(o, _, tc, _) if tc.es_contado() && o.es_cadena_de_campos() => &**o,
        Expr::Indice(l, i, ..) if !tipo_de(p, f, l).es_diccionario() && l.es_cadena_de_campos() && i.sin_efectos() => &**l,
        _ => return None,
    };
    while let Expr::Campo(o, ..) = x {
        x = o;
    }
    match x {
        Expr::Local(r) => Some(*r as i64),
        _ => None,
    }
}

/// ¿Puede el bloque soltar algo que sigue en una lista, un diccionario o un campo (`quitan`, `cambian`)?
fn bloque_suelta(p: &Programa, f: &Funcion, quitan: &[bool], cambian: &[bool], b: &[Sent]) -> bool {
    let mut llama = Vec::new();
    let quita = bloque_quita(p, f, b, &mut llama);
    quita || bloque_cambia(b) || llama.iter().any(|&g| quitan[g as usize] || cambian[g as usize])
}

/// De cada variable de `f`, si es una prestada de un campo o de un elemento (ver arriba). `ya`: las de bucle prestadas.
fn prestadas_de_campos(p: &Programa, f: &Funcion, quitan: &[bool], cambian: &[bool], ya: &[bool]) -> Vec<bool> {
    /// Lo que se va viendo de cada variable: los bucles dentro de los que está la primera vez que aparece y cuántos de
    /// ellos la rodean siempre (`None`: aún no aparece), si se escribe de otra forma, y de dónde sale cada vez.
    struct Vista<'a> {
        p: &'a Programa,
        f: &'a Funcion,
        /// Las que pueden serlo (alguna vez se escriben con un campo o un elemento): las demás no se miran.
        posible: Vec<bool>,
        /// De todas: cuántas veces se escriben, si alguna vez dentro de un bucle, las ranuras ocultas de los
        /// `para x en lista` de los que son la variable, y la variable que se les asigna siempre (`v = otra`).
        escrituras: Vec<u32>,
        en_bucle: Vec<bool>,
        ranuras: Vec<Vec<u32>>,
        fuente: Vec<Fuente>,
        bucles: Vec<&'a Sent>,
        caminos: Vec<Vec<*const Sent>>,
        comunes: Vec<Option<usize>>,
        mala: Vec<bool>,
        raices: Vec<Vec<i64>>,
    }
    #[derive(Clone, Copy, PartialEq)]
    enum Fuente {
        Ninguna,
        Variable(u32),
        Varias,
    }
    fn escribe(v: &mut Vista, x: u32, de: Option<u32>) {
        let x = x as usize;
        v.escrituras[x] += 1;
        if !v.bucles.is_empty() {
            v.en_bucle[x] = true;
        }
        v.fuente[x] = match (v.fuente[x], de) {
            (Fuente::Ninguna, Some(q)) => Fuente::Variable(q),
            (Fuente::Variable(a), Some(q)) if a == q => Fuente::Variable(q),
            _ => Fuente::Varias,
        };
    }
    fn aparece(v: &mut Vista, k: u32) {
        let k = k as usize;
        if !v.posible[k] {
            return;
        }
        let actual: Vec<*const Sent> = v.bucles.iter().map(|s| *s as *const Sent).collect();
        match v.comunes[k] {
            None => {
                v.comunes[k] = Some(actual.len());
                v.caminos[k] = actual;
            }
            Some(n) => {
                let n = n.min(actual.len());
                let j = (0..n).take_while(|&j| v.caminos[k][j] == actual[j]).count();
                v.comunes[k] = Some(j);
            }
        }
    }
    fn expr(v: &mut Vista, e: &Expr) {
        let mut hijos: Vec<&Expr> = Vec::new();
        match e {
            Expr::Local(r) => aparece(v, *r),
            Expr::Lib(_, xs, ..) | Expr::Externa(_, xs, ..) | Expr::Llamar(_, xs) | Expr::Imprimir(xs) | Expr::Lista(xs, _) | Expr::Mat(_, xs, _)
            | Expr::Nueva(_, xs, _) => hijos.extend(xs),
            Expr::Dic(pares, _) => hijos.extend(pares.iter().flat_map(|(a, b)| [a, b])),
            Expr::Indice(a, b, ..) | Expr::Agregar(a, b) | Expr::Extender(a, b) | Expr::Binaria(_, a, b, _) | Expr::Y(a, b) | Expr::O(a, b) => {
                hijos.push(a);
                hijos.push(b);
            }
            Expr::Largo(a) | Expr::Campo(a, ..) | Expr::ATexto(a) | Expr::EnumATexto(a, _) | Expr::AEntero(a, ..) | Expr::ADecimal(a, ..)
            | Expr::NegEntero(a, _) | Expr::NegDecimal(a) | Expr::No(a) | Expr::Leer(a, _) => hijos.push(a),
            Expr::Entero(_) | Expr::Decimal(_) | Expr::Texto(_) | Expr::Bool(_) | Expr::Global(..) => {}
        }
        for h in hijos {
            expr(v, h);
        }
    }
    fn bloque<'a>(v: &mut Vista<'a>, b: &'a [Sent]) {
        for s in b {
            match s {
                Sent::Asignar(r, e) => {
                    expr(v, e);
                    escribe(v, *r, if let Expr::Local(q) = e { Some(*q) } else { None });
                    if v.posible[*r as usize] {
                        aparece(v, *r);
                        match raiz_prestable(v.p, v.f, e) {
                            Some(x) => v.raices[*r as usize].push(x),
                            None => v.mala[*r as usize] = true,
                        }
                    }
                }
                Sent::AsignarGlobal(_, _, e, _) | Sent::Expr(e) | Sent::Devolver(Some(e)) => expr(v, e),
                Sent::AsignarCampo { objeto, valor, .. } => {
                    expr(v, objeto);
                    expr(v, valor);
                }
                Sent::AsignarIndice { lista, indice, valor, .. } => {
                    expr(v, lista);
                    expr(v, indice);
                    expr(v, valor);
                }
                Sent::Si(c, a, otro) => {
                    expr(v, c);
                    bloque(v, a);
                    bloque(v, otro);
                }
                Sent::Mientras(c, a) => {
                    expr(v, c);
                    v.bucles.push(s);
                    bloque(v, a);
                    v.bucles.pop();
                }
                Sent::ParaRango { var, desde, hasta, cuerpo } | Sent::Paralelo { var, desde, hasta, cuerpo, .. } => {
                    expr(v, desde);
                    expr(v, hasta);
                    escribe(v, *var, None);
                    v.mala[*var as usize] = true;
                    v.bucles.push(s);
                    bloque(v, cuerpo);
                    v.bucles.pop();
                }
                Sent::ParaLista { var, oculta, cuerpo } => {
                    escribe(v, *var, None);
                    v.ranuras[*var as usize].push(*oculta);
                    v.mala[*var as usize] = true;
                    v.bucles.push(s);
                    bloque(v, cuerpo);
                    v.bucles.pop();
                }
                Sent::Bloque(a) => bloque(v, a),
                Sent::SoltarGlobal(..) | Sent::Devolver(None) | Sent::Romper | Sent::Continuar => {}
            }
        }
    }
    fn cuerpo(s: &Sent) -> &[Sent] {
        match s {
            Sent::Mientras(_, a) => a,
            Sent::ParaRango { cuerpo, .. } | Sent::Paralelo { cuerpo, .. } | Sent::ParaLista { cuerpo, .. } => cuerpo,
            _ => unreachable!("solo bucles"),
        }
    }
    fn posibles(f: &Funcion, b: &[Sent], posible: &mut [bool]) {
        for s in b {
            match s {
                Sent::Asignar(r, Expr::Campo(..) | Expr::Indice(..)) if f.tipos_locales[*r as usize].es_contado() => posible[*r as usize] = true,
                Sent::Si(_, a, otro) => {
                    posibles(f, a, posible);
                    posibles(f, otro, posible);
                }
                Sent::Mientras(_, a) | Sent::Bloque(a) => posibles(f, a, posible),
                Sent::ParaRango { cuerpo, .. } | Sent::Paralelo { cuerpo, .. } | Sent::ParaLista { cuerpo, .. } => posibles(f, cuerpo, posible),
                _ => {}
            }
        }
    }
    /// ¿Sigue la variable `r` con lo mismo hasta el final de la función? Un parámetro que no se escribe, o una variable
    /// que se escribe una sola vez fuera de todo bucle (y no es una de bucle prestada).
    fn estable(v: &Vista, ya: &[bool], es: &[bool], r: usize) -> bool {
        if r < v.f.n_params {
            return v.escrituras[r] == 0;
        }
        v.escrituras[r] == 1 && !v.en_bucle[r] && v.ranuras[r].is_empty() && (!ya[r] || es[r])
    }
    let n = f.tipos_locales.len();
    let mut posible = vec![false; n];
    posibles(f, &f.cuerpo, &mut posible);
    if !(f.n_params..n).any(|k| posible[k] && !ya[k]) {
        return vec![false; n];
    }
    let mut v = Vista {
        p,
        f,
        posible,
        escrituras: vec![0; n],
        en_bucle: vec![false; n],
        ranuras: vec![Vec::new(); n],
        fuente: vec![Fuente::Ninguna; n],
        bucles: Vec::new(),
        caminos: vec![Vec::new(); n],
        comunes: vec![None; n],
        mala: vec![false; n],
        raices: vec![Vec::new(); n],
    };
    // (Los bucles por su dirección, para volver a ellos.)
    let mut por_dir: HashMap<*const Sent, &Sent> = HashMap::new();
    fn apuntar<'a>(b: &'a [Sent], m: &mut HashMap<*const Sent, &'a Sent>) {
        for s in b {
            match s {
                Sent::Mientras(_, a) | Sent::Bloque(a) => {
                    m.insert(s as *const Sent, s);
                    apuntar(a, m);
                }
                Sent::ParaRango { cuerpo, .. } | Sent::Paralelo { cuerpo, .. } | Sent::ParaLista { cuerpo, .. } => {
                    m.insert(s as *const Sent, s);
                    apuntar(cuerpo, m);
                }
                Sent::Si(_, a, otro) => {
                    apuntar(a, m);
                    apuntar(otro, m);
                }
                _ => {}
            }
        }
    }
    bloque(&mut v, &f.cuerpo);
    // De cada candidata, su bucle (el de dentro de todos los que la rodean siempre), o la función entera (`Funcion`).
    #[derive(Clone, Copy, PartialEq)]
    enum Donde {
        No,
        Funcion,
        Bucle(*const Sent),
    }
    let bucle: Vec<Donde> = (0..n)
        .map(|k| match v.comunes[k] {
            Some(c) if k >= f.n_params && !ya[k] && !v.mala[k] && !v.raices[k].is_empty() && f.tipos_locales[k].es_contado() => {
                if c >= 1 { Donde::Bucle(v.caminos[k][c - 1]) } else { Donde::Funcion }
            }
            _ => Donde::No,
        })
        .collect();
    let mut es: Vec<bool> = bucle.iter().map(|b| *b != Donde::No).collect();
    if !es.iter().any(|&x| x) {
        return es;
    }
    apuntar(&f.cuerpo, &mut por_dir);
    // Lo de cada bucle: si puede soltar algo y qué variables escribe su cuerpo.
    let mut sueltan: HashMap<*const Sent, bool> = HashMap::new();
    let mut escritas: HashMap<*const Sent, Vec<bool>> = HashMap::new();
    let funcion_suelta = bucle.contains(&Donde::Funcion) && bloque_suelta(p, f, quitan, cambian, &f.cuerpo);
    for k in 0..n {
        let b = match bucle[k] {
            Donde::No => continue,
            Donde::Funcion => {
                if funcion_suelta {
                    es[k] = false;
                }
                continue;
            }
            Donde::Bucle(b) => b,
        };
        let suelta = *sueltan.entry(b).or_insert_with(|| bloque_suelta(p, f, quitan, cambian, cuerpo(por_dir[&b])));
        escritas.entry(b).or_insert_with(|| {
            let mut e = vec![false; n];
            variables_asignadas(cuerpo(por_dir[&b]), &mut e);
            e
        });
        if suelta {
            es[k] = false;
        }
    }
    // Las raíces, hasta que no cambie nada (una raíz prestada vale si su bucle contiene al de esta).
    let mut cambia = true;
    while cambia {
        cambia = false;
        for k in 0..n {
            if !es[k] {
                continue;
            }
            let ck = v.comunes[k].expect("aparece");
            let bien = v.raices[k].iter().all(|&r| {
                if r == -2 {
                    return true;
                }
                let r = r as usize;
                let b = match bucle[k] {
                    Donde::Bucle(b) => b,
                    _ => {
                        // Toda la función: lo de donde sale no cambia hasta el final.
                        let de_para = !v.ranuras[r].is_empty()
                            && v.ranuras[r].len() == v.escrituras[r] as usize
                            && v.ranuras[r].iter().all(|&ranura| {
                                let ranura = ranura as usize;
                                (v.escrituras[ranura] == 1 && !v.en_bucle[ranura])
                                    || matches!(v.fuente[ranura], Fuente::Variable(q) if q as usize != k && estable(&v, ya, &es, q as usize))
                            });
                        return de_para || (r != k && estable(&v, ya, &es, r));
                    }
                };
                let propia = matches!(por_dir[&b], Sent::ParaLista { var, .. } if *var as usize == r);
                let fuera = r != k && !escritas[&b][r];
                // (Una de toda la función contiene a todos los bucles.)
                let contiene = r != k && es[r] && {
                    let cr = v.comunes[r].expect("aparece");
                    bucle[r] == Donde::Funcion || (cr <= ck && Donde::Bucle(v.caminos[k][cr - 1]) == bucle[r])
                };
                propia || fuera || contiene
            });
            if !bien {
                es[k] = false;
                cambia = true;
            }
        }
    }
    es
}

/// De cada variable de `f`, si es una variable de bucle prestada (ver arriba).
fn variables_prestadas(p: &Programa, f: &Funcion, quitan: &[bool], cambian: &[bool]) -> Vec<bool> {
    /// Cuenta las lecturas de cada variable (`todas`) y las que están dentro de un bucle suyo (`dentro`).
    fn lee(e: &Expr, activas: &[u32], todas: &mut [u32], dentro: &mut [u32]) {
        let mut hijos: Vec<&Expr> = Vec::new();
        match e {
            Expr::Local(r) => {
                todas[*r as usize] += 1;
                if activas.contains(r) {
                    dentro[*r as usize] += 1;
                }
            }
            Expr::Lib(_, xs, ..) | Expr::Externa(_, xs, ..) | Expr::Llamar(_, xs) | Expr::Imprimir(xs) | Expr::Lista(xs, _) | Expr::Mat(_, xs, _)
            | Expr::Nueva(_, xs, _) => hijos.extend(xs),
            Expr::Dic(pares, _) => hijos.extend(pares.iter().flat_map(|(a, b)| [a, b])),
            Expr::Indice(a, b, ..) | Expr::Agregar(a, b) | Expr::Extender(a, b) | Expr::Binaria(_, a, b, _) | Expr::Y(a, b) | Expr::O(a, b) => {
                hijos.push(a);
                hijos.push(b);
            }
            Expr::Largo(a) | Expr::Campo(a, ..) | Expr::ATexto(a) | Expr::EnumATexto(a, _) | Expr::AEntero(a, ..) | Expr::ADecimal(a, ..)
            | Expr::NegEntero(a, _) | Expr::NegDecimal(a) | Expr::No(a) | Expr::Leer(a, _) => hijos.push(a),
            Expr::Entero(_) | Expr::Decimal(_) | Expr::Texto(_) | Expr::Bool(_) | Expr::Global(..) => {}
        }
        for h in hijos {
            lee(h, activas, todas, dentro);
        }
    }
    struct Cuenta<'a> {
        p: &'a Programa,
        f: &'a Funcion,
        quitan: &'a [bool],
        activas: Vec<u32>,
        todas: Vec<u32>,
        dentro: Vec<u32>,
        /// Las que se escriben de otra forma, o en un bucle cuyo cuerpo puede quitar elementos.
        mala: Vec<bool>,
        de_bucle: Vec<bool>,
    }
    fn bloque(c: &mut Cuenta, b: &[Sent]) {
        for s in b {
            let m = |e: &Expr, c: &mut Cuenta| lee(e, &c.activas, &mut c.todas, &mut c.dentro);
            match s {
                Sent::Asignar(v, e) => {
                    c.mala[*v as usize] = true;
                    m(e, c);
                }
                Sent::AsignarGlobal(_, _, e, _) | Sent::Expr(e) | Sent::Devolver(Some(e)) => m(e, c),
                Sent::AsignarCampo { objeto, valor, .. } => {
                    m(objeto, c);
                    m(valor, c);
                }
                Sent::AsignarIndice { lista, indice, valor, .. } => {
                    m(lista, c);
                    m(indice, c);
                    m(valor, c);
                }
                Sent::Si(e, a, otro) => {
                    m(e, c);
                    bloque(c, a);
                    bloque(c, otro);
                }
                Sent::Mientras(e, a) => {
                    m(e, c);
                    bloque(c, a);
                }
                Sent::ParaRango { var, desde, hasta, cuerpo } | Sent::Paralelo { var, desde, hasta, cuerpo, .. } => {
                    c.mala[*var as usize] = true;
                    m(desde, c);
                    m(hasta, c);
                    bloque(c, cuerpo);
                }
                Sent::ParaLista { var, cuerpo, .. } => {
                    let mut llama = Vec::new();
                    if bloque_quita(c.p, c.f, cuerpo, &mut llama) || llama.iter().any(|&g| c.quitan[g as usize]) {
                        c.mala[*var as usize] = true;
                    }
                    c.de_bucle[*var as usize] = true;
                    c.activas.push(*var);
                    bloque(c, cuerpo);
                    c.activas.pop();
                }
                Sent::Bloque(a) => bloque(c, a),
                Sent::SoltarGlobal(..) | Sent::Devolver(None) | Sent::Romper | Sent::Continuar => {}
            }
        }
    }
    let n = f.tipos_locales.len();
    let mut c = Cuenta { p, f, quitan, activas: Vec::new(), todas: vec![0; n], dentro: vec![0; n], mala: vec![false; n], de_bucle: vec![false; n] };
    bloque(&mut c, &f.cuerpo);
    let mut prestadas: Vec<bool> = (0..n).map(|v| v >= f.n_params && c.de_bucle[v] && !c.mala[v] && c.todas[v] == c.dentro[v] && f.tipos_locales[v].es_contado()).collect();
    // Y las prestadas de un campo o de un elemento.
    let de_campos = prestadas_de_campos(p, f, quitan, cambian, &prestadas);
    for (x, y) in prestadas.iter_mut().zip(de_campos) {
        *x |= y;
    }
    prestadas
}

// ---------- Parámetros prestados ----------
//
// Un parámetro contado (texto, lista, diccionario, objeto) que la función no cambia se le presta: quien llama no
// cuenta una referencia al pasar una variable suya (la variable lo sujeta mientras dura la llamada) y la función no
// lo suelta al salir; si lo que se pasa no es una variable, quien llama lo suelta al volver. Las funciones que llama
// el anfitrión (las de las clases) reciben los suyos como siempre: son suyos y los sueltan.

/// Marca en `escritas` las variables que el bloque asigna (o usa de variable de un bucle).
fn variables_asignadas(b: &[Sent], escritas: &mut [bool]) {
    for s in b {
        match s {
            Sent::Asignar(v, _) => escritas[*v as usize] = true,
            Sent::Si(_, a, otro) => {
                variables_asignadas(a, escritas);
                variables_asignadas(otro, escritas);
            }
            Sent::ParaRango { var, cuerpo, .. } | Sent::Paralelo { var, cuerpo, .. } | Sent::ParaLista { var, cuerpo, .. } => {
                escritas[*var as usize] = true;
                variables_asignadas(cuerpo, escritas);
            }
            Sent::Mientras(_, a) | Sent::Bloque(a) => variables_asignadas(a, escritas),
            Sent::AsignarGlobal(..) | Sent::SoltarGlobal(..) | Sent::Expr(_) | Sent::AsignarCampo { .. } | Sent::AsignarIndice { .. }
            | Sent::Devolver(_) | Sent::Romper | Sent::Continuar => {}
        }
    }
}

/// De cada función, cuáles de sus parámetros son prestados.
fn parametros_prestados(p: &Programa) -> Vec<Vec<bool>> {
    let mut del_anfitrion = vec![false; p.funciones.len()];
    for c in &p.clases {
        del_anfitrion[c.crear as usize] = true;
        for k in &c.campos {
            del_anfitrion[k.leer as usize] = true;
            if let Some(poner) = k.poner {
                del_anfitrion[poner as usize] = true;
            }
        }
        for ev in &c.eventos {
            del_anfitrion[ev.funcion as usize] = true;
        }
        for fc in &c.funciones {
            del_anfitrion[fc.funcion as usize] = true;
        }
    }
    p.funciones
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let mut escritas = vec![false; f.tipos_locales.len()];
            variables_asignadas(&f.cuerpo, &mut escritas);
            (0..f.n_params).map(|k| !del_anfitrion[i] && f.tipos_locales[k].es_contado() && !escritas[k]).collect()
        })
        .collect()
}

impl Emisor<'_> {
    fn firma(&mut self, params: Vec<ValType>, res: Vec<ValType>) -> u32 {
        if let Some(i) = self.firmas.get(&(params.clone(), res.clone())) {
            return *i;
        }
        let i = self.firmas.len() as u32;
        self.tipos.ty().function(params.clone(), res.clone());
        self.firmas.insert((params, res), i);
        i
    }

    fn global(&mut self, t: ValType) -> u32 {
        self.globales.push(t);
        self.globales.len() as u32 - 1
    }

    fn segmento(&mut self, bytes: Vec<u8>) -> u32 {
        self.datos.push(bytes);
        self.datos.len() as u32 - 1
    }

    /// La global que guarda el literal `s` (se crea en `iniciar`).
    fn literal(&mut self, s: &str) -> u32 {
        if let Some((_, g)) = self.literales.get(s) {
            return *g;
        }
        let seg = self.segmento(s.as_bytes().to_vec());
        let g = self.global(ValType::I64);
        self.literales.insert(s.to_string(), (seg, g));
        g
    }
}

/// Compila el programa. Devuelve el módulo; hay que ejecutarlo junto a `RUNTIME` (ver `js/rau.mjs`).
pub fn compilar(p: &Programa) -> Result<Vec<u8>, String> {
    let mut e = Emisor {
        p,
        rt: HashMap::new(),
        base_funciones: 0,
        tipos: TypeSection::new(),
        firmas: HashMap::new(),
        datos: Vec::new(),
        literales: HashMap::new(),
        globales: Vec::new(),
        desc_estructuras: Vec::new(),
        desc_enums: Vec::new(),
        anfitrion: Vec::new(),
        esperar: None,
        ctx: 0,
        quitan: funciones_que_quitan(p),
        prestados: parametros_prestados(p),
        cambian: funciones_que_cambian(p),
    };
    let mut importaciones = ImportSection::new();
    importaciones.import("rau", "memory", EntityType::Memory(MemoryType { minimum: 1, maximum: None, memory64: false, shared: false, page_size_log2: None }));
    for (nombre, params, res) in funciones_runtime(RUNTIME)? {
        let t = e.firma(params.clone(), res.into_iter().collect());
        importaciones.import("rau", &nombre, EntityType::Function(t));
        let indice = e.rt.len() as u32;
        e.rt.insert(nombre, FnRt { indice, params, resultado: res });
    }
    // Lo que da el anfitrión (o una biblioteca): las externas y `esperar` (que con JSPI pausa sin parar el programa, ver `js/rau.mjs`).
    let mut n_importadas = e.rt.len() as u32;
    for x in &p.externas {
        if x.implementada.is_some() {
            // La implementa el programa: sus llamadas son a esa función.
            e.anfitrion.push(u32::MAX);
            continue;
        }
        let params = x.params.iter().zip(&x.frontera).filter_map(|(t, f)| tipo_cruce(*t, f)).collect();
        let t = e.firma(params, tipo_cruce(x.retorno, x.frontera[x.params.len()]).into_iter().collect());
        importaciones.import(x.biblioteca.as_deref().unwrap_or("anfitrion"), &x.nombre, EntityType::Function(t));
        e.anfitrion.push(n_importadas);
        n_importadas += 1;
    }
    let esperan = funciones_que_esperan(p);
    if esperan.iter().any(|x| *x) {
        let t = e.firma(vec![ValType::F64], vec![]);
        importaciones.import("anfitrion", "esperar", EntityType::Function(t));
        e.esperar = Some(n_importadas);
        n_importadas += 1;
    }
    e.base_funciones = n_importadas;

    // Globales del programa (`global`), en forma cruda, y los descriptores.
    for _ in &p.globales {
        e.global(ValType::I64);
    }
    e.desc_enums = p.enumeraciones.iter().map(|_| e.global(ValType::I64)).collect();
    e.desc_estructuras = p.estructuras.iter().map(|_| e.global(ValType::I64)).collect();
    e.ctx = e.global(ValType::I32);

    let mut funciones = FunctionSection::new();
    let mut codigo = CodeSection::new();
    for f in &p.funciones {
        let mut params = vec![ValType::I32];
        params.extend(std::iter::repeat_n(ValType::I64, f.n_params));
        let t = e.firma(params, vec![ValType::I64]);
        funciones.function(t);
    }
    let mut cuerpos = Vec::new();
    for (i, f) in p.funciones.iter().enumerate() {
        cuerpos.push(Traductor::traducir(&mut e, f, i));
    }
    // `iniciar(ctx)`: literales y descriptores. Se genera al final porque ya se conocen todos los literales.
    let t_iniciar = e.firma(vec![ValType::I32], vec![]);
    funciones.function(t_iniciar);
    let iniciar = iniciar(&mut e);
    for c in &cuerpos {
        codigo.function(c);
    }
    codigo.function(&iniciar);
    // Lo que el anfitrión llama de cada clase, con los tipos de la frontera.
    let envolturas = envolturas(&mut e);
    let base_envolturas = e.base_funciones + p.funciones.len() as u32 + 1;
    for (_, t, f) in &envolturas {
        funciones.function(*t);
        codigo.function(f);
    }

    let mut globales = GlobalSection::new();
    for t in &e.globales {
        let inicial = match t {
            ValType::F64 => ConstExpr::f64_const(0.0.into()),
            ValType::I32 => ConstExpr::i32_const(0),
            _ => ConstExpr::i64_const(0),
        };
        globales.global(GlobalType { val_type: *t, mutable: true, shared: false }, &inicial);
    }
    let mut exportaciones = ExportSection::new();
    exportaciones.export("principal", ExportKind::Func, e.base_funciones + p.principal as u32);
    exportaciones.export("iniciar", ExportKind::Func, e.base_funciones + p.funciones.len() as u32);
    for (i, (nombre, _, _)) in envolturas.iter().enumerate() {
        exportaciones.export(nombre, ExportKind::Func, base_envolturas + i as u32);
    }
    let mut datos = DataSection::new();
    for d in &e.datos {
        datos.passive(d.iter().copied());
    }

    let mut m = Module::new();
    m.section(&e.tipos);
    m.section(&importaciones);
    m.section(&funciones);
    m.section(&globales);
    m.section(&exportaciones);
    m.section(&DataCountSection { count: e.datos.len() as u32 });
    m.section(&codigo);
    m.section(&datos);
    m.section(&wasm_encoder::CustomSection { name: "rau.juego".into(), data: descripcion(p, &esperan).into_bytes().into() });
    Ok(m.finish())
}

/// La sección `rau.juego`: clases, campos, eventos y externas, para el anfitrión (ver `docs/JUEGOS.md`).
fn descripcion(p: &Programa, esperan: &[bool]) -> String {
    let lista = |v: Vec<String>| format!("[{}]", v.join(","));
    let clases = p.clases.iter().map(|c| {
        let campos = c.campos.iter().map(|k| format!("{{\"nombre\":{},\"tipo\":{},\"exportar\":{}}}", json_texto(&k.nombre), json_texto(&k.tipo.to_string()), k.exportar)).collect();
        let eventos = c.eventos.iter().map(|ev| {
            let f = &p.funciones[ev.funcion as usize];
            let datos = f.tipos_locales[1..f.n_params].iter().map(|t| json_texto(&t.to_string())).collect();
            format!(
                "{{\"evento\":{},\"filtro\":{},\"exportacion\":{},\"espera\":{},\"datos\":{}}}",
                json_texto(&ev.evento),
                ev.filtro.as_deref().map_or("null".into(), json_texto),
                json_texto(&f.nombre),
                esperan[ev.funcion as usize],
                lista(datos)
            )
        }).collect();
        let funciones = c.funciones.iter().map(|fc| {
            let f = &p.funciones[fc.funcion as usize];
            let params = f.tipos_locales[1..f.n_params].iter().map(|t| json_texto(&t.to_string())).collect();
            format!(
                "{{\"nombre\":{},\"exportacion\":{},\"params\":{},\"retorno\":{},\"espera\":{}}}",
                json_texto(&fc.nombre),
                json_texto(&format!("{}.func.{}", c.nombre, fc.nombre)),
                lista(params),
                json_texto(&f.retorno.to_string()),
                esperan[fc.funcion as usize]
            )
        }).collect();
        format!(
            "{{\"nombre\":{},\"base\":{},\"campos\":{},\"eventos\":{},\"funciones\":{}}}",
            json_texto(&c.nombre), json_texto(&c.base), lista(campos), lista(eventos), lista(funciones)
        )
    }).collect();
    let externas = p.externas.iter().filter(|x| x.implementada.is_none()).map(|x| {
        let params = x.params.iter().map(|t| json_texto(&t.to_string())).collect();
        format!("{{\"nombre\":{},\"params\":{},\"retorno\":{}}}", json_texto(&x.nombre), lista(params), json_texto(&x.retorno.to_string()))
    }).collect();
    format!("{{\"clases\":{},\"externas\":{}}}", lista(clases), lista(externas))
}

/// Las funciones que el anfitrión llama de cada clase (ver `docs/JUEGOS.md`): reciben y devuelven valores con los
/// tipos de la frontera, toman el contexto de su global y llaman a la función de la HIR (forma cruda). Los objetos
/// de la clase se pasan prestados: la envoltura cuenta una referencia antes de dárselos a la función, que la suelta.
fn envolturas(e: &mut Emisor) -> Vec<(String, u32, Function)> {
    let p = e.p;
    let mut r = Vec::new();
    // (nombre exportado, función de la HIR, tipos de los parámetros, tipo del resultado, ¿el primero es el objeto?)
    let mut lista: Vec<(String, u32, Vec<Tipo>, Tipo, bool)> = Vec::new();
    for c in &p.clases {
        let crear = &p.funciones[c.crear as usize];
        lista.push((format!("{}.crear", c.nombre), c.crear, vec![crear.tipos_locales[0]], crear.retorno, false));
        for k in &c.campos {
            lista.push((format!("{}.leer.{}", c.nombre, k.nombre), k.leer, vec![p.funciones[k.leer as usize].tipos_locales[0]], k.tipo, true));
            if let Some(poner) = k.poner {
                let f = &p.funciones[poner as usize];
                lista.push((format!("{}.poner.{}", c.nombre, k.nombre), poner, f.tipos_locales[..2].to_vec(), Tipo::Nada, true));
            }
        }
        for ev in &c.eventos {
            let f = &p.funciones[ev.funcion as usize];
            lista.push((f.nombre.clone(), ev.funcion, f.tipos_locales[..f.n_params].to_vec(), Tipo::Nada, true));
        }
        for fc in &c.funciones {
            let f = &p.funciones[fc.funcion as usize];
            lista.push((format!("{}.func.{}", c.nombre, fc.nombre), fc.funcion, f.tipos_locales[..f.n_params].to_vec(), f.retorno, true));
        }
        let crear = &p.funciones[c.crear as usize];
        lista.push((format!("{}.soltar", c.nombre), u32::MAX, vec![crear.retorno], Tipo::Nada, false));
    }
    // Las funciones que el programa da a una DLL (`retrollamada(f)`, ver `docs/NATIVO.md`).
    for x in p.externas.iter().filter(|x| x.biblioteca.as_deref() == Some("rau:retrollamada")) {
        let i = p.funciones.iter().position(|f| f.nombre == x.nombre).expect("el comprobador la encontró");
        let f = &p.funciones[i];
        lista.push((format!("rau:retrollamada.{}", x.nombre), i as u32, f.tipos_locales[..f.n_params].to_vec(), f.retorno, false));
    }
    for (nombre, funcion, params, ret, primero_objeto) in lista {
        let fparams: Vec<ValType> = params.iter().filter_map(|t| tipo_frontera(*t)).collect();
        let fret: Vec<ValType> = tipo_frontera(ret).into_iter().collect();
        let t = e.firma(fparams.clone(), fret.clone());
        let mut c: Vec<I<'static>> = Vec::new();
        let rt = |n: &str| e.rt[n].indice;
        if funcion == u32::MAX {
            // `soltar(objeto)`
            c.push(I::LocalGet(0));
            c.push(I::Call(rt("rau_estructura_soltar")));
        } else {
            if primero_objeto {
                c.push(I::LocalGet(0));
                c.push(I::Call(rt("rau_estructura_retener")));
            }
            c.push(I::GlobalGet(e.ctx));
            for (i, t) in params.iter().enumerate() {
                c.push(I::LocalGet(i as u32));
                match tipo_frontera(*t) {
                    Some(ValType::F64) => c.push(I::I64ReinterpretF64),
                    Some(ValType::I32) => c.push(I::I64ExtendI32U),
                    _ => {}
                }
            }
            c.push(I::Call(e.base_funciones + funcion));
            match tipo_frontera(ret) {
                None => c.push(I::Drop),
                Some(ValType::F64) => c.push(I::F64ReinterpretI64),
                Some(ValType::I64) => {}
                Some(_) if ret.es_contado() && primero_objeto => {
                    // Un texto, lista u objeto leído de un campo: se devuelve prestado (el campo lo sigue guardando).
                    c.push(I::I32WrapI64);
                    c.push(I::LocalTee(fparams.len() as u32));
                    c.push(I::Call(rt(match ret {
                        Tipo::Texto => "rau_soltar",
                        t if t.es_lista() => "rau_lista_soltar",
                        t if t.es_diccionario() => "rau_dic_soltar",
                        _ => "rau_estructura_soltar",
                    })));
                    c.push(I::LocalGet(fparams.len() as u32));
                }
                Some(_) => c.push(I::I32WrapI64),
            }
        }
        c.push(I::End);
        let mut f = Function::new_with_locals_types([ValType::I32]);
        for i in &c {
            f.instruction(i);
        }
        r.push((nombre, t, f));
    }
    r
}

/// Copia el segmento `seg` a memoria nueva y llama a `f` con (puntero, largo); después la libera.
fn con_bytes(e: &Emisor, cuerpo: &mut Vec<I<'static>>, seg: u32, largo: usize, f: impl FnOnce(&mut Vec<I<'static>>)) {
    let rt = |n: &str| e.rt[n].indice;
    cuerpo.push(I::I32Const(largo as i32));
    cuerpo.push(I::Call(rt("rau_wasm_reservar")));
    cuerpo.push(I::LocalSet(1));
    cuerpo.push(I::LocalGet(1));
    cuerpo.push(I::I32Const(0));
    cuerpo.push(I::I32Const(largo as i32));
    cuerpo.push(I::MemoryInit { mem: 0, data_index: seg });
    f(cuerpo);
    cuerpo.push(I::LocalGet(1));
    cuerpo.push(I::I32Const(largo as i32));
    cuerpo.push(I::Call(rt("rau_wasm_liberar")));
}

/// `iniciar(ctx)`: crea los descriptores (primero los de las enumeraciones, que son la clase de sus campos) y los
/// literales de texto. Variables: 0 = ctx, 1 = puntero temporal, 2 = descriptor en construcción.
fn iniciar(e: &mut Emisor) -> Function {
    let mut c: Vec<I<'static>> = vec![I::LocalGet(0), I::GlobalSet(e.ctx)];
    let p = e.p;
    let mut nombres = Vec::new();
    for en in &p.enumeraciones {
        nombres.push((en.nombre.clone(), en.variantes.iter().map(|v| (v.clone(), 0i64, None)).collect::<Vec<_>>(), Vec::new()));
    }
    for est in &p.estructuras {
        let campos = est.campos.iter().map(|(n, t)| {
            let clase_enum = match t {
                Tipo::Enumeracion(n) => p.enumeraciones.iter().position(|x| x.nombre == *n),
                _ => None,
            };
            (n.clone(), clase_fija(*t), clase_enum)
        }).collect();
        nombres.push((est.nombre.clone(), campos, est.variantes.clone()));
    }
    let n_enums = p.enumeraciones.len();
    for (i, (nombre, campos, variantes)) in nombres.into_iter().enumerate() {
        let global = if i < n_enums { e.desc_enums[i] } else { e.desc_estructuras[i - n_enums] };
        let seg = e.segmento(nombre.as_bytes().to_vec());
        con_bytes(e, &mut c, seg, nombre.len(), |c| {
            c.push(I::LocalGet(1));
            c.push(I::I32Const(nombre.len() as i32));
            c.push(I::Call(e.rt["rau_wasm_descriptor"].indice));
            c.push(I::LocalSet(2));
        });
        c.push(I::LocalGet(2));
        c.push(I::I64ExtendI32U);
        c.push(I::GlobalSet(global));
        for (campo, clase, clase_enum) in campos {
            let seg = e.segmento(campo.as_bytes().to_vec());
            let desc_enum = clase_enum.map(|k| e.desc_enums[k]);
            con_bytes(e, &mut c, seg, campo.len(), |c| {
                c.push(I::LocalGet(2));
                c.push(I::LocalGet(1));
                c.push(I::I32Const(campo.len() as i32));
                match desc_enum {
                    Some(g) => c.push(I::GlobalGet(g)),
                    None => c.push(I::I64Const(clase)),
                }
                c.push(I::Call(e.rt["rau_wasm_descriptor_campo"].indice));
            });
        }
        for (variante, usados) in variantes {
            let seg_nombre = e.segmento(variante.as_bytes().to_vec());
            let bytes_usados: Vec<u8> = usados.iter().flat_map(|u| u.to_le_bytes()).collect();
            let largo_usados = bytes_usados.len();
            let seg_usados = e.segmento(bytes_usados);
            let n = usados.len();
            // Los índices (variable 3) y el nombre (variable 1, en `con_bytes`) tienen que estar en memoria a la vez.
            let rt = |nombre: &str| e.rt[nombre].indice;
            c.push(I::I32Const(largo_usados.max(1) as i32));
            c.push(I::Call(rt("rau_wasm_reservar")));
            c.push(I::LocalSet(3));
            c.push(I::LocalGet(3));
            c.push(I::I32Const(0));
            c.push(I::I32Const(largo_usados as i32));
            c.push(I::MemoryInit { mem: 0, data_index: seg_usados });
            con_bytes(e, &mut c, seg_nombre, variante.len(), |c| {
                c.push(I::LocalGet(2));
                c.push(I::LocalGet(1));
                c.push(I::I32Const(variante.len() as i32));
                c.push(I::LocalGet(3));
                c.push(I::I32Const(n as i32));
                c.push(I::Call(e.rt["rau_wasm_descriptor_variante"].indice));
            });
            c.push(I::LocalGet(3));
            c.push(I::I32Const(largo_usados.max(1) as i32));
            c.push(I::Call(rt("rau_wasm_liberar")));
        }
    }
    let mut literales: Vec<_> = e.literales.iter().map(|(s, (seg, g))| (s.len(), *seg, *g)).collect();
    literales.sort_by_key(|l| l.2);
    for (largo, seg, g) in literales {
        con_bytes(e, &mut c, seg, largo, |c| {
            c.push(I::LocalGet(1));
            c.push(I::I32Const(largo as i32));
            c.push(I::Call(e.rt["rau_wasm_literal"].indice));
            c.push(I::I64ExtendI32U);
            c.push(I::GlobalSet(g));
        });
    }
    c.push(I::End);
    let mut f = Function::new_with_locals_types([ValType::I32, ValType::I32, ValType::I32]); // 1, 2 y 3
    for i in &c {
        f.instruction(i);
    }
    f
}

/// Qué es cada etiqueta abierta (bloque, bucle o `if`), para calcular la profundidad de un salto.
#[derive(Clone, Copy, PartialEq)]
struct Etiqueta(usize);

struct Traductor<'a, 'b> {
    e: &'b mut Emisor<'a>,
    p: &'a Programa,
    f: &'a Funcion,
    /// Tipo de cada variable de la función de WebAssembly (parámetros incluidos).
    locales: Vec<ValType>,
    /// Primera variable de las ranuras de la HIR.
    base: u32,
    ret: u32,
    c: Vec<I<'static>>,
    /// Etiquetas abiertas, de fuera a dentro.
    abiertas: usize,
    salida: Etiqueta,
    /// (continuar, romper) de cada bucle abierto.
    bucles: Vec<(Etiqueta, Etiqueta)>,
    /// Las variables de bucle prestadas (ver `variables_prestadas`): no cuentan referencias.
    prestadas: Vec<bool>,
}

impl<'a, 'b> Traductor<'a, 'b> {
    fn traducir(e: &'b mut Emisor<'a>, f: &'a Funcion, indice: usize) -> Function {
        let p = e.p;
        let mut locales = vec![ValType::I32];
        locales.extend(std::iter::repeat_n(ValType::I64, f.n_params));
        let base = locales.len() as u32;
        locales.extend(f.tipos_locales.iter().map(|t| tipo_w(*t)));
        let ret = locales.len() as u32;
        locales.push(ValType::I64);
        // Ni las variables de bucle prestadas ni los parámetros prestados son dueños de nada: no se sueltan.
        let mut prestadas = variables_prestadas(p, f, &e.quitan, &e.cambian);
        for (k, prestado) in e.prestados[indice].iter().enumerate() {
            prestadas[k] = *prestado;
        }
        let mut t = Traductor { e, p, f, locales, base, ret, c: Vec::new(), abiertas: 0, salida: Etiqueta(0), bucles: Vec::new(), prestadas };

        // Límite de recursión: si se pasa, suelta los parámetros contados (los suyos) y sale sin tocar la profundidad.
        t.i(I::LocalGet(0));
        t.i(I::I64Load(mem(CTX_PROF, 3)));
        t.i(I::I64Const(LIMITE_RECURSION as i64));
        t.i(I::I64GeS);
        t.i(I::If(BlockType::Empty));
        t.guardar_error(Some(Fallo::Recursion), f.pos);
        for (i, ty) in f.tipos_locales.iter().enumerate().take(f.n_params) {
            if !t.prestadas[i] {
                t.soltar(1 + i as u32, *ty);
            }
        }
        t.i(I::I64Const(0));
        t.i(I::Return);
        t.i(I::End);
        t.i(I::LocalGet(0));
        t.i(I::LocalGet(0));
        t.i(I::I64Load(mem(CTX_PROF, 3)));
        t.i(I::I64Const(1));
        t.i(I::I64Add);
        t.i(I::I64Store(mem(CTX_PROF, 3)));

        // Variables: los parámetros llegan en forma cruda; las listas sin valor empiezan en la lista vacía compartida.
        for (i, ty) in f.tipos_locales.iter().enumerate() {
            let v = base + i as u32;
            if i < f.n_params {
                t.i(I::LocalGet(1 + i as u32));
                t.desde_crudo_pila(*ty);
                t.i(I::LocalSet(v));
            } else if ty.es_lista() {
                t.i(I::LocalGet(0));
                t.i(I::I64Load(mem(CTX_VACIA, 3)));
                t.i(I::LocalSet(v));
            }
        }

        t.abrir(I::Block(BlockType::Empty));
        t.salida = Etiqueta(t.abiertas - 1);
        t.bloque(&f.cuerpo);
        t.cerrar();
        // Salida común: suelta las variables contadas, restaura la profundidad y devuelve.
        for (i, ty) in f.tipos_locales.iter().enumerate() {
            if ty.es_contado() && !t.prestadas[i] {
                t.soltar(base + i as u32, *ty);
            }
        }
        t.i(I::LocalGet(0));
        t.i(I::LocalGet(0));
        t.i(I::I64Load(mem(CTX_PROF, 3)));
        t.i(I::I64Const(1));
        t.i(I::I64Sub);
        t.i(I::I64Store(mem(CTX_PROF, 3)));
        t.i(I::LocalGet(t.ret));
        t.i(I::End);

        let extra: Vec<ValType> = t.locales[1 + f.n_params..].to_vec();
        let mut func = Function::new_with_locals_types(extra);
        for ins in &t.c {
            func.instruction(ins);
        }
        func
    }

    // ---------- Utilidades ----------

    fn i(&mut self, ins: I<'static>) {
        self.c.push(ins);
    }

    fn abrir(&mut self, ins: I<'static>) {
        self.i(ins);
        self.abiertas += 1;
    }

    fn cerrar(&mut self) {
        self.i(I::End);
        self.abiertas -= 1;
    }

    fn saltar(&mut self, a: Etiqueta) {
        self.i(I::Br((self.abiertas - 1 - a.0) as u32));
    }

    fn temp(&mut self, t: ValType) -> u32 {
        self.locales.push(t);
        self.locales.len() as u32 - 1
    }

    /// Guarda lo que hay en la pila en una variable nueva.
    fn guardar(&mut self, t: ValType) -> u32 {
        let v = self.temp(t);
        self.i(I::LocalSet(v));
        v
    }

    fn constante_i64(&mut self, k: i64) -> u32 {
        self.i(I::I64Const(k));
        self.guardar(ValType::I64)
    }

    /// Llama a una función del runtime con las variables `args`, ajustando punteros (i32) y valores (i64).
    /// El resultado queda en una variable nueva (los punteros, como i64).
    fn rt(&mut self, nombre: &str, args: &[u32]) -> Option<u32> {
        let (indice, params, res) = {
            let f = self.e.rt.get(nombre).unwrap_or_else(|| panic!("el runtime no tiene `{nombre}`"));
            (f.indice, f.params.clone(), f.resultado)
        };
        assert_eq!(params.len(), args.len(), "`{nombre}` recibe {} argumentos", params.len());
        for (a, quiere) in args.iter().zip(&params) {
            self.i(I::LocalGet(*a));
            match (self.locales[*a as usize], quiere) {
                (ValType::I64, ValType::I32) => self.i(I::I32WrapI64),
                (ValType::I32, ValType::I64) => self.i(I::I64ExtendI32U),
                _ => {}
            }
        }
        self.i(I::Call(indice));
        res.map(|r| match r {
            ValType::I32 => {
                self.i(I::I64ExtendI32U);
                self.guardar(ValType::I64)
            }
            otro => self.guardar(otro),
        })
    }

    fn guardar_error(&mut self, codigo: Option<Fallo>, pos: Pos) {
        if let Some(c) = codigo {
            self.i(I::LocalGet(0));
            self.i(I::I64Const(c as i64));
            self.i(I::I64Store(mem(CTX_ERROR, 3)));
        }
        self.guardar_pos(pos);
    }

    fn guardar_pos(&mut self, pos: Pos) {
        if pos != Pos::NINGUNA {
            self.i(I::LocalGet(0));
            self.i(I::I64Const(pos.empaquetar() as i64));
            self.i(I::I64Store(mem(CTX_POS, 3)));
        }
    }

    /// Si la condición (un i32 en la pila) es verdadera: guarda el error y su posición y sale de la función.
    fn error_si_pila(&mut self, codigo: Option<Fallo>, pos: Pos) {
        self.abrir(I::If(BlockType::Empty));
        self.guardar_error(codigo, pos);
        let s = self.salida;
        self.saltar(s);
        self.cerrar();
    }

    /// Tras una llamada que puede fallar: si hay un error pendiente, sale de la función.
    fn propagar_error(&mut self, pos: Pos) {
        self.i(I::LocalGet(0));
        self.i(I::I64Load(mem(CTX_ERROR, 3)));
        self.i(I::I64Const(0));
        self.i(I::I64Ne);
        self.error_si_pila(None, pos);
    }

    /// Cuenta una referencia más, en línea: `rc += 1` (los nulos no se cuentan; los inmortales, como los literales,
    /// tienen una cuenta tan grande que nunca llega a cero). Así no se llama al runtime, que en Falcon es otra
    /// instancia de WebAssembly y no se puede poner en línea.
    fn retener(&mut self, v: u32, t: Tipo) {
        if !t.es_contado() {
            return;
        }
        self.i(I::LocalGet(v));
        self.i(I::I64Eqz);
        self.i(I::I32Eqz);
        self.abrir(I::If(BlockType::Empty));
        self.puntero(v);
        self.puntero(v);
        self.i(I::I32Load(mem(OFF_RC, 2)));
        self.i(I::I32Const(1));
        self.i(I::I32Add);
        self.i(I::I32Store(mem(OFF_RC, 2)));
        self.cerrar();
    }

    /// Suelta una referencia, en línea: `rc -= 1`; solo si llega a cero se llama al runtime, que libera el valor
    /// (y lo que contiene). Al runtime le llega con la cuenta en 1, sin tocar: la baja él a cero.
    fn soltar(&mut self, v: u32, t: Tipo) {
        let n = if t == Tipo::Texto {
            "rau_soltar"
        } else if t.es_lista() {
            "rau_lista_soltar"
        } else if t.es_diccionario() {
            "rau_dic_soltar"
        } else if matches!(t, Tipo::Estructura(_)) {
            "rau_estructura_soltar"
        } else {
            return;
        };
        let cuenta = self.temp(ValType::I32);
        self.i(I::LocalGet(v));
        self.i(I::I64Eqz);
        self.i(I::I32Eqz);
        self.abrir(I::If(BlockType::Empty));
        self.puntero(v);
        self.i(I::I32Load(mem(OFF_RC, 2)));
        self.i(I::I32Const(1));
        self.i(I::I32Sub);
        self.i(I::LocalTee(cuenta));
        self.i(I::I32Eqz);
        self.abrir(I::If(BlockType::Empty));
        self.rt(n, &[v]);
        self.i(I::Else);
        self.puntero(v);
        self.i(I::LocalGet(cuenta));
        self.i(I::I32Store(mem(OFF_RC, 2)));
        self.cerrar();
        self.cerrar();
    }

    /// La clase de ranura de `t` en una variable (las enumeraciones la leen de su descriptor).
    fn clase(&mut self, t: Tipo) -> u32 {
        if let Tipo::Enumeracion(n) = t {
            if let Some(i) = self.p.enumeraciones.iter().position(|e| e.nombre == n) {
                self.i(I::GlobalGet(self.e.desc_enums[i]));
                return self.guardar(ValType::I64);
            }
        }
        self.constante_i64(clase_fija(t))
    }

    /// Convierte el valor crudo (i64) de la pila al tipo de `t`.
    fn desde_crudo_pila(&mut self, t: Tipo) {
        match t {
            Tipo::Decimal => self.i(I::F64ReinterpretI64),
            Tipo::Booleano => self.i(I::I32WrapI64),
            _ => {}
        }
    }

    fn a_crudo(&mut self, v: u32, t: Tipo) -> u32 {
        match t {
            Tipo::Decimal => {
                self.i(I::LocalGet(v));
                self.i(I::I64ReinterpretF64);
                self.guardar(ValType::I64)
            }
            Tipo::Booleano => {
                self.i(I::LocalGet(v));
                self.i(I::I64ExtendI32U);
                self.guardar(ValType::I64)
            }
            _ => v,
        }
    }

    fn desde_crudo(&mut self, v: u32, t: Tipo) -> u32 {
        match t {
            Tipo::Decimal | Tipo::Booleano => {
                self.i(I::LocalGet(v));
                self.desde_crudo_pila(t);
                self.guardar(tipo_w(t))
            }
            _ => v,
        }
    }

    /// Pone en la pila la dirección (i32) de un puntero guardado como i64.
    fn puntero(&mut self, v: u32) {
        self.i(I::LocalGet(v));
        self.i(I::I32WrapI64);
    }

    /// Lee un campo de 32 bits sin signo (`len`, `cap`, `datos`) de una lista, como i64.
    fn leer_u32(&mut self, v: u32, off: u64) -> u32 {
        self.puntero(v);
        self.i(I::I32Load(mem(off, 2)));
        self.i(I::I64ExtendI32U);
        self.guardar(ValType::I64)
    }

    /// Un operando de una operación binaria: una variable local de un tipo simple se usa tal cual, sin copiarla (lo
    /// que se evalúa después, el otro operando, no puede cambiarla).
    fn operando(&mut self, e: &Expr) -> u32 {
        if let Expr::Local(r) = e {
            if matches!(self.f.tipos_locales[*r as usize], Tipo::Entero | Tipo::Decimal | Tipo::Booleano) {
                return self.base + r;
            }
        }
        self.expr(e)
    }

    fn expr_prestada(&mut self, e: &Expr) -> (u32, bool) {
        match e {
            Expr::Local(r) => (self.base + r, false),
            _ => (self.expr(e), true),
        }
    }

    /// Como `expr_prestada`, y además presta `variable.campo` (y `a.b.c`) sin contar una referencia cuando lo que
    /// se evalúa después mientras se usa (`despues`) no tiene efectos: nada puede cambiar ese campo ni soltar el
    /// objeto (ver `Expr::sin_efectos`). Así `yo.xs[i]` dentro de un bucle no llama al runtime para contar.
    fn expr_prestada_si(&mut self, e: &Expr, despues: &[&Expr]) -> (u32, bool) {
        if let Expr::Campo(objeto, indice, tc, pos) = e {
            if tc.es_contado() && objeto.es_cadena_de_campos() && despues.iter().all(|x| x.sin_efectos()) {
                let (ov, _) = self.expr_prestada_si(objeto, &[]);
                self.comprobar_con_valor(ov, *pos);
                let crudo = self.cargar_ranura(ov, OFF_CAMPOS + 8 * *indice as u64);
                return (self.desde_crudo(crudo, *tc), false);
            }
        }
        self.expr_prestada(e)
    }

    /// `v.campo…`, `lista[i]` o un texto literal (ver `raiz_prestable`) sin contar una referencia: la variable con el
    /// valor.
    fn leer_prestado(&mut self, e: &Expr) -> u32 {
        match e {
            Expr::Texto(s) => {
                if s.is_empty() {
                    return self.constante_i64(0);
                }
                let g = self.e.literal(s);
                self.i(I::GlobalGet(g));
                self.guardar(ValType::I64)
            }
            Expr::Indice(lista, indice, elem, pos) => {
                let (lv, _) = self.expr_prestada_si(lista, &[indice]);
                let iv = self.expr(indice);
                let dir = self.direccion_elemento(lv, iv, *elem, *pos);
                let crudo = self.cargar_elemento(dir, *elem);
                self.desde_crudo(crudo, *elem)
            }
            _ => self.expr_prestada_si(e, &[]).0,
        }
    }

    /// Error de ejecución si `o` (una estructura) es nulo.
    fn comprobar_con_valor(&mut self, o: u32, pos: Pos) {
        self.i(I::LocalGet(o));
        self.i(I::I64Eqz);
        self.abrir(I::If(BlockType::Empty));
        self.rt("rau_error_sin_valor", &[0]);
        self.guardar_pos(pos);
        let s = self.salida;
        self.saltar(s);
        self.cerrar();
    }

    /// Dirección (i64) del elemento `i` de la lista `l` (de `elem`), comprobando los límites (los negativos cuentan
    /// desde el final).
    fn direccion_elemento(&mut self, l: u32, i: u32, elem: Tipo, pos: Pos) -> u32 {
        let largo = self.leer_u32(l, OFF_LEN);
        // idx = i < 0 ? i + largo : i
        self.i(I::LocalGet(i));
        self.i(I::LocalGet(largo));
        self.i(I::I64Add);
        self.i(I::LocalGet(i));
        self.i(I::LocalGet(i));
        self.i(I::I64Const(0));
        self.i(I::I64LtS);
        self.i(I::Select);
        let idx = self.guardar(ValType::I64);
        self.i(I::LocalGet(idx));
        self.i(I::LocalGet(largo));
        self.i(I::I64GeU);
        self.abrir(I::If(BlockType::Empty));
        self.rt("rau_error_indice", &[0, i, largo]);
        self.guardar_pos(pos);
        let s = self.salida;
        self.saltar(s);
        self.cerrar();
        let datos = self.leer_u32(l, OFF_DATOS);
        self.i(I::LocalGet(datos));
        self.i(I::LocalGet(idx));
        self.escalar(elem);
        self.i(I::I64Add);
        self.guardar(ValType::I64)
    }

    /// Las listas de booleanos son compactas: un byte por elemento (0 o 1). Las demás, ranuras de 8 bytes.
    fn compacta(elem: Tipo) -> bool {
        matches!(elem, Tipo::Booleano)
    }

    /// Lo que se suma a `datos` para llegar al elemento de índice (en la pila): × 8, o nada si la lista es compacta.
    fn escalar(&mut self, elem: Tipo) {
        if !Self::compacta(elem) {
            self.i(I::I64Const(3));
            self.i(I::I64Shl);
        }
    }

    /// Lee el elemento (en crudo, i64) de una lista de `elem` que está en `dir`.
    fn cargar_elemento(&mut self, dir: u32, elem: Tipo) -> u32 {
        if Self::compacta(elem) {
            self.puntero(dir);
            self.i(I::I64Load8U(mem(0, 0)));
            return self.guardar(ValType::I64);
        }
        self.cargar_ranura(dir, 0)
    }

    /// Guarda `crudo` en el elemento (aún sin valor) de una lista de `elem` que está en `dir`.
    fn guardar_elemento(&mut self, dir: u32, crudo: u32, elem: Tipo) {
        if Self::compacta(elem) {
            self.puntero(dir);
            self.i(I::LocalGet(crudo));
            self.i(I::I64Store8(mem(0, 0)));
        } else {
            self.guardar_ranura(dir, 0, crudo);
        }
    }

    /// Guarda `crudo` en el elemento de una lista de `elem` que está en `dir` (soltando lo que había, si era contado).
    fn cambiar_elemento(&mut self, dir: u32, crudo: u32, elem: Tipo) {
        if Self::compacta(elem) {
            self.guardar_elemento(dir, crudo, elem);
        } else if elem.es_contado() {
            let viejo = self.cargar_ranura(dir, 0);
            self.guardar_ranura(dir, 0, crudo);
            self.soltar(viejo, elem);
        } else {
            self.guardar_ranura(dir, 0, crudo);
        }
    }

    fn cargar_ranura(&mut self, dir: u32, off: u64) -> u32 {
        self.puntero(dir);
        self.i(I::I64Load(mem(off, 3)));
        self.guardar(ValType::I64)
    }

    fn guardar_ranura(&mut self, dir: u32, off: u64, crudo: u32) {
        self.puntero(dir);
        self.i(I::LocalGet(crudo));
        self.i(I::I64Store(mem(off, 3)));
    }

    fn tipo(&self, e: &Expr) -> Tipo {
        tipo_de(self.p, self.f, e)
    }

    // ---------- Sentencias ----------

    fn bloque(&mut self, b: &[Sent]) {
        for s in b {
            self.sentencia(s);
        }
    }

    /// Asigna a la variable `var` el valor de la variable `nuevo`, soltando el viejo si es contado.
    fn asignar_var(&mut self, var: u32, nuevo: u32, tipo: Tipo) {
        if tipo.es_contado() {
            // El valor nuevo se calcula antes de soltar el viejo (`s = s + "x"`).
            self.i(I::LocalGet(var));
            let viejo = self.guardar(ValType::I64);
            self.i(I::LocalGet(nuevo));
            self.i(I::LocalSet(var));
            self.soltar(viejo, tipo);
        } else {
            self.i(I::LocalGet(nuevo));
            self.i(I::LocalSet(var));
        }
    }

    fn sentencia(&mut self, s: &Sent) {
        match s {
            Sent::Asignar(r, e) => {
                if self.prestadas[*r as usize] {
                    // Prestada (ver `prestadas_de_campos`): el valor se lee sin contar, y el de antes no era suyo.
                    let v = self.leer_prestado(e);
                    self.i(I::LocalGet(v));
                    self.i(I::LocalSet(self.base + r));
                } else {
                    let nuevo = self.expr(e);
                    let tipo = self.f.tipos_locales[*r as usize];
                    self.asignar_var(self.base + r, nuevo, tipo);
                }
            }
            Sent::AsignarGlobal(g, tipo, e, inicial) => {
                let nuevo = self.expr(e);
                let viejo = (tipo.es_contado() && !inicial).then(|| {
                    self.i(I::GlobalGet(*g));
                    self.guardar(ValType::I64)
                });
                let crudo = self.a_crudo(nuevo, *tipo);
                self.i(I::LocalGet(crudo));
                self.i(I::GlobalSet(*g));
                if let Some(v) = viejo {
                    self.soltar(v, *tipo);
                }
            }
            Sent::SoltarGlobal(g, tipo) => {
                self.i(I::GlobalGet(*g));
                let v = self.guardar(ValType::I64);
                self.soltar(v, *tipo);
            }
            Sent::Expr(e) => {
                let t = self.tipo(e);
                let v = self.expr(e);
                self.soltar(v, t);
            }
            Sent::Bloque(b) => self.bloque(b),
            Sent::AsignarCampo { objeto, indice, tipo, valor, pos } => {
                let (ov, propio) = self.expr_prestada_si(objeto, &[valor]);
                let vv = self.expr(valor);
                self.comprobar_con_valor(ov, *pos);
                let crudo = self.a_crudo(vv, *tipo);
                let off = OFF_CAMPOS + 8 * *indice as u64;
                if tipo.es_contado() {
                    let viejo = self.cargar_ranura(ov, off);
                    self.guardar_ranura(ov, off, crudo);
                    self.soltar(viejo, *tipo);
                } else {
                    self.guardar_ranura(ov, off, crudo);
                }
                if propio {
                    let t = self.tipo(objeto);
                    self.soltar(ov, t);
                }
            }
            Sent::AsignarIndice { lista, indice, valor, pos } => {
                let tl = self.tipo(lista);
                let elem = tl.elemento().or(tl.dic_tipos().map(|d| d.1)).expect("la semántica solo indexa listas y diccionarios");
                let (lv, propia) = self.expr_prestada_si(lista, &[indice, valor]);
                let iv = self.expr(indice);
                let vv = self.expr(valor);
                let crudo = self.a_crudo(vv, elem);
                if tl.es_diccionario() {
                    self.rt("rau_dic_poner", &[0, lv, iv, crudo]);
                    self.propagar_error(*pos);
                } else {
                    let dir = self.direccion_elemento(lv, iv, elem, *pos);
                    self.cambiar_elemento(dir, crudo, elem);
                }
                if propia {
                    self.soltar(lv, tl);
                }
            }
            Sent::ParaLista { var, oculta, cuerpo } => {
                let elem = self.f.tipos_locales[*var as usize];
                let i = self.constante_i64(0);
                let l = self.base + oculta;
                let (romper, seguir) = self.abrir_bucle();
                // El largo se lee en cada vuelta: si el cuerpo añade elementos, el bucle los recorre (como en Python).
                let largo = self.leer_u32(l, OFF_LEN);
                self.i(I::LocalGet(i));
                self.i(I::LocalGet(largo));
                self.i(I::I64GeS);
                self.saltar_si(romper);
                let datos = self.leer_u32(l, OFF_DATOS);
                self.i(I::LocalGet(datos));
                self.i(I::LocalGet(i));
                self.escalar(elem);
                self.i(I::I64Add);
                let dir = self.guardar(ValType::I64);
                let crudo = self.cargar_elemento(dir, elem);
                let v = self.desde_crudo(crudo, elem);
                if self.prestadas[*var as usize] {
                    // Prestada: el elemento sigue en la lista mientras dura la vuelta.
                    self.i(I::LocalGet(v));
                    self.i(I::LocalSet(self.base + var));
                } else {
                    self.retener(v, elem);
                    self.asignar_var(self.base + var, v, elem);
                }
                self.cuerpo_bucle(cuerpo, romper, seguir);
                // i < largo <= i64::MAX, así que i + 1 no puede desbordar.
                self.i(I::LocalGet(i));
                self.i(I::I64Const(1));
                self.i(I::I64Add);
                self.i(I::LocalSet(i));
                self.cerrar_bucle();
            }
            Sent::Si(c, a, otro) if matches!(c, Expr::Y(..) | Expr::O(..)) => {
                // Con `y` u `o`, saltos en vez de un `if` con la condición guardada en una variable:
                // `block (fin) [block (sino)] <saltar a sino o fin si es falsa> cuerpo [br fin end sino] end`.
                self.abrir(I::Block(BlockType::Empty));
                let fin = Etiqueta(self.abiertas - 1);
                if !otro.is_empty() {
                    self.abrir(I::Block(BlockType::Empty));
                    let sino = Etiqueta(self.abiertas - 1);
                    self.saltar_segun(c, sino, false);
                    self.bloque(a);
                    self.saltar(fin);
                    self.cerrar();
                    self.bloque(otro);
                } else {
                    self.saltar_segun(c, fin, false);
                    self.bloque(a);
                }
                self.cerrar();
            }
            Sent::Si(c, a, otro) => {
                let cv = self.expr(c);
                self.i(I::LocalGet(cv));
                self.abrir(I::If(BlockType::Empty));
                self.bloque(a);
                if !otro.is_empty() {
                    self.i(I::Else);
                    self.bloque(otro);
                }
                self.cerrar();
            }
            Sent::Mientras(c, cuerpo) => {
                let (romper, seguir) = self.abrir_bucle();
                self.saltar_segun(c, romper, false);
                self.cuerpo_bucle(cuerpo, romper, seguir);
                self.cerrar_bucle();
            }
            // Un bucle paralelo da lo mismo en orden: en WebAssembly se ejecuta así (un solo hilo).
            Sent::ParaRango { var, desde, hasta, cuerpo } | Sent::Paralelo { var, desde, hasta, cuerpo, .. } => {
                // Contador oculto, como en Python: cambiar la variable no altera las vueltas.
                let d = self.expr(desde);
                let h = self.expr(hasta);
                let i = self.temp(ValType::I64);
                self.i(I::LocalGet(d));
                self.i(I::LocalSet(i));
                let (romper, seguir) = self.abrir_bucle();
                self.i(I::LocalGet(i));
                self.i(I::LocalGet(h));
                self.i(I::I64GeS);
                self.saltar_si(romper);
                self.i(I::LocalGet(i));
                self.i(I::LocalSet(self.base + var));
                self.cuerpo_bucle(cuerpo, romper, seguir);
                // i < h <= i64::MAX, así que i + 1 no puede desbordar.
                self.i(I::LocalGet(i));
                self.i(I::I64Const(1));
                self.i(I::I64Add);
                self.i(I::LocalSet(i));
                self.cerrar_bucle();
            }
            Sent::Devolver(Some(e)) => {
                let t = self.tipo(e);
                let v = self.expr(e);
                let crudo = self.a_crudo(v, t);
                self.i(I::LocalGet(crudo));
                self.i(I::LocalSet(self.ret));
                let s = self.salida;
                self.saltar(s);
            }
            Sent::Devolver(None) => {
                let s = self.salida;
                self.saltar(s);
            }
            Sent::Romper => {
                let (_, romper) = *self.bucles.last().expect("`romper` fuera de un bucle");
                self.saltar(romper);
            }
            Sent::Continuar => {
                let (seguir, _) = *self.bucles.last().expect("`continuar` fuera de un bucle");
                self.saltar(seguir);
            }
        }
    }

    /// `block (romper) loop (arriba)`: devuelve las etiquetas de salir del bucle y de volver arriba.
    fn abrir_bucle(&mut self) -> (Etiqueta, Etiqueta) {
        self.abrir(I::Block(BlockType::Empty));
        let romper = Etiqueta(self.abiertas - 1);
        self.abrir(I::Loop(BlockType::Empty));
        (romper, Etiqueta(self.abiertas - 1))
    }

    /// El cuerpo va en su propio bloque: `continuar` salta a su final (y de ahí al incremento, si lo hay).
    fn cuerpo_bucle(&mut self, cuerpo: &[Sent], romper: Etiqueta, _arriba: Etiqueta) {
        self.abrir(I::Block(BlockType::Empty));
        let seguir = Etiqueta(self.abiertas - 1);
        self.bucles.push((seguir, romper));
        self.bloque(cuerpo);
        self.bucles.pop();
        self.cerrar();
    }

    /// Vuelve arriba y cierra el `loop` y el `block`.
    fn cerrar_bucle(&mut self) {
        self.i(I::Br(0));
        self.cerrar();
        self.cerrar();
    }

    fn saltar_si(&mut self, a: Etiqueta) {
        self.i(I::BrIf((self.abiertas - 1 - a.0) as u32));
    }

    /// Salta a `a` si la condición `e` es falsa (o si es cierta, con `si_cierta`). Los `y`, `o` y `no` no se guardan
    /// en variables: cada lado salta por su cuenta (y el de la derecha solo se evalúa si hace falta).
    fn saltar_segun(&mut self, e: &Expr, a: Etiqueta, si_cierta: bool) {
        match e {
            Expr::Y(x, y) if !si_cierta => {
                self.saltar_segun(x, a, false);
                self.saltar_segun(y, a, false);
            }
            Expr::O(x, y) if si_cierta => {
                self.saltar_segun(x, a, true);
                self.saltar_segun(y, a, true);
            }
            // `y` que salta si es cierta (u `o` si es falsa): si la izquierda ya lo decide al revés, se sigue sin saltar.
            Expr::Y(x, y) | Expr::O(x, y) => {
                self.abrir(I::Block(BlockType::Empty));
                let sigue = Etiqueta(self.abiertas - 1);
                self.saltar_segun(x, sigue, !si_cierta);
                self.saltar_segun(y, a, si_cierta);
                self.cerrar();
            }
            Expr::No(x) => self.saltar_segun(x, a, !si_cierta),
            _ => {
                let v = self.expr(e);
                self.i(I::LocalGet(v));
                if !si_cierta {
                    self.i(I::I32Eqz);
                }
                self.saltar_si(a);
            }
        }
    }

    // ---------- Expresiones ----------

    /// Evalúa una expresión y deja su valor en una variable nueva (o en la de una variable, si es una lectura que
    /// no hay que retener). Si es contado, el resultado es una referencia propia.
    fn expr(&mut self, e: &Expr) -> u32 {
        match e {
            Expr::Entero(k) => self.constante_i64(*k),
            Expr::Decimal(x) => {
                self.i(I::F64Const((*x).into()));
                self.guardar(ValType::F64)
            }
            Expr::Bool(v) => {
                self.i(I::I32Const(*v as i32));
                self.guardar(ValType::I32)
            }
            Expr::Texto(s) => {
                if s.is_empty() {
                    return self.constante_i64(0);
                }
                let g = self.e.literal(s);
                self.i(I::GlobalGet(g));
                let v = self.guardar(ValType::I64);
                self.retener(v, Tipo::Texto);
                v
            }
            Expr::Local(r) => {
                let t = self.f.tipos_locales[*r as usize];
                self.i(I::LocalGet(self.base + r));
                let v = self.guardar(tipo_w(t));
                self.retener(v, t);
                v
            }
            Expr::Global(g, t) => {
                self.i(I::GlobalGet(*g));
                self.desde_crudo_pila(*t);
                let v = self.guardar(tipo_w(*t));
                self.retener(v, *t);
                v
            }
            Expr::Llamar(f, args) => {
                let destino = &self.p.funciones[*f as usize];
                let mut vals = Vec::new();
                // Los argumentos prestados que no son una variable: se sueltan al volver.
                let mut propios = Vec::new();
                for (k, (a, t)) in args.iter().zip(&destino.tipos_locales).enumerate() {
                    if self.e.prestados[*f as usize][k] {
                        let (v, propio) = self.expr_prestada(a);
                        if propio {
                            propios.push((v, *t));
                        }
                        vals.push(v);
                    } else {
                        let v = self.expr(a);
                        vals.push(self.a_crudo(v, *t));
                    }
                }
                self.i(I::LocalGet(0));
                for v in vals {
                    self.i(I::LocalGet(v));
                }
                self.i(I::Call(self.e.base_funciones + *f));
                let r = self.guardar(ValType::I64);
                for (v, t) in propios {
                    self.soltar(v, t);
                }
                self.propagar_error(Pos::NINGUNA);
                self.desde_crudo(r, destino.retorno)
            }
            Expr::Mat(m, args, pos) => {
                let vs: Vec<u32> = args.iter().map(|a| self.expr(a)).collect();
                match m {
                    Mat::AbsDecimal => {
                        self.i(I::LocalGet(vs[0]));
                        self.i(I::F64Abs);
                        return self.guardar(ValType::F64);
                    }
                    Mat::MinEntero | Mat::MaxEntero => {
                        self.i(I::LocalGet(vs[0]));
                        self.i(I::LocalGet(vs[1]));
                        self.i(I::LocalGet(vs[0]));
                        self.i(I::LocalGet(vs[1]));
                        self.i(if *m == Mat::MinEntero { I::I64LtS } else { I::I64GtS });
                        self.i(I::Select);
                        return self.guardar(ValType::I64);
                    }
                    // Como `min`/`max` de Python: gana el primero salvo que el segundo sea estrictamente menor/mayor.
                    Mat::MinDecimal | Mat::MaxDecimal => {
                        self.i(I::LocalGet(vs[1]));
                        self.i(I::LocalGet(vs[0]));
                        self.i(I::LocalGet(vs[1]));
                        self.i(I::LocalGet(vs[0]));
                        self.i(if *m == Mat::MinDecimal { I::F64Lt } else { I::F64Gt });
                        self.i(I::Select);
                        return self.guardar(ValType::F64);
                    }
                    _ => {}
                }
                if let Some(nombre) = m.trigonometrica() {
                    return self.rt(nombre, &vs).expect("devuelve un número");
                }
                let nombre = match m {
                    Mat::AbsEntero => "rau_abs_entero",
                    Mat::Raiz => "rau_raiz",
                    Mat::PotEntero => "rau_pot_entero",
                    Mat::PotDecimal => "rau_pot_decimal",
                    Mat::Piso => "rau_piso",
                    Mat::Techo => "rau_techo",
                    _ => "rau_redondear",
                };
                let mut a = vec![0];
                a.extend(vs);
                let r = self.rt(nombre, &a).expect("devuelve un número");
                self.propagar_error(*pos);
                r
            }
            Expr::Lib(Lib::Esperar, args, _, pos) if self.e.esperar.is_some() => {
                // `esperar(segundos)`: el anfitrión pausa este evento (con JSPI) o falla si no puede.
                let v = self.expr(&args[0]);
                self.i(I::LocalGet(v));
                self.i(I::Call(self.e.esperar.expect("comprobado en la guarda")));
                self.propagar_error(*pos);
                self.constante_i64(0)
            }
            Expr::Externa(i, args, t, pos) => {
                // Los textos, listas y objetos se le prestan al anfitrión: se sueltan al volver.
                let x = &self.p.externas[*i as usize];
                let tipos = x.params.clone();
                let vals: Vec<u32> = args.iter().map(|a| self.expr(a)).collect();
                let frontera = x.frontera.clone();
                for ((v, ta), f) in vals.iter().zip(&tipos).zip(&frontera) {
                    self.i(I::LocalGet(*v));
                    if *f == "f32" {
                        self.i(I::F32DemoteF64);
                    } else if tipo_cruce(*ta, f) == Some(ValType::I32) && tipo_w(*ta) == ValType::I64 {
                        self.i(I::I32WrapI64);
                    }
                }
                self.i(I::Call(self.e.anfitrion[*i as usize]));
                let r = match (tipo_cruce(*t, frontera[tipos.len()]), frontera[tipos.len()]) {
                    (None, _) => self.constante_i64(0),
                    (Some(ValType::F32), _) => {
                        self.i(I::F64PromoteF32);
                        self.guardar(ValType::F64)
                    }
                    (Some(ValType::I32), "i32") => {
                        self.i(I::I64ExtendI32S);
                        self.guardar(ValType::I64)
                    }
                    (Some(ValType::I32), _) if tipo_w(*t) == ValType::I64 => {
                        self.i(I::I64ExtendI32U);
                        self.guardar(ValType::I64)
                    }
                    (Some(vt), _) => self.guardar(vt),
                };
                for (v, ta) in vals.iter().zip(&tipos) {
                    self.soltar(*v, *ta);
                }
                self.propagar_error(*pos);
                r
            }
            Expr::Lib(l, args, t, pos) => {
                let nombre = nombre_lib(*l);
                // Los textos se pasan con su propia referencia (la función los consume); las listas se prestan.
                let (mut vs, mut prestadas) = (vec![0], Vec::new());
                for (i, a) in args.iter().enumerate() {
                    let ta = self.tipo(a);
                    if ta.es_lista() || ta.es_diccionario() {
                        let despues: Vec<&Expr> = args[i + 1..].iter().collect();
                        let (v, propia) = self.expr_prestada_si(a, &despues);
                        if propia {
                            prestadas.push((v, ta));
                        }
                        vs.push(v);
                    } else {
                        let v = self.expr(a);
                        vs.push(self.a_crudo(v, ta));
                    }
                }
                let r = self.rt(nombre, &vs);
                // (Antes de salir si hubo un error: si no, lo prestado que es propio se quedaría sin soltar.)
                for (v, ta) in prestadas {
                    self.soltar(v, ta);
                }
                self.propagar_error(*pos);
                match r {
                    Some(r) if *t != Tipo::Nada => self.desde_crudo(r, *t),
                    _ => self.constante_i64(0),
                }
            }
            Expr::Leer(mensaje, pos) => {
                let m = self.expr(mensaje);
                let r = self.rt("rau_leer", &[0, m]).expect("devuelve un texto");
                self.propagar_error(*pos);
                r
            }
            Expr::EnumATexto(x, i) => {
                let v = self.expr(x);
                self.i(I::GlobalGet(self.e.desc_enums[*i as usize]));
                let d = self.guardar(ValType::I64);
                self.rt("rau_texto_de_enum", &[d, v]).expect("devuelve un texto")
            }
            Expr::Nueva(indice, valores, _) => {
                self.i(I::GlobalGet(self.e.desc_estructuras[*indice as usize]));
                let d = self.guardar(ValType::I64);
                let o = self.rt("rau_estructura_nueva", &[d]).expect("devuelve un objeto");
                for (i, valor) in valores.iter().enumerate() {
                    let tc = self.p.estructuras[*indice as usize].campos[i].1;
                    let v = self.expr(valor);
                    let crudo = self.a_crudo(v, tc);
                    self.guardar_ranura(o, OFF_CAMPOS + 8 * i as u64, crudo);
                }
                o
            }
            Expr::Campo(objeto, indice, tc, pos) => {
                let (ov, propio) = self.expr_prestada_si(objeto, &[]);
                self.comprobar_con_valor(ov, *pos);
                let crudo = self.cargar_ranura(ov, OFF_CAMPOS + 8 * *indice as u64);
                let v = self.desde_crudo(crudo, *tc);
                // El campo leído es una referencia propia: se cuenta antes de soltar el objeto.
                self.retener(v, *tc);
                if propio {
                    let t = self.tipo(objeto);
                    self.soltar(ov, t);
                }
                v
            }
            Expr::Lista(items, tipo) => {
                let elem = tipo.elemento().expect("la semántica solo crea listas con tipo de lista");
                let codigo = self.clase(elem);
                let n = self.constante_i64(items.len() as i64);
                let l = self.rt("rau_lista_nueva", &[codigo, n]).expect("devuelve una lista");
                if !items.is_empty() {
                    // Se crea con sitio para todos: cada elemento va directo a su ranura, y el largo al final (si un
                    // elemento da error, la lista sigue vacía).
                    let datos = self.leer_u32(l, OFF_DATOS);
                    for (k, it) in items.iter().enumerate() {
                        let v = self.expr(it);
                        let crudo = self.a_crudo(v, elem);
                        if Self::compacta(elem) {
                            self.puntero(datos);
                            self.i(I::LocalGet(crudo));
                            self.i(I::I64Store8(mem(k as u64, 0)));
                        } else {
                            self.guardar_ranura(datos, 8 * k as u64, crudo);
                        }
                    }
                    self.puntero(l);
                    self.i(I::I32Const(items.len() as i32));
                    self.i(I::I32Store(mem(OFF_LEN, 2)));
                }
                l
            }
            Expr::Dic(pares, tipo) => {
                let (tk, tv) = tipo.dic_tipos().expect("la semántica solo crea diccionarios con tipo de diccionario");
                let texto = self.constante_i64((tk == Tipo::Texto) as i64);
                let clase_v = self.clase(tv);
                let d = self.rt("rau_dic_nuevo", &[texto, clase_v]).expect("devuelve un diccionario");
                for (k, v) in pares {
                    let (kv, vv) = (self.expr(k), self.expr(v));
                    let crudo = self.a_crudo(vv, tv);
                    self.rt("rau_dic_poner", &[0, d, kv, crudo]);
                }
                d
            }
            Expr::Indice(lista, indice, elem, pos) => {
                let (lv, propia) = self.expr_prestada_si(lista, &[indice]);
                let iv = self.expr(indice);
                let crudo = if self.tipo(lista).es_diccionario() {
                    let r = self.rt("rau_dic_obtener", &[0, lv, iv]).expect("devuelve un valor");
                    self.propagar_error(*pos);
                    r
                } else {
                    let dir = self.direccion_elemento(lv, iv, *elem, *pos);
                    self.cargar_elemento(dir, *elem)
                };
                let v = self.desde_crudo(crudo, *elem);
                // El valor leído es una referencia propia: se cuenta antes de soltar la lista.
                self.retener(v, *elem);
                if propia {
                    let t = self.tipo(lista);
                    self.soltar(lv, t);
                }
                v
            }
            Expr::Largo(lista) => {
                let (lv, propia) = self.expr_prestada_si(lista, &[]);
                let largo = if self.tipo(lista).es_diccionario() {
                    self.rt("rau_dic_largo", &[lv]).expect("devuelve un entero")
                } else {
                    self.leer_u32(lv, OFF_LEN)
                };
                if propia {
                    let t = self.tipo(lista);
                    self.soltar(lv, t);
                }
                largo
            }
            Expr::Agregar(lista, valor) => {
                let elem = self.tipo(lista).elemento().expect("la semántica solo agrega a listas");
                let (lv, propia) = self.expr_prestada_si(lista, &[valor]);
                let v = self.expr(valor);
                let crudo = self.a_crudo(v, elem);
                // Si cabe, se escribe en línea (lo normal: la capacidad crece al doble); si no, el runtime amplía
                // la lista o avisa de que es la lista vacía compartida (capacidad 0).
                let largo = self.leer_u32(lv, OFF_LEN);
                let cap = self.leer_u32(lv, OFF_CAP);
                self.i(I::LocalGet(largo));
                self.i(I::LocalGet(cap));
                self.i(I::I64LtU);
                self.abrir(I::If(BlockType::Empty));
                let datos = self.leer_u32(lv, OFF_DATOS);
                self.i(I::LocalGet(datos));
                self.i(I::LocalGet(largo));
                self.escalar(elem);
                self.i(I::I64Add);
                let dir = self.guardar(ValType::I64);
                self.guardar_elemento(dir, crudo, elem);
                self.puntero(lv);
                self.i(I::LocalGet(largo));
                self.i(I::I32WrapI64);
                self.i(I::I32Const(1));
                self.i(I::I32Add);
                self.i(I::I32Store(mem(OFF_LEN, 2)));
                self.i(I::Else);
                self.rt("rau_lista_agregar", &[0, lv, crudo]);
                self.propagar_error(Pos::NINGUNA);
                self.cerrar();
                if propia {
                    let t = self.tipo(lista);
                    self.soltar(lv, t);
                }
                self.constante_i64(0)
            }
            Expr::Extender(lista, otra) => {
                let t = self.tipo(lista);
                let elem = t.elemento().expect("la semántica solo extiende listas");
                let (lv, propia) = self.expr_prestada_si(lista, &[otra]);
                let (ov, propia_o) = self.expr_prestada_si(otra, &[]);
                let k = self.clase(elem);
                self.rt("rau_lista_extender", &[0, lv, ov, k]);
                if propia {
                    self.soltar(lv, t);
                }
                if propia_o {
                    self.soltar(ov, t);
                }
                self.propagar_error(Pos::NINGUNA);
                self.constante_i64(0)
            }
            Expr::Imprimir(args) => {
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        self.rt("rau_imprimir_espacio", &[0]);
                    }
                    let t = self.tipo(a);
                    let v = self.expr(a);
                    let n = match t {
                        Tipo::Entero => "rau_imprimir_entero",
                        Tipo::Decimal => "rau_imprimir_decimal",
                        Tipo::Booleano => "rau_imprimir_booleano",
                        t if t.es_lista() => "rau_imprimir_lista",
                        t if t.es_diccionario() => "rau_imprimir_dic",
                        Tipo::Estructura(_) => "rau_imprimir_estructura",
                        _ => "rau_imprimir_texto",
                    };
                    self.rt(n, &[0, v]);
                }
                self.rt("rau_imprimir_fin", &[0]);
                self.propagar_error(Pos::NINGUNA);
                self.constante_i64(0)
            }
            Expr::ATexto(x) => {
                let t = self.tipo(x);
                let v = self.expr(x);
                let n = match t {
                    Tipo::Entero => "rau_texto_de_entero",
                    Tipo::Decimal => "rau_texto_de_decimal",
                    Tipo::Booleano => "rau_texto_de_booleano",
                    t if t.es_lista() => "rau_texto_de_lista",
                    t if t.es_diccionario() => "rau_texto_de_dic",
                    Tipo::Estructura(_) => "rau_texto_de_estructura",
                    _ => return v,
                };
                self.rt(n, &[v]).expect("devuelve un texto")
            }
            Expr::AEntero(x, t, pos) => {
                let v = self.expr(x);
                match t {
                    Tipo::Booleano => {
                        self.i(I::LocalGet(v));
                        self.i(I::I64ExtendI32U);
                        self.guardar(ValType::I64)
                    }
                    Tipo::Decimal => {
                        // Debe caber en [-2^63, 2^63); los NaN también cuentan como fuera de rango.
                        self.i(I::LocalGet(v));
                        self.i(I::F64Const((-9_223_372_036_854_775_808.0f64).into()));
                        self.i(I::F64Ge);
                        self.i(I::LocalGet(v));
                        self.i(I::F64Const(9_223_372_036_854_775_808.0f64.into()));
                        self.i(I::F64Lt);
                        self.i(I::I32And);
                        self.i(I::I32Eqz);
                        self.error_si_pila(Some(Fallo::Conversion), *pos);
                        self.i(I::LocalGet(v));
                        self.i(I::I64TruncF64S);
                        self.guardar(ValType::I64)
                    }
                    Tipo::Texto => {
                        let r = self.rt("rau_texto_a_entero", &[0, v]).expect("devuelve un entero");
                        self.propagar_error(*pos);
                        r
                    }
                    _ => v,
                }
            }
            Expr::ADecimal(x, t, pos) => {
                let v = self.expr(x);
                match t {
                    Tipo::Booleano => {
                        self.i(I::LocalGet(v));
                        self.i(I::F64ConvertI32U);
                        self.guardar(ValType::F64)
                    }
                    Tipo::Entero => {
                        self.i(I::LocalGet(v));
                        self.i(I::F64ConvertI64S);
                        self.guardar(ValType::F64)
                    }
                    Tipo::Texto => {
                        let r = self.rt("rau_texto_a_decimal", &[0, v]).expect("devuelve un decimal");
                        self.propagar_error(*pos);
                        r
                    }
                    _ => v,
                }
            }
            Expr::NegEntero(x, pos) => {
                let v = self.expr(x);
                self.i(I::LocalGet(v));
                self.i(I::I64Const(i64::MIN));
                self.i(I::I64Eq);
                self.error_si_pila(Some(Fallo::Desbordamiento), *pos);
                self.i(I::I64Const(0));
                self.i(I::LocalGet(v));
                self.i(I::I64Sub);
                self.guardar(ValType::I64)
            }
            Expr::NegDecimal(x) => {
                let v = self.expr(x);
                self.i(I::LocalGet(v));
                self.i(I::F64Neg);
                self.guardar(ValType::F64)
            }
            Expr::No(x) => {
                let v = self.expr(x);
                self.i(I::LocalGet(v));
                self.i(I::I32Eqz);
                self.guardar(ValType::I32)
            }
            Expr::Y(a, c) | Expr::O(a, c) => {
                let r = self.temp(ValType::I32);
                let va = self.expr(a);
                self.i(I::LocalGet(va));
                self.i(I::LocalSet(r));
                self.i(I::LocalGet(va));
                if matches!(e, Expr::O(..)) {
                    self.i(I::I32Eqz);
                }
                self.abrir(I::If(BlockType::Empty));
                let vc = self.expr(c);
                self.i(I::LocalGet(vc));
                self.i(I::LocalSet(r));
                self.cerrar();
                r
            }
            Expr::Binaria(Op::CmpProfundo(c, t), a, b, pos) => {
                let (x, propia_x) = self.expr_prestada_si(a, &[b]);
                let (y, propia_y) = self.expr_prestada_si(b, &[]);
                if matches!(t, Tipo::Estructura(_)) {
                    // Una variable de estructura sin valor es nula: compararla es un error, como leer un campo.
                    self.comprobar_con_valor(x, *pos);
                    self.comprobar_con_valor(y, *pos);
                }
                let k = self.constante_i64(i64::from(matches!(c, Cmp::Distinto)));
                let cl = self.clase(*t);
                let r = self.rt("rau_valores_iguales", &[0, x, y, cl, k]).expect("devuelve un entero");
                if propia_x {
                    self.soltar(x, *t);
                }
                if propia_y {
                    self.soltar(y, *t);
                }
                self.propagar_error(*pos);
                self.i(I::LocalGet(r));
                self.i(I::I32WrapI64);
                self.guardar(ValType::I32)
            }
            Expr::Binaria(Op::ConcatLista(t), a, b, _) => {
                let (x, propia_x) = self.expr_prestada_si(a, &[b]);
                let (y, propia_y) = self.expr_prestada_si(b, &[]);
                let elem = t.elemento().expect("la semántica solo concatena listas");
                let k = self.clase(elem);
                let r = self.rt("rau_listas_concatenar", &[x, y, k]).expect("devuelve una lista");
                if propia_x {
                    self.soltar(x, *t);
                }
                if propia_y {
                    self.soltar(y, *t);
                }
                r
            }
            Expr::Binaria(op, a, c, pos) => {
                let divisor_constante = match c.as_ref() {
                    Expr::Entero(k) => Some(*k),
                    _ => None,
                };
                let (x, y) = (self.operando(a), self.operando(c));
                self.binaria(*op, x, y, *pos, divisor_constante)
            }
        }
    }

    /// `//` o `%` con redondeo hacia abajo, como en Python. Quien llama ya descartó `y == 0` y `i64::MIN // -1`.
    fn division_con_signo(&mut self, ar: Arit, x: u32, y: u32) -> u32 {
        self.i(I::LocalGet(x));
        self.i(I::LocalGet(y));
        self.i(I::I64DivS);
        let q = self.guardar(ValType::I64);
        self.i(I::LocalGet(x));
        self.i(I::LocalGet(q));
        self.i(I::LocalGet(y));
        self.i(I::I64Mul);
        self.i(I::I64Sub);
        let r = self.guardar(ValType::I64);
        // Ajuste de Python: el resto toma el signo del divisor.
        self.i(I::LocalGet(r));
        self.i(I::I64Const(0));
        self.i(I::I64Ne);
        self.i(I::LocalGet(r));
        self.i(I::LocalGet(y));
        self.i(I::I64Xor);
        self.i(I::I64Const(0));
        self.i(I::I64LtS);
        self.i(I::I32And);
        let ajusta = self.guardar(ValType::I32);
        if ar == Arit::DivEntera {
            self.i(I::LocalGet(q));
            self.i(I::LocalGet(ajusta));
            self.i(I::I64ExtendI32U);
            self.i(I::I64Sub);
        } else {
            self.i(I::LocalGet(r));
            self.i(I::LocalGet(y));
            self.i(I::I64Add);
            self.i(I::LocalGet(r));
            self.i(I::LocalGet(ajusta));
            self.i(I::Select);
        }
        self.guardar(ValType::I64)
    }

    fn binaria(&mut self, op: Op, x: u32, y: u32, pos: Pos, divisor_constante: Option<i64>) -> u32 {
        match op {
            Op::AritEntero(ar) => match ar {
                Arit::Suma | Arit::Resta => {
                    self.i(I::LocalGet(x));
                    self.i(I::LocalGet(y));
                    self.i(if ar == Arit::Suma { I::I64Add } else { I::I64Sub });
                    let r = self.guardar(ValType::I64);
                    // Suma: desborda si los dos operandos tienen el mismo signo y el resultado otro.
                    // Resta: si los operandos tienen signos distintos y el resultado el del segundo.
                    if ar == Arit::Suma {
                        self.i(I::LocalGet(x));
                        self.i(I::LocalGet(r));
                        self.i(I::I64Xor);
                        self.i(I::LocalGet(y));
                        self.i(I::LocalGet(r));
                        self.i(I::I64Xor);
                    } else {
                        self.i(I::LocalGet(x));
                        self.i(I::LocalGet(y));
                        self.i(I::I64Xor);
                        self.i(I::LocalGet(x));
                        self.i(I::LocalGet(r));
                        self.i(I::I64Xor);
                    }
                    self.i(I::I64And);
                    self.i(I::I64Const(0));
                    self.i(I::I64LtS);
                    self.error_si_pila(Some(Fallo::Desbordamiento), pos);
                    r
                }
                Arit::Mult => {
                    self.i(I::LocalGet(x));
                    self.i(I::LocalGet(y));
                    self.i(I::I64Mul);
                    let r = self.guardar(ValType::I64);
                    // Desborda si x != 0 y r / x != y; con x == -1, la división no vale (MIN / -1): desborda si y == MIN.
                    let malo = self.temp(ValType::I32);
                    self.i(I::LocalGet(x));
                    self.i(I::I64Const(-1));
                    self.i(I::I64Eq);
                    self.abrir(I::If(BlockType::Empty));
                    self.i(I::LocalGet(y));
                    self.i(I::I64Const(i64::MIN));
                    self.i(I::I64Eq);
                    self.i(I::LocalSet(malo));
                    self.i(I::Else);
                    self.i(I::LocalGet(x));
                    self.i(I::I64Eqz);
                    self.abrir(I::If(BlockType::Empty));
                    self.i(I::I32Const(0));
                    self.i(I::LocalSet(malo));
                    self.i(I::Else);
                    self.i(I::LocalGet(r));
                    self.i(I::LocalGet(x));
                    self.i(I::I64DivS);
                    self.i(I::LocalGet(y));
                    self.i(I::I64Ne);
                    self.i(I::LocalSet(malo));
                    self.cerrar();
                    self.cerrar();
                    self.i(I::LocalGet(malo));
                    self.error_si_pila(Some(Fallo::Desbordamiento), pos);
                    r
                }
                Arit::DivEntera | Arit::Modulo => {
                    // Con un divisor constante distinto de 0 y de -1 no hacen falta las comprobaciones.
                    if divisor_constante.is_some_and(|k| k != 0 && k != -1) {
                        return self.division_con_signo(ar, x, y);
                    }
                    self.i(I::LocalGet(y));
                    self.i(I::I64Eqz);
                    self.error_si_pila(Some(Fallo::DivisionCero), pos);
                    self.i(I::LocalGet(x));
                    self.i(I::I64Const(i64::MIN));
                    self.i(I::I64Eq);
                    self.i(I::LocalGet(y));
                    self.i(I::I64Const(-1));
                    self.i(I::I64Eq);
                    self.i(I::I32And);
                    self.error_si_pila(Some(Fallo::Desbordamiento), pos);
                    self.division_con_signo(ar, x, y)
                }
                Arit::Div => unreachable!("`/` siempre da decimal"),
            },
            Op::AritDecimal(ar) => {
                if matches!(ar, Arit::Div | Arit::DivEntera | Arit::Modulo) {
                    self.i(I::LocalGet(y));
                    self.i(I::F64Const(0.0f64.into()));
                    self.i(I::F64Eq);
                    self.error_si_pila(Some(Fallo::DivisionCero), pos);
                }
                self.i(I::LocalGet(x));
                self.i(I::LocalGet(y));
                match ar {
                    Arit::Suma => self.i(I::F64Add),
                    Arit::Resta => self.i(I::F64Sub),
                    Arit::Mult => self.i(I::F64Mul),
                    Arit::Div => self.i(I::F64Div),
                    Arit::DivEntera => {
                        self.i(I::F64Div);
                        self.i(I::F64Floor);
                    }
                    Arit::Modulo => {
                        // x - piso(x / y) * y, como en Python.
                        self.i(I::F64Div);
                        self.i(I::F64Floor);
                        self.i(I::LocalGet(y));
                        self.i(I::F64Mul);
                        let q = self.guardar(ValType::F64);
                        self.i(I::LocalGet(x));
                        self.i(I::LocalGet(q));
                        self.i(I::F64Sub);
                    }
                }
                self.guardar(ValType::F64)
            }
            Op::CmpEntero(c) | Op::CmpBooleano(c) => {
                let es_bool = matches!(op, Op::CmpBooleano(_));
                self.i(I::LocalGet(x));
                self.i(I::LocalGet(y));
                self.i(match (c, es_bool) {
                    (Cmp::Igual, false) => I::I64Eq,
                    (Cmp::Distinto, false) => I::I64Ne,
                    (Cmp::Menor, false) => I::I64LtS,
                    (Cmp::MenorIg, false) => I::I64LeS,
                    (Cmp::Mayor, false) => I::I64GtS,
                    (Cmp::MayorIg, false) => I::I64GeS,
                    (Cmp::Igual, true) => I::I32Eq,
                    (Cmp::Distinto, true) => I::I32Ne,
                    (Cmp::Menor, true) => I::I32LtU,
                    (Cmp::MenorIg, true) => I::I32LeU,
                    (Cmp::Mayor, true) => I::I32GtU,
                    (Cmp::MayorIg, true) => I::I32GeU,
                });
                self.guardar(ValType::I32)
            }
            Op::CmpDecimal(c) => {
                self.i(I::LocalGet(x));
                self.i(I::LocalGet(y));
                self.i(match c {
                    Cmp::Igual => I::F64Eq,
                    Cmp::Distinto => I::F64Ne,
                    Cmp::Menor => I::F64Lt,
                    Cmp::MenorIg => I::F64Le,
                    Cmp::Mayor => I::F64Gt,
                    Cmp::MayorIg => I::F64Ge,
                });
                self.guardar(ValType::I32)
            }
            Op::CmpTexto(c) => {
                let codigo = match c {
                    Cmp::Igual => 0,
                    Cmp::Distinto => 1,
                    Cmp::Menor => 2,
                    Cmp::MenorIg => 3,
                    Cmp::Mayor => 4,
                    Cmp::MayorIg => 5,
                };
                let k = self.constante_i64(codigo);
                let r = self.rt("rau_comparar_textos", &[x, y, k]).expect("devuelve un entero");
                self.i(I::LocalGet(r));
                self.i(I::I32WrapI64);
                self.guardar(ValType::I32)
            }
            Op::CmpProfundo(..) | Op::ConcatLista(_) => unreachable!("se traducen en `expr`, que toma prestados los operandos"),
            Op::Concatenar => self.rt("rau_concatenar", &[x, y]).expect("devuelve un texto"),
        }
    }
}

fn nombre_lib(l: Lib) -> &'static str {
    match l {
        Lib::LeerArchivo => "rau_lib_leer_archivo",
        Lib::EscribirArchivo => "rau_lib_escribir_archivo",
        Lib::AgregarArchivo => "rau_lib_agregar_archivo",
        Lib::ExisteArchivo => "rau_lib_existe_archivo",
        Lib::LargoTexto => "rau_lib_largo_texto",
        Lib::Mayusculas => "rau_lib_mayusculas",
        Lib::Minusculas => "rau_lib_minusculas",
        Lib::Recortar => "rau_lib_recortar",
        Lib::ContieneTexto => "rau_lib_contiene_texto",
        Lib::Reemplazar => "rau_lib_reemplazar",
        Lib::Dividir => "rau_lib_dividir",
        Lib::Unir => "rau_lib_unir",
        Lib::Ordenar => "rau_lib_ordenar",
        Lib::Invertir => "rau_lib_invertir",
        Lib::ContieneLista => "rau_lib_contiene_lista",
        Lib::Sacar => "rau_lib_sacar",
        Lib::Claves => "rau_lib_claves",
        Lib::Valores => "rau_lib_valores",
        Lib::Tiene => "rau_lib_tiene",
        Lib::Quitar => "rau_lib_quitar",
        Lib::Aleatorio => "rau_lib_aleatorio",
        Lib::AleatorioEntre => "rau_lib_aleatorio_entre",
        Lib::Semilla => "rau_lib_semilla",
        Lib::Ahora => "rau_lib_ahora",
        Lib::Esperar => "rau_lib_esperar",
        Lib::TcpEscuchar => "rau_lib_tcp_escuchar",
        Lib::TcpPuerto => "rau_lib_tcp_puerto",
        Lib::TcpAceptar => "rau_lib_tcp_aceptar",
        Lib::TcpEsperar => "rau_lib_tcp_esperar",
        Lib::TcpLeer => "rau_lib_tcp_leer",
        Lib::TcpEnviar => "rau_lib_tcp_enviar",
        Lib::TcpEnviarArchivo => "rau_lib_tcp_enviar_archivo",
        Lib::TcpEnviarArchivoGzip => "rau_lib_tcp_enviar_archivo_gzip",
        Lib::TamanoArchivo => "rau_lib_tamano_archivo",
        Lib::ModificadoArchivo => "rau_lib_modificado_archivo",
        Lib::HttpObtener => "rau_lib_http_obtener",
        Lib::HttpPedir => "rau_lib_http_pedir",
        Lib::CrearFecha => "rau_lib_crear_fecha",
        Lib::FormatearFecha => "rau_lib_formatear_fecha",
        Lib::FormatearFechaEn => "rau_lib_formatear_fecha_en",
        Lib::TcpCerrar => "rau_lib_tcp_cerrar",
        Lib::Entorno => "rau_lib_entorno",
        Lib::Bytes => "rau_lib_bytes",
        Lib::TextoDeBytes => "rau_lib_texto_de_bytes",
        Lib::LeerBytes => "rau_lib_leer_bytes",
        Lib::EscribirBytes => "rau_lib_escribir_bytes",
        Lib::EsLetra => "rau_lib_es_letra",
        Lib::EsAlfanumerico => "rau_lib_es_alfanumerico",
        Lib::Argumentos => "rau_lib_argumentos",
        Lib::Salir => "rau_lib_salir",
        Lib::EjecutarPrograma => "rau_lib_ejecutar_programa",
        Lib::CrearCarpeta => "rau_lib_crear_carpeta",
        Lib::BorrarArchivo => "rau_lib_borrar_archivo",
        Lib::LeerEntrada => "rau_lib_leer_entrada",
        Lib::ImprimirError => "rau_lib_imprimir_error",
        Lib::LiberarCiclos => "rau_lib_liberar_ciclos",
        Lib::Letras => "rau_lib_letras",
        Lib::EmpiezaCon => "rau_lib_empieza_con",
        Lib::TerminaCon => "rau_lib_termina_con",
        Lib::Posicion => "rau_lib_posicion",
        Lib::Subtexto => "rau_lib_subtexto",
        Lib::SacarEn => "rau_lib_sacar_en",
        Lib::Insertar => "rau_lib_insertar",
        Lib::Sublista => "rau_lib_sublista",
        Lib::Repetir => "rau_lib_repetir",
        Lib::Suma => "rau_lib_suma",
        Lib::MinimoLista => "rau_lib_minimo_lista",
        Lib::MaximoLista => "rau_lib_maximo_lista",
    }
}
