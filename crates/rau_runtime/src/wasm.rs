//! Lo que necesita un programa de Rau compilado a WebAssembly (`rau_wasm`) además de las funciones de
//! `soporte`: el contexto, los literales de texto, los descriptores de estructuras y enumeraciones, la memoria
//! para pasar textos desde el anfitrión y la salida de `imprimir`.
//!
//! El anfitrión (el navegador, Node o Falcon Engine) da dos funciones en el módulo `anfitrion`:
//! `escribir(puntero, largo)` recibe la salida en UTF-8 y `ahora()` devuelve los segundos desde 1970.
//! Con la característica `ligero`, además `__rau_convertir` y `__rau_a_decimal` (ver el módulo `ligero`).

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use crate::soporte::{self, Ctx, Descriptor, Texto};
#[cfg(not(feature = "sistema"))]
use std::io::BufRead;
use std::io::Write;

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
#[cfg(not(feature = "sistema"))]
struct SinEntrada;

#[cfg(not(feature = "sistema"))]
impl std::io::Read for SinEntrada {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Ok(0)
    }
}

#[cfg(not(feature = "sistema"))]
impl BufRead for SinEntrada {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        Ok(&[])
    }

    fn consume(&mut self, _: usize) {}
}

/// Con la característica `sistema`, los archivos y la entrada los da el anfitrión:
/// `__rau_sistema(op, ruta, largo_ruta, datos, largo_datos) -> u64`.
///
/// - `op` 0: lee el archivo `ruta`. Devuelve `puntero << 32 | largo`: el anfitrión pide la memoria con
///   `rau_wasm_reservar(largo)` y escribe ahí los bytes (o devuelve 0 si el archivo está vacío).
/// - `op` 1: escribe `datos` en el archivo `ruta` (lo crea o lo sustituye); `op` 2: los añade al final. Devuelve 0.
/// - `op` 3: 1 si `ruta` es un archivo que existe, 0 si no.
/// - `op` 4: lee una línea de la entrada, con su salto de línea si lo tiene; se devuelve como en `op` 0.
/// - `op` 5: los argumentos del programa, cada uno terminado en un 0 y el primero el programa (como
///   `/proc/self/cmdline`), o un byte 1 y la línea de órdenes de Windows entera; se devuelve como en `op` 0.
///
/// Si no se puede (el archivo no existe, se acabó la entrada...), devuelve `u64::MAX`.
#[cfg(feature = "sistema")]
pub(crate) mod sistema {
    #[link(wasm_import_module = "anfitrion")]
    unsafe extern "C" {
        #[link_name = "__rau_sistema"]
        fn sistema(op: u32, ruta: *const u8, largo_ruta: usize, datos: *const u8, largo_datos: usize) -> u64;
    }

    fn pedir(op: u32, ruta: &str, datos: &[u8]) -> Option<u64> {
        let r = unsafe { sistema(op, ruta.as_ptr(), ruta.len(), datos.as_ptr(), datos.len()) };
        (r != u64::MAX).then_some(r)
    }

    fn bytes(r: u64) -> Vec<u8> {
        let (puntero, largo) = ((r >> 32) as usize as *mut u8, (r & 0xffff_ffff) as usize);
        if largo == 0 {
            return Vec::new();
        }
        // SAFETY: el anfitrión reservó `largo` bytes con `rau_wasm_reservar` (capacidad `largo`) y los llenó.
        unsafe { Vec::from_raw_parts(puntero, largo, largo) }
    }

    /// `op` 14: escribe `datos` en la salida de errores.
    pub fn escribir_error(datos: &[u8]) -> bool {
        pedir(14, "", datos).is_some()
    }

    pub fn leer(ruta: &str) -> Option<Vec<u8>> {
        pedir(0, ruta, &[]).map(bytes)
    }

    pub fn escribir(ruta: &str, datos: &[u8], al_final: bool) -> bool {
        pedir(if al_final { 2 } else { 1 }, ruta, datos).is_some()
    }

    pub fn existe(ruta: &str) -> bool {
        pedir(3, ruta, &[]) == Some(1)
    }

    /// Los argumentos del programa (`op` 5), como los separa `biblioteca::separar_argumentos`.
    pub fn argumentos() -> Option<Vec<u8>> {
        pedir(5, "", &[]).map(bytes)
    }

    /// La entrada del programa: se le pide al anfitrión línea a línea.
    #[derive(Default)]
    pub struct Entrada {
        linea: Vec<u8>,
        leidos: usize,
    }

    impl std::io::BufRead for Entrada {
        fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
            if self.leidos >= self.linea.len() {
                self.linea = pedir(4, "", &[]).map(bytes).unwrap_or_default();
                self.leidos = 0;
            }
            Ok(&self.linea[self.leidos..])
        }

        fn consume(&mut self, n: usize) {
            self.leidos += n;
        }
    }

    impl std::io::Read for Entrada {
        fn read(&mut self, destino: &mut [u8]) -> std::io::Result<usize> {
            let datos = std::io::BufRead::fill_buf(self)?;
            let n = datos.len().min(destino.len());
            destino[..n].copy_from_slice(&datos[..n]);
            self.leidos += n;
            Ok(n)
        }
    }
}

/// Un contexto nuevo para ejecutar un programa. Vive hasta el final (cada ejecución crea el suyo).
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_ctx() -> *mut Ctx<'static> {
    let salida: &'static mut Salida = Box::leak(Box::new(Salida));
    #[cfg(feature = "sistema")]
    let entrada: &'static mut sistema::Entrada = Box::leak(Box::default());
    #[cfg(not(feature = "sistema"))]
    let entrada: &'static mut SinEntrada = Box::leak(Box::new(SinEntrada));
    Box::into_raw(Box::new(Ctx::nuevo(salida, entrada)))
}

/// Memoria para que el anfitrión copie bytes (un texto) dentro del módulo.
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_reservar(largo: usize) -> *mut u8 {
    let mut v = std::mem::ManuallyDrop::new(Vec::<u8>::with_capacity(largo.max(1)));
    v.as_mut_ptr()
}

/// Devuelve la memoria de `rau_wasm_reservar`.
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_liberar(puntero: *mut u8, largo: usize) {
    drop(unsafe { Vec::from_raw_parts(puntero, 0, largo.max(1)) });
}

fn texto_de(puntero: *const u8, largo: usize) -> String {
    let bytes = unsafe { std::slice::from_raw_parts(puntero, largo) };
    String::from_utf8_lossy(bytes).into_owned()
}

/// Un literal de texto del programa (nunca se libera).
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_literal(puntero: *const u8, largo: usize) -> *mut Texto {
    soporte::texto_inmortal(texto_de(puntero, largo))
}

/// Un texto nuevo (con una referencia propia) a partir de bytes que copió el anfitrión.
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_texto(puntero: *const u8, largo: usize) -> *mut Texto {
    soporte::nuevo(texto_de(puntero, largo))
}

/// El descriptor de una estructura o enumeración; los campos y variantes se añaden después.
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_descriptor(puntero: *const u8, largo: usize) -> *mut Descriptor {
    Box::into_raw(Box::new(Descriptor::nuevo(texto_de(puntero, largo), Vec::new(), Vec::new())))
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_descriptor_campo(d: *mut Descriptor, puntero: *const u8, largo: usize, clase: i64) {
    unsafe { (*d).campos.push((texto_de(puntero, largo), clase)) }
}

/// Una variante de una enumeración con datos: su nombre y los índices de los campos que usa.
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_descriptor_variante(d: *mut Descriptor, puntero: *const u8, largo: usize, usados: *const u32, n: usize) {
    let usados = unsafe { std::slice::from_raw_parts(usados, n) }.to_vec();
    unsafe { (*d).variantes.push((texto_de(puntero, largo), usados)) }
}

/// La tabla de los archivos del programa y sus líneas, con la que el runtime escrito en Rau dice dónde falló un
/// ejecutable (`runtime/lugar.rau`). Este runtime, el de referencia, no la usa: aquí la posición la da el cargador.
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_fuentes(_puntero: *const u8, _largo: usize) {}

thread_local! {
    static MENSAJE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Prepara el mensaje del error que quedó en `ctx` y devuelve su largo en bytes (0 si no hay error);
/// `rau_wasm_mensaje_puntero` dice dónde está.
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_mensaje(ctx: *mut Ctx<'static>) -> usize {
    let c = unsafe { &*ctx };
    let m = if c.error == 0 { String::new() } else { soporte::mensaje(c) };
    MENSAJE.with(|x| {
        *x.borrow_mut() = m;
        x.borrow().len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_mensaje_puntero() -> *const u8 {
    MENSAJE.with(|x| x.borrow().as_ptr())
}

/// Textos, listas, diccionarios y objetos que siguen en memoria (para comprobar que no hay fugas).
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_vivos() -> i64 {
    // Lo que solo se sostiene en círculo no cuenta: se libera ahora.
    soporte::rau_lib_liberar_ciclos(std::ptr::null_mut());
    soporte::objetos_vivos()
}

/// Los desplazamientos que el código generado usa para leer listas, objetos y el contexto, empaquetados de 8 en
/// 8 bits: `len`, `cap`, `datos`, primer campo de un objeto. `rau_wasm` los da por supuestos y el cargador
/// comprueba al arrancar que coinciden.
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_disposicion() -> u32 {
    (soporte::OFF_LEN as u32) | (soporte::OFF_CAP as u32) << 8 | (soporte::OFF_DATOS as u32) << 16 | (soporte::OFF_CAMPOS as u32) << 24
}

/// El anfitrión hace fallar la operación en curso (una externa) con este mensaje: el programa lo ve como un error
/// de ejecución en la posición de la llamada.
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_fallar(ctx: *mut Ctx<'static>, puntero: *const u8, largo: usize) {
    unsafe { (*ctx).fallar(texto_de(puntero, largo)) }
}

/// Borra el error para seguir ejecutando (el anfitrión ya lo ha mostrado: un evento que falla no para el juego).
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_limpiar_error(ctx: *mut Ctx<'static>) {
    let c = unsafe { &mut *ctx };
    c.error = 0;
    c.pos = 0;
    c.mensaje.clear();
}

/// Dónde están los bytes UTF-8 de un texto de Rau y cuántos son (el texto vacío es el puntero nulo).
#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_texto_puntero(t: *mut Texto) -> *const u8 {
    soporte::bytes_de_texto(t).as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn rau_wasm_texto_largo(t: *mut Texto) -> usize {
    soporte::bytes_de_texto(t).len()
}

/// Con la característica `ligero`, el anfitrión (JavaScript) hace lo que en Rust necesita tablas grandes: las
/// mayúsculas y minúsculas de Unicode y el paso entre decimales y textos. El resultado es el mismo.
///
/// - `__rau_convertir(op, puntero, largo, x) -> u64`: `op` 0 = mayúsculas del texto, 1 = minúsculas, 2 = el decimal `x`
///   como texto (igual que `repr` de Python: `2.0`, `1e+16`, `1.5e-05`, `nan`, `inf`). El anfitrión pide la memoria
///   con `rau_wasm_reservar(n)`, escribe ahí los `n` bytes UTF-8 y devuelve `puntero << 32 | n`.
/// - `__rau_a_decimal(puntero, largo, salida) -> i32`: lee un decimal como `str::parse::<f64>` de Rust (`1.5`, `-2e3`,
///   `.5`, `inf`, `nan`…); si es válido lo escribe en `salida` y devuelve 1, si no, 0.
#[cfg(feature = "ligero")]
pub(crate) mod ligero {
    #[link(wasm_import_module = "anfitrion")]
    unsafe extern "C" {
        // Nombres que un programa no usa para sus externas (que van al mismo módulo `anfitrion`).
        #[link_name = "__rau_convertir"]
        fn convertir(op: u32, puntero: *const u8, largo: usize, x: f64) -> u64;
        #[link_name = "__rau_a_decimal"]
        fn a_decimal(puntero: *const u8, largo: usize, salida: *mut f64) -> i32;
    }

    fn pedir(op: u32, s: &str, x: f64) -> String {
        let r = unsafe { convertir(op, s.as_ptr(), s.len(), x) };
        let (puntero, largo) = ((r >> 32) as usize as *mut u8, (r & 0xffff_ffff) as usize);
        if largo == 0 {
            return String::new();
        }
        // SAFETY: el anfitrión reservó `largo` bytes con `rau_wasm_reservar` (capacidad `largo`) y los llenó de UTF-8.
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
