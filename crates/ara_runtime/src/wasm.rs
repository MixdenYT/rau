//! Lo que necesita un programa de Ara compilado a WebAssembly (`ara_wasm`) además de las funciones de
//! `soporte`: el contexto, los literales de texto, los descriptores de estructuras y enumeraciones, la memoria
//! para pasar textos desde el anfitrión y la salida de `imprimir`.
//!
//! El anfitrión (el navegador, Node o Falcon Engine) da dos funciones en el módulo `anfitrion`:
//! `escribir(puntero, largo)` recibe la salida en UTF-8 y `ahora()` devuelve los segundos desde 1970.
//! Con la característica `ligero`, además `__ara_convertir` y `__ara_a_decimal` (ver el módulo `ligero`).

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use crate::soporte::{self, Ctx, Descriptor, Texto};
use std::io::{BufRead, Write};

#[link(wasm_import_module = "anfitrion")]
unsafe extern "C" {
    fn escribir(puntero: *const u8, largo: usize);
}

/// La salida de `imprimir`: cada escritura llega entera al anfitrión.
struct Salida;

impl Write for Salida {
    fn write(&mut self, datos: &[u8]) -> std::io::Result<usize> {
        unsafe { escribir(datos.as_ptr(), datos.len()) };
        Ok(datos.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `leer()` no tiene de dónde leer en WebAssembly: siempre llega al final de la entrada.
struct SinEntrada;

impl std::io::Read for SinEntrada {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Ok(0)
    }
}

impl BufRead for SinEntrada {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        Ok(&[])
    }

    fn consume(&mut self, _: usize) {}
}

/// Un contexto nuevo para ejecutar un programa. Vive hasta el final (cada ejecución crea el suyo).
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_ctx() -> *mut Ctx<'static> {
    let salida: &'static mut Salida = Box::leak(Box::new(Salida));
    let entrada: &'static mut SinEntrada = Box::leak(Box::new(SinEntrada));
    Box::into_raw(Box::new(Ctx::nuevo(salida, entrada)))
}

/// Memoria para que el anfitrión copie bytes (un texto) dentro del módulo.
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_reservar(largo: usize) -> *mut u8 {
    let mut v = std::mem::ManuallyDrop::new(Vec::<u8>::with_capacity(largo.max(1)));
    v.as_mut_ptr()
}

/// Devuelve la memoria de `ara_wasm_reservar`.
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_liberar(puntero: *mut u8, largo: usize) {
    drop(unsafe { Vec::from_raw_parts(puntero, 0, largo.max(1)) });
}

fn texto_de(puntero: *const u8, largo: usize) -> String {
    let bytes = unsafe { std::slice::from_raw_parts(puntero, largo) };
    String::from_utf8_lossy(bytes).into_owned()
}

/// Un literal de texto del programa (nunca se libera).
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_literal(puntero: *const u8, largo: usize) -> *mut Texto {
    soporte::texto_inmortal(texto_de(puntero, largo))
}

/// Un texto nuevo (con una referencia propia) a partir de bytes que copió el anfitrión.
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_texto(puntero: *const u8, largo: usize) -> *mut Texto {
    soporte::nuevo(texto_de(puntero, largo))
}

/// El descriptor de una estructura o enumeración; los campos y variantes se añaden después.
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_descriptor(puntero: *const u8, largo: usize) -> *mut Descriptor {
    Box::into_raw(Box::new(Descriptor { nombre: texto_de(puntero, largo), campos: Vec::new(), variantes: Vec::new() }))
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_descriptor_campo(d: *mut Descriptor, puntero: *const u8, largo: usize, clase: i64) {
    unsafe { (*d).campos.push((texto_de(puntero, largo), clase)) }
}

/// Una variante de una enumeración con datos: su nombre y los índices de los campos que usa.
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_descriptor_variante(d: *mut Descriptor, puntero: *const u8, largo: usize, usados: *const u32, n: usize) {
    let usados = unsafe { std::slice::from_raw_parts(usados, n) }.to_vec();
    unsafe { (*d).variantes.push((texto_de(puntero, largo), usados)) }
}

thread_local! {
    static MENSAJE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Prepara el mensaje del error que quedó en `ctx` y devuelve su largo en bytes (0 si no hay error);
/// `ara_wasm_mensaje_puntero` dice dónde está.
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_mensaje(ctx: *mut Ctx<'static>) -> usize {
    let c = unsafe { &*ctx };
    let m = if c.error == 0 { String::new() } else { soporte::mensaje(c) };
    MENSAJE.with(|x| {
        *x.borrow_mut() = m;
        x.borrow().len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_mensaje_puntero() -> *const u8 {
    MENSAJE.with(|x| x.borrow().as_ptr())
}

/// Textos, listas, diccionarios y objetos que siguen en memoria (para comprobar que no hay fugas).
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_vivos() -> i64 {
    soporte::objetos_vivos()
}

/// Los desplazamientos que el código generado usa para leer listas, objetos y el contexto, empaquetados de 8 en
/// 8 bits: `len`, `cap`, `datos`, primer campo de un objeto. `ara_wasm` los da por supuestos y el cargador
/// comprueba al arrancar que coinciden.
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_disposicion() -> u32 {
    (soporte::OFF_LEN as u32) | (soporte::OFF_CAP as u32) << 8 | (soporte::OFF_DATOS as u32) << 16 | (soporte::OFF_CAMPOS as u32) << 24
}

/// El anfitrión hace fallar la operación en curso (una externa) con este mensaje: el programa lo ve como un error
/// de ejecución en la posición de la llamada.
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_fallar(ctx: *mut Ctx<'static>, puntero: *const u8, largo: usize) {
    unsafe { (*ctx).fallar(texto_de(puntero, largo)) }
}

/// Borra el error para seguir ejecutando (el anfitrión ya lo ha mostrado: un evento que falla no para el juego).
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_limpiar_error(ctx: *mut Ctx<'static>) {
    let c = unsafe { &mut *ctx };
    c.error = 0;
    c.pos = 0;
    c.mensaje.clear();
}

/// Dónde están los bytes UTF-8 de un texto de Ara y cuántos son (el texto vacío es el puntero nulo).
#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_texto_puntero(t: *mut Texto) -> *const u8 {
    soporte::bytes_de_texto(t).as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn ara_wasm_texto_largo(t: *mut Texto) -> usize {
    soporte::bytes_de_texto(t).len()
}

/// Con la característica `ligero`, el anfitrión (JavaScript) hace lo que en Rust necesita tablas grandes: las
/// mayúsculas y minúsculas de Unicode y el paso entre decimales y textos. El resultado es el mismo.
///
/// - `__ara_convertir(op, puntero, largo, x) -> u64`: `op` 0 = mayúsculas del texto, 1 = minúsculas, 2 = el decimal `x`
///   como texto (igual que `repr` de Python: `2.0`, `1e+16`, `1.5e-05`, `nan`, `inf`). El anfitrión pide la memoria
///   con `ara_wasm_reservar(n)`, escribe ahí los `n` bytes UTF-8 y devuelve `puntero << 32 | n`.
/// - `__ara_a_decimal(puntero, largo, salida) -> i32`: lee un decimal como `str::parse::<f64>` de Rust (`1.5`, `-2e3`,
///   `.5`, `inf`, `nan`…); si es válido lo escribe en `salida` y devuelve 1, si no, 0.
#[cfg(feature = "ligero")]
pub(crate) mod ligero {
    #[link(wasm_import_module = "anfitrion")]
    unsafe extern "C" {
        // Nombres que un programa no usa para sus externas (que van al mismo módulo `anfitrion`).
        #[link_name = "__ara_convertir"]
        fn convertir(op: u32, puntero: *const u8, largo: usize, x: f64) -> u64;
        #[link_name = "__ara_a_decimal"]
        fn a_decimal(puntero: *const u8, largo: usize, salida: *mut f64) -> i32;
    }

    fn pedir(op: u32, s: &str, x: f64) -> String {
        let r = unsafe { convertir(op, s.as_ptr(), s.len(), x) };
        let (puntero, largo) = ((r >> 32) as usize as *mut u8, (r & 0xffff_ffff) as usize);
        if largo == 0 {
            return String::new();
        }
        // SAFETY: el anfitrión reservó `largo` bytes con `ara_wasm_reservar` (capacidad `largo`) y los llenó de UTF-8.
        unsafe { String::from_utf8_unchecked(Vec::from_raw_parts(puntero, largo, largo)) }
    }

    pub fn mayusculas(s: &str) -> String {
        pedir(0, s, 0.0)
    }

    pub fn minusculas(s: &str) -> String {
        pedir(1, s, 0.0)
    }

    pub fn decimal_a_texto(x: f64) -> String {
        pedir(2, "", x)
    }

    pub fn texto_a_decimal(s: &str) -> Result<f64, ()> {
        let mut x = 0.0;
        if unsafe { a_decimal(s.as_ptr(), s.len(), &mut x) } == 1 { Ok(x) } else { Err(()) }
    }
}
