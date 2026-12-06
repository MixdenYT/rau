//! El compilador de Rau para usarlo desde JavaScript: compila los scripts de un proyecto a un módulo de
//! WebAssembly y da los errores con su archivo, línea y columna. Se compila él mismo a WebAssembly
//! (`herramientas/compilador-wasm.sh`) y lleva dentro el runtime, así que en un navegador o en Electron no hace
//! falta nada más (ver `js/compilador.mjs`).
//!
//! La API es de C para no depender de `wasm-bindgen`: el anfitrión reserva memoria con `rau_web_reservar`, escribe
//! la entrada en JSON, llama a `rau_web_compilar` y lee el resultado con los `*_puntero`/`*_largo`.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use rau_sintaxis::modulos::Fuentes;
use rau_sintaxis::Diagnostico;
use serde_json::{json, Value};
use std::cell::RefCell;

/// Un error en un archivo concreto. Las líneas y columnas empiezan en 1 (las columnas cuentan caracteres).
#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub archivo: String,
    pub linea: usize,
    pub columna: usize,
    pub linea_fin: usize,
    pub columna_fin: usize,
    /// Posición en bytes dentro del archivo.
    pub inicio: usize,
    pub fin: usize,
    pub mensaje: String,
    pub etiqueta: String,
    pub nota: Option<String>,
}

pub struct Resultado {
    /// El módulo, si no hubo errores.
    pub modulo: Option<Vec<u8>>,
    pub errores: Vec<Error>,
    /// Cada archivo y dónde empiezan sus posiciones en el programa: así se sitúan los errores de ejecución.
    pub archivos: Vec<(String, usize)>,
}

/// Línea y columna (desde 1) de la posición `byte` de `texto`.
fn linea_columna(texto: &str, byte: usize) -> (usize, usize) {
    // El límite de carácter anterior (`floor_char_boundary` no está en Rust 1.85, la versión mínima).
    let byte = (0..=byte.min(texto.len())).rev().find(|&i| texto.is_char_boundary(i)).unwrap_or(0);
    let antes = &texto[..byte];
    let linea = antes.matches('\n').count() + 1;
    let columna = antes.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (linea, columna)
}

fn situar(fuentes: &Fuentes, d: &Diagnostico) -> Error {
    let (archivo, texto, r) = match fuentes.localizar(&d.span) {
        Some((f, r)) => (f.clave.clone(), f.texto.as_str(), r),
        None => (String::new(), "", 0..0),
    };
    let (linea, columna) = linea_columna(texto, r.start);
    let (linea_fin, columna_fin) = linea_columna(texto, r.end);
    Error { archivo, linea, columna, linea_fin, columna_fin, inicio: r.start, fin: r.end, mensaje: d.mensaje.clone(), etiqueta: d.etiqueta.clone(), nota: d.nota.clone() }
}

/// Compila todos los archivos (clave y texto) como un solo programa. Ninguno puede tener código suelto: son
/// clases, funciones, `externa`, etc. Lo que importen se busca entre ellos mismos.
pub fn compilar(archivos: &[(String, String)]) -> Resultado {
    let leer = |k: &str| archivos.iter().find(|(c, _)| c == k).map(|(c, t)| (c.clone(), t.clone()));
    let (fuentes, ast) = rau_sintaxis::modulos::cargar_varios(archivos, &leer);
    let bases = fuentes.0.iter().map(|f| (f.clave.clone(), f.base)).collect();
    let mut r = Resultado { modulo: None, errores: Vec::new(), archivos: bases };
    let ast = match ast {
        Ok(a) => a,
        Err(d) => {
            r.errores.push(situar(&fuentes, &d));
            return r;
        }
    };
    match rau_semantica::comprobar(&ast) {
        Ok(hir) => match rau_wasm::compilar(&hir) {
            Ok(m) => r.modulo = Some(m),
            Err(e) => r.errores.push(Error {
                archivo: String::new(), linea: 0, columna: 0, linea_fin: 0, columna_fin: 0, inicio: 0, fin: 0,
                mensaje: format!("error interno al generar WebAssembly: {e}"), etiqueta: String::new(), nota: None,
            }),
        },
        Err(errores) => r.errores.extend(errores.iter().map(|d| situar(&fuentes, d))),
    }
    r
}

/// El resultado sin el módulo, en JSON: `{"ok", "errores": [...], "archivos": [{"clave", "base"}]}`.
pub fn resultado_json(r: &Resultado) -> String {
    let errores: Vec<Value> = r.errores.iter().map(|e| json!({
        "archivo": e.archivo, "linea": e.linea, "columna": e.columna, "linea_fin": e.linea_fin, "columna_fin": e.columna_fin,
        "inicio": e.inicio, "fin": e.fin, "mensaje": e.mensaje, "etiqueta": e.etiqueta, "nota": e.nota,
    })).collect();
    let archivos: Vec<Value> = r.archivos.iter().map(|(c, b)| json!({ "clave": c, "base": b })).collect();
    json!({ "ok": r.modulo.is_some(), "errores": errores, "archivos": archivos }).to_string()
}

/// Da formato a un archivo de Rau (como `rau formato`): el texto formateado, o el error si no es válido.
pub fn formatear(texto: &str) -> Result<String, String> {
    rau_sintaxis::formato::formatear(texto).map_err(|d| d.mensaje)
}

// ---------- API para JavaScript ----------

thread_local! {
    static MODULO: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static TEXTO: RefCell<String> = const { RefCell::new(String::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_web_reservar(largo: usize) -> *mut u8 {
    let mut v = std::mem::ManuallyDrop::new(Vec::<u8>::with_capacity(largo.max(1)));
    v.as_mut_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_web_liberar(puntero: *mut u8, largo: usize) {
    drop(unsafe { Vec::from_raw_parts(puntero, 0, largo.max(1)) });
}

fn entrada(puntero: *const u8, largo: usize) -> String {
    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(puntero, largo) }).into_owned()
}

/// Compila. La entrada es JSON: `{"archivos": [["clave", "texto"], ...]}`. Devuelve 1 si hay módulo. El
/// resultado queda en `rau_web_texto_*` (JSON, ver `resultado_json`) y el módulo en `rau_web_modulo_*`.
#[unsafe(no_mangle)]
pub extern "C" fn rau_web_compilar(puntero: *const u8, largo: usize) -> u32 {
    let archivos: Vec<(String, String)> = serde_json::from_str::<Value>(&entrada(puntero, largo))
        .ok()
        .and_then(|v| v.get("archivos").cloned())
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    let r = compilar(&archivos);
    TEXTO.with(|t| *t.borrow_mut() = resultado_json(&r));
    let ok = r.modulo.is_some();
    MODULO.with(|m| *m.borrow_mut() = r.modulo.unwrap_or_default());
    ok as u32
}

/// Formatea el texto de entrada. Devuelve 1 si se pudo; el texto formateado (o el mensaje de error) queda en
/// `rau_web_texto_*`.
#[unsafe(no_mangle)]
pub extern "C" fn rau_web_formatear(puntero: *const u8, largo: usize) -> u32 {
    let (ok, t) = match formatear(&entrada(puntero, largo)) {
        Ok(t) => (1, t),
        Err(e) => (0, e),
    };
    TEXTO.with(|x| *x.borrow_mut() = t);
    ok
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_web_texto_puntero() -> *const u8 {
    TEXTO.with(|t| t.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_web_texto_largo() -> usize {
    TEXTO.with(|t| t.borrow().len())
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_web_modulo_puntero() -> *const u8 {
    MODULO.with(|m| m.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_web_modulo_largo() -> usize {
    MODULO.with(|m| m.borrow().len())
}

/// El runtime de Rau para `wasm32` (el que importan los módulos compilados).
#[unsafe(no_mangle)]
pub extern "C" fn rau_web_runtime_puntero() -> *const u8 {
    rau_wasm::RUNTIME.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_web_runtime_largo() -> usize {
    rau_wasm::RUNTIME.len()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn compila_varios_archivos_y_situa_los_errores() {
        let motor = ("motor.rau".to_string(), "externa tipo Nodo\nexterna evento empieza()\n".to_string());
        let bien = ("jugador.rau".to_string(), "clase Jugador extiende Nodo:\n    vida = 3\n    cuando empieza():\n        vida -= 1\n".to_string());
        let r = compilar(&[motor.clone(), bien.clone()]);
        assert!(r.errores.is_empty(), "{:?}", r.errores);
        assert!(r.modulo.as_ref().is_some_and(|m| m.starts_with(b"\0asm")));
        assert_eq!(r.archivos.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["motor.rau", "jugador.rau"]);

        let mal = ("enemigo.rau".to_string(), "clase Enemigo extiende Nodo:\n    cuando empieza():\n        vida = \"á\" + 1\n".to_string());
        let r = compilar(&[motor, bien, mal]);
        assert!(r.modulo.is_none());
        let e = &r.errores[0];
        assert_eq!((e.archivo.as_str(), e.linea, e.columna), ("enemigo.rau", 3, 16), "{e:?}");
        let json: Value = serde_json::from_str(&resultado_json(&r)).unwrap();
        assert_eq!(json["ok"], false);
        assert_eq!(json["errores"][0]["archivo"], "enemigo.rau");
    }

    #[test]
    fn los_scripts_no_pueden_tener_codigo_suelto() {
        let r = compilar(&[("a.rau".into(), "x = 1\n".into())]);
        assert_eq!(r.errores[0].archivo, "a.rau");
        assert!(r.errores[0].mensaje.contains("un módulo solo puede tener"), "{:?}", r.errores);
    }

    #[test]
    fn lineas_y_columnas_cuentan_caracteres() {
        assert_eq!(linea_columna("ñandú\nab", 0), (1, 1));
        assert_eq!(linea_columna("ñandú\nab", 7), (1, 6));
        assert_eq!(linea_columna("ñandú\nab", 8), (2, 1));
        assert_eq!(linea_columna("ñandú\nab", 4), (1, 4));
        assert_eq!(linea_columna("abc", 99), (1, 4));
    }
}
