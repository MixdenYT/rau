//! Ejecución de Rau: el programa completo se compila a código máquina con
//! Cranelift (JIT). Las closures tipadas son el motor de referencia en las pruebas.

pub mod closures;
pub mod jit;
/// El runtime vive en `rau_runtime` (lo comparte con WebAssembly); se reexporta con sus nombres de siempre.
pub use rau_runtime::{biblioteca, soporte};

pub use soporte::objetos_vivos;

use rau_semantica::hir::Programa;
use std::fmt;
use std::io::{BufRead, Write};

pub use rau_runtime::LIMITE_RECURSION;

/// Los programas con declaraciones `externa` necesitan un anfitrión: solo se ejecutan compilados a WebAssembly.
pub const SOLO_WASM: &str = "este programa usa declaraciones `externa`, que da el anfitrión: compílalo con `rau wasm` y ejecútalo desde él";

#[derive(Debug, Clone, PartialEq)]
/// Mensaje y, si se conoce, el rango del código fuente (en bytes) donde ocurrió.
pub struct ErrorEjecucion(pub String, pub Option<std::ops::Range<usize>>);

impl fmt::Display for ErrorEjecucion {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Ejecuta un programa compilándolo a código máquina; `leer` lee de la entrada estándar.
pub fn ejecutar(p: &Programa, salida: &mut dyn Write) -> Result<(), ErrorEjecucion> {
    ejecutar_con(p, salida, &mut std::io::stdin().lock())
}

/// Como `ejecutar`, pero `leer` lee de `entrada`.
pub fn ejecutar_con(p: &Programa, salida: &mut dyn Write, entrada: &mut dyn BufRead) -> Result<(), ErrorEjecucion> {
    jit::ejecutar(p, salida, entrada, None)
}

/// Como `ejecutar`, pero también devuelve cuánto tardó generar el código máquina (para `rau --tiempo`).
pub fn ejecutar_midiendo(p: &Programa, salida: &mut dyn Write) -> (Result<(), ErrorEjecucion>, std::time::Duration) {
    let mut codigo = std::time::Duration::ZERO;
    let r = jit::ejecutar(p, salida, &mut std::io::stdin().lock(), Some(&mut codigo));
    (r, codigo)
}

/// Ejecuta sin JIT, solo con closures. Sirve de referencia en las pruebas.
pub fn ejecutar_sin_jit(p: &Programa, salida: &mut dyn Write) -> Result<(), ErrorEjecucion> {
    ejecutar_sin_jit_con(p, salida, &mut std::io::stdin().lock())
}

/// Como `ejecutar_sin_jit`, pero `leer` lee de `entrada`.
pub fn ejecutar_sin_jit_con(p: &Programa, salida: &mut dyn Write, entrada: &mut dyn BufRead) -> Result<(), ErrorEjecucion> {
    closures::ejecutar(p, salida, entrada)
}
